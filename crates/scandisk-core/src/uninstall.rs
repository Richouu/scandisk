//! Lancement du désinstalleur déclaré par un programme : quelles commandes ScanDisk accepte
//! de lancer, et les contrôles refaits au moment du clic.
//!
//! Une commande du registre ne prouve ni son origine ni ce qu'elle fait. Deux formes
//! seulement sont lancées : un paquet MSI, par son code produit, et un exécutable désigné
//! sans ambiguïté, sans argument ou avec un seul argument connu. Tout le reste est refusé,
//! avec un renvoi aux Paramètres de Windows. ScanDisk n'ajoute et n'enlève aucune option.
//!
//! ScanDisk administrateur ne transmet jamais ses droits. Il démarre un relais, une seconde
//! instance de ScanDisk sans fenêtre, avec les droits normaux de l'Explorateur de la session. Le
//! relais refait tous les contrôles ([`relay`]), tient lui-même l'exécutable jusqu'au démarrage,
//! et Windows demande l'autorisation s'il en faut une. Seul un paquet MSI de l'ordinateur est
//! lancé directement.

use std::any::Any;
use std::path::{Path, PathBuf};

use crate::platform::FileId;
use crate::programs::{EntryId, EntryState, Program, Source};
use crate::{system_items, text};

/// Sous-clé de ScanDisk : l'`AppId` de son installateur, suivi de `_is1` (Inno Setup).
const OWN_KEY: &str = "{6C2B5E7A-3F1D-4C8B-9E2A-7D41B0C9F3E5}_is1";

/// Option de la ligne de commande du relais, suivie de la source, de la sous-clé (octets UTF-8
/// en hexadécimal) et de l'empreinte attendue.
pub const RELAY_OPTION: &str = "--uninstall-relay";

/// Pourquoi la désinstallation n'est pas proposée ou pas lancée.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// ScanDisk lui-même.
    Itself,
    /// L'éditeur l'interdit (`NoRemove`).
    NotOffered,
    NoCommand,
    /// L'exécutable n'existe pas.
    Missing,
    /// Commande silencieuse, ambiguë ou inconnue, ou cible qui ne peut pas être garantie.
    Unsupported,
    /// ScanDisk est administrateur sans Explorateur utilisable, et le programme est propre à un
    /// compte.
    ElevatedUser,
    /// ScanDisk est administrateur sans Explorateur utilisable, et ce n'est pas un paquet MSI.
    Elevated,
}

impl Refusal {
    pub fn label(self) -> &'static str {
        match self {
            Refusal::Itself => text::UNINSTALL_ITSELF.get(),
            Refusal::NotOffered => text::UNINSTALL_NOT_OFFERED.get(),
            Refusal::NoCommand => text::UNINSTALL_NO_COMMAND.get(),
            Refusal::Missing => text::UNINSTALL_MISSING.get(),
            Refusal::Unsupported => text::UNINSTALL_UNSUPPORTED.get(),
            Refusal::ElevatedUser => text::UNINSTALL_ELEVATED_USER.get(),
            Refusal::Elevated => text::UNINSTALL_ELEVATED.get(),
        }
    }
}

/// Droits de ScanDisk, et ce qu'ils lui permettent de lancer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rights {
    /// Ceux du compte : le désinstalleur les reçoit tels quels.
    Normal,
    /// Administrateur, mais l'Explorateur de la session a les droits normaux du même compte :
    /// un relais peut lancer avec ces droits-là.
    ElevatedWithShell,
    /// Administrateur sans un tel Explorateur, ou droits inconnus.
    Elevated,
}

/// Commande reconnue dans une entrée, avant tout contrôle sur le disque.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Declared {
    /// Code produit d'un paquet MSI.
    Msi(String),
    Exe {
        path: PathBuf,
        argument: Option<String>,
    },
}

/// Contexte d'installation d'un paquet MSI, pour l'ordinateur ou le compte courant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MsiContext {
    Machine,
    UserManaged,
    UserUnmanaged,
}

impl MsiContext {
    const ALL: [MsiContext; 3] = [
        MsiContext::Machine,
        MsiContext::UserManaged,
        MsiContext::UserUnmanaged,
    ];

    fn matches(self, source: Source) -> bool {
        (self == MsiContext::Machine) == (source != Source::User)
    }
}

/// Ce que Windows Installer sait d'un produit dans un contexte.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MsiState {
    /// Installé (et pas seulement annoncé), avec son nom.
    Installed(String),
    NotInstalled,
    Unreadable,
}

/// Exécutable vérifié. Tant que cette valeur existe, ni lui ni ses dossiers parents ne
/// peuvent être modifiés, remplacés ou renommés.
pub struct Guarded {
    /// Chemin final.
    pub path: PathBuf,
    pub id: FileId,
    /// Poignées gardées ouvertes.
    pub hold: Box<dyn Any + Send>,
}

/// Résultat d'un lancement. Le démarrage du désinstalleur ne dit rien de la suite.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Started,
    /// Windows n'a pas confirmé le démarrage.
    Unconfirmed,
    /// La demande d'autorisation de Windows a été annulée : rien n'a été lancé.
    Cancelled,
    /// L'entrée ou l'exécutable n'est plus celui de la confirmation : rien n'a été lancé.
    Changed,
    Failed(String),
}

impl Outcome {
    /// Code de sortie du relais.
    pub fn code(&self) -> u8 {
        match self {
            Outcome::Started => 10,
            Outcome::Unconfirmed => 11,
            Outcome::Cancelled => 12,
            Outcome::Changed => 13,
            Outcome::Failed(_) => 14,
        }
    }

    /// Résultat d'un relais. Un code inconnu (relais arrêté) ne dit rien du démarrage.
    pub fn from_code(code: u32) -> Outcome {
        match code {
            10 => Outcome::Started,
            12 => Outcome::Cancelled,
            13 => Outcome::Changed,
            14 => Outcome::Failed(String::new()),
            _ => Outcome::Unconfirmed,
        }
    }
}

/// Ce que le lancement demande au système. Remplaçable dans les tests.
pub trait System: Send + Sync {
    fn rights(&self) -> Rights;
    fn entry(&self, id: &EntryId) -> EntryState;
    fn msi(&self, product: &str, context: MsiContext) -> MsiState;
    /// Chemin de `msiexec.exe` dans le dossier système.
    fn msiexec(&self) -> Option<PathBuf>;
    /// Ouvre et protège un exécutable d'un disque local. Refus : [`Refusal::Missing`] ou
    /// [`Refusal::Unsupported`].
    fn guard(&self, path: &Path) -> Result<Guarded, Refusal>;
    fn run_msi(&self, msiexec: &Path, product: &str) -> Outcome;
    fn run_exe(&self, file: &Guarded, argument: Option<&str>) -> Outcome;
    /// Démarre ScanDisk avec `arguments` et les droits de l'Explorateur de la session, contrôlé
    /// de nouveau, et attend son résultat.
    fn run_relay(&self, arguments: &str) -> Outcome;
}

enum Target {
    Msi {
        msiexec: PathBuf,
        product: String,
        name: String,
    },
    Exe {
        file: Guarded,
        argument: Option<String>,
    },
}

/// Désinstallation contrôlée, à confirmer. L'exécutable reste protégé tant qu'elle existe.
pub struct Prepared {
    pub program: Program,
    rights: Rights,
    target: Target,
}

impl Prepared {
    /// Commande exacte qui sera lancée.
    pub fn command(&self) -> String {
        match &self.target {
            Target::Msi {
                msiexec, product, ..
            } => format!("{} /x {product}", msiexec.display()),
            Target::Exe { file, argument } => {
                let path = file.path.display();
                match argument {
                    Some(argument) => format!("\"{path}\" {argument}"),
                    None => format!("\"{path}\""),
                }
            }
        }
    }

    /// Nom du produit d'après Windows Installer, pour un paquet MSI.
    pub fn installer_name(&self) -> Option<&str> {
        match &self.target {
            Target::Msi { name, .. } => Some(name),
            Target::Exe { .. } => None,
        }
    }

    /// Empreinte de tout ce qui a été confirmé : l'entrée, la commande et l'identité du fichier.
    fn fingerprint(&self) -> String {
        let file = match &self.target {
            Target::Exe { file, .. } => Some(file.id),
            Target::Msi { .. } => None,
        };
        let confirmed = (
            &self.program.id,
            &self.program.entry,
            self.command(),
            self.installer_name(),
            file,
        );
        blake3::hash(format!("{confirmed:?}").as_bytes()).to_string()
    }

    /// Arguments du relais, sans espace ni guillemet à protéger.
    fn relay_arguments(&self) -> String {
        let source = SOURCES
            .iter()
            .position(|&source| source == self.program.id.source)
            .unwrap_or(SOURCES.len());
        let key: String = self
            .program
            .id
            .key
            .bytes()
            .map(|b| format!("{b:02x}"))
            .collect();
        format!("{RELAY_OPTION} {source} {key} {}", self.fingerprint())
    }

    /// Au clic : tout est relu et contrôlé de nouveau, et rien n'est lancé si quelque chose a
    /// changé. Attend la réponse à la demande d'autorisation de Windows : à appeler hors du
    /// thread de l'interface.
    pub fn launch(self, system: &dyn System) -> Outcome {
        match system.entry(&self.program.id) {
            EntryState::Present(entry) if *entry == self.program.entry => {}
            _ => return Outcome::Changed,
        }
        let rights = system.rights();
        if rights != self.rights {
            return Outcome::Changed;
        }
        let Ok(now) = check(&self.program, rights, system) else {
            return Outcome::Changed;
        };
        // Avec les droits d'administrateur, rien d'autre qu'un paquet de l'ordinateur n'est
        // lancé directement.
        let direct = rights == Rights::Normal;
        let machine = self.program.id.source != Source::User;
        match (&self.target, &now) {
            (
                Target::Msi { product, name, .. },
                Target::Msi {
                    msiexec,
                    product: product_now,
                    name: name_now,
                },
            ) if product == product_now && name == name_now => {
                if direct || machine {
                    system.run_msi(msiexec, product)
                } else {
                    system.run_relay(&self.relay_arguments())
                }
            }
            (
                Target::Exe { file, argument },
                Target::Exe {
                    file: file_now,
                    argument: argument_now,
                },
            ) if file.path == file_now.path
                && file.id == file_now.id
                && argument == argument_now =>
            {
                if direct {
                    system.run_exe(file, argument.as_deref())
                } else {
                    system.run_relay(&self.relay_arguments())
                }
            }
            _ => Outcome::Changed,
        }
    }
}

/// Sources, dans l'ordre des numéros passés au relais.
const SOURCES: [Source; 3] = [Source::Machine64, Source::Machine32, Source::User];

/// Relais, avec les droits normaux du compte : refait les contrôles, compare le résultat à ce qui
/// a été confirmé, puis lance. `arguments` : ce qui suit [`RELAY_OPTION`].
pub fn relay(arguments: &[String], system: &dyn System) -> Outcome {
    let [source, key, fingerprint] = arguments else {
        return Outcome::Changed;
    };
    let id = source
        .parse()
        .ok()
        .and_then(|index: usize| SOURCES.get(index))
        .and_then(|&source| {
            let key = from_hex(key)?;
            Some(EntryId { source, key })
        });
    let Some(id) = id.filter(|_| system.rights() == Rights::Normal) else {
        return Outcome::Changed;
    };
    match prepare(&id, system) {
        Ok(prepared) if prepared.fingerprint() == *fingerprint => prepared.launch(system),
        _ => Outcome::Changed,
    }
}

fn from_hex(text: &str) -> Option<String> {
    let digits: Vec<u8> = text
        .chars()
        .map(|c| c.to_digit(16).and_then(|digit| u8::try_from(digit).ok()))
        .collect::<Option<_>>()?;
    let bytes = digits.chunks(2).map(|pair| match pair {
        [high, low] => Some(high * 16 + low),
        _ => None,
    });
    String::from_utf8(bytes.collect::<Option<_>>()?).ok()
}

/// Commande de désinstallation que ScanDisk accepterait, sans rien lire sur le disque.
pub fn declared(program: &Program, rights: Rights) -> Result<Declared, Refusal> {
    let entry = &program.entry;
    let source = program.id.source;
    if program.id.key.eq_ignore_ascii_case(OWN_KEY) {
        return Err(Refusal::Itself);
    }
    if entry.no_remove == Some(1) {
        return Err(Refusal::NotOffered);
    }
    let msi = entry.windows_installer == Some(1) && is_guid(&program.id.key);
    let command = entry.uninstall_string.as_deref().unwrap_or_default().trim();
    if !msi && command.is_empty() {
        return Err(Refusal::NoCommand);
    }
    if rights == Rights::Elevated && source == Source::User {
        return Err(Refusal::ElevatedUser);
    }
    if msi {
        return Ok(Declared::Msi(program.id.key.clone()));
    }
    let (path, argument) = parse(command, source).ok_or(Refusal::Unsupported)?;
    if rights == Rights::Elevated {
        return Err(Refusal::Elevated);
    }
    Ok(Declared::Exe {
        path: PathBuf::from(path),
        argument: argument.map(str::to_string),
    })
}

/// À l'ouverture de la confirmation : relit l'entrée et contrôle la cible. À appeler hors du
/// thread de l'interface.
pub fn prepare(id: &EntryId, system: &dyn System) -> Result<Prepared, Refusal> {
    let EntryState::Present(entry) = system.entry(id) else {
        return Err(Refusal::NoCommand);
    };
    let program = Program::new(id.clone(), *entry).ok_or(Refusal::NoCommand)?;
    let rights = system.rights();
    let target = check(&program, rights, system)?;
    Ok(Prepared {
        program,
        rights,
        target,
    })
}

fn check(program: &Program, rights: Rights, system: &dyn System) -> Result<Target, Refusal> {
    match declared(program, rights)? {
        Declared::Msi(product) => {
            let mut installed = Vec::new();
            for context in MsiContext::ALL {
                match system.msi(&product, context) {
                    MsiState::Installed(name) => installed.push((context, name)),
                    MsiState::NotInstalled => {}
                    MsiState::Unreadable => return Err(Refusal::Unsupported),
                }
            }
            // `msiexec /x` ne choisit pas le contexte : il faut qu'il n'y en ait qu'un.
            let name = match <[_; 1]>::try_from(installed) {
                Ok([(context, name)]) if context.matches(program.id.source) => name,
                _ => return Err(Refusal::Unsupported),
            };
            let msiexec = system.msiexec().ok_or(Refusal::Unsupported)?;
            Ok(Target::Msi {
                msiexec,
                product,
                name,
            })
        }
        Declared::Exe { path, argument } => {
            let file = system.guard(&path)?;
            // Le dossier Windows contient les interpréteurs : rien n'y est lancé.
            let allowed = file.path.to_str().is_some_and(is_plain_exe)
                && !system_items::is_protected(&file.path);
            if !allowed {
                return Err(Refusal::Unsupported);
            }
            Ok(Target::Exe { file, argument })
        }
    }
}

/// Chemin et argument d'une commande, si elle a exactement l'une des écritures admises. Un
/// chemin sans guillemets qui contient un espace peut désigner plusieurs fichiers : refusé.
fn parse(command: &str, source: Source) -> Option<(&str, Option<&str>)> {
    let (path, rest) = match command.strip_prefix('"') {
        Some(quoted) => quoted.split_once('"')?,
        None => {
            let end = command.find(char::is_whitespace).unwrap_or(command.len());
            command.split_at(end)
        }
    };
    let argument = rest.trim();
    if !is_plain_exe(path) || (!argument.is_empty() && !rest.starts_with(char::is_whitespace)) {
        return None;
    }
    let known = match source {
        Source::Machine64 | Source::Machine32 => ["/uninstall", "/allusers"],
        Source::User => ["/uninstall", "/currentuser"],
    };
    if argument.is_empty() {
        Some((path, None))
    } else {
        known
            .iter()
            .any(|known| known.eq_ignore_ascii_case(argument))
            .then_some((path, Some(argument)))
    }
}

/// `X:\…\nom.exe`, sans `.` ni `..`, variable, flux ni caractère interdit.
fn is_plain_exe(path: &str) -> bool {
    let bytes = path.as_bytes();
    let drive = bytes.len() > 3 && bytes[0].is_ascii_alphabetic() && &bytes[1..3] == br":\";
    drive
        && path[3..].split('\\').all(|name| {
            !name.is_empty()
                && !name.ends_with(['.', ' '])
                && !name.contains(|c: char| c.is_control() || r#"/%:*?"<>|"#.contains(c))
        })
        && path.len() > 7
        && path
            .get(path.len() - 4..)
            .is_some_and(|end| end.eq_ignore_ascii_case(".exe"))
}

/// `{8-4-4-4-12}`, en hexadécimal.
fn is_guid(key: &str) -> bool {
    let Some(inside) = key.strip_prefix('{').and_then(|k| k.strip_suffix('}')) else {
        return false;
    };
    let groups: Vec<&str> = inside.split('-').collect();
    groups.iter().map(|group| group.len()).eq([8, 4, 4, 4, 12])
        && groups
            .iter()
            .all(|group| group.bytes().all(|b| b.is_ascii_hexdigit()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::programs::RawEntry;
    use std::sync::Mutex;

    const GUID: &str = "{0A1B2C3D-1111-2222-3333-444455556666}";
    const EXE: &str = r"C:\Program Files\Outil\unins000.exe";
    const EXE_ALONE: &str = r#""C:\Program Files\Outil\unins000.exe""#;

    /// Système factice : compte les lancements.
    struct Fake {
        rights: Mutex<Rights>,
        entry: Mutex<EntryState>,
        msi: [MsiState; 3],
        /// Chemin final et identité de l'exécutable.
        file: Mutex<Result<(PathBuf, u64), Refusal>>,
        outcome: Outcome,
        launched: Mutex<Vec<String>>,
        /// Ce qui change entre le clic et le relais.
        before_relay: fn(&Fake),
    }

    impl Fake {
        fn new(entry: RawEntry) -> Fake {
            Fake {
                rights: Mutex::new(Rights::Normal),
                entry: Mutex::new(EntryState::Present(Box::new(entry))),
                msi: [
                    MsiState::Installed("Outil MSI".into()),
                    MsiState::NotInstalled,
                    MsiState::NotInstalled,
                ],
                file: Mutex::new(Ok((PathBuf::from(EXE), 1))),
                outcome: Outcome::Started,
                launched: Mutex::new(Vec::new()),
                before_relay: |_| {},
            }
        }

        fn launched(&self) -> Vec<String> {
            self.launched.lock().unwrap().clone()
        }

        fn run(&self, command: String) -> Outcome {
            self.launched.lock().unwrap().push(command);
            self.outcome.clone()
        }
    }

    impl System for Fake {
        fn rights(&self) -> Rights {
            *self.rights.lock().unwrap()
        }

        fn entry(&self, _id: &EntryId) -> EntryState {
            self.entry.lock().unwrap().clone()
        }

        fn msi(&self, product: &str, context: MsiContext) -> MsiState {
            assert_eq!(product, GUID);
            self.msi[context as usize].clone()
        }

        fn msiexec(&self) -> Option<PathBuf> {
            Some(PathBuf::from(r"C:\Windows\System32\msiexec.exe"))
        }

        fn guard(&self, _path: &Path) -> Result<Guarded, Refusal> {
            let (path, index) = self.file.lock().unwrap().clone()?;
            Ok(Guarded {
                path,
                id: FileId { volume: 1, index },
                hold: Box::new(()),
            })
        }

        fn run_msi(&self, msiexec: &Path, product: &str) -> Outcome {
            self.run(format!("{} /x {product}", msiexec.display()))
        }

        fn run_exe(&self, file: &Guarded, argument: Option<&str>) -> Outcome {
            self.run(format!("{}|{argument:?}", file.path.display()))
        }

        /// Le relais voit le même système, avec les droits normaux du compte.
        fn run_relay(&self, arguments: &str) -> Outcome {
            self.launched.lock().unwrap().push("relais".into());
            (self.before_relay)(self);
            let rights = std::mem::replace(&mut *self.rights.lock().unwrap(), Rights::Normal);
            let arguments: Vec<String> = arguments.split(' ').map(str::to_string).collect();
            assert_eq!(arguments[0], RELAY_OPTION);
            let outcome = relay(&arguments[1..], self);
            *self.rights.lock().unwrap() = rights;
            Outcome::from_code(u32::from(outcome.code()))
        }
    }

    fn id(source: Source, key: &str) -> EntryId {
        EntryId {
            source,
            key: key.to_string(),
        }
    }

    fn exe_entry(command: &str) -> RawEntry {
        RawEntry {
            display_name: Some("Outil".into()),
            uninstall_string: Some(command.to_string()),
            ..RawEntry::default()
        }
    }

    fn msi_entry() -> RawEntry {
        RawEntry {
            display_name: Some("Outil".into()),
            uninstall_string: Some(format!("MsiExec.exe /I{GUID}")),
            windows_installer: Some(1),
            ..RawEntry::default()
        }
    }

    fn machine() -> EntryId {
        id(Source::Machine64, "Outil")
    }

    /// Prépare et lance : la raison du refus, ou le résultat.
    fn try_all(id: &EntryId, fake: &Fake) -> Result<Outcome, Refusal> {
        prepare(id, fake).map(|prepared| prepared.launch(fake))
    }

    #[test]
    fn only_plain_unambiguous_commands_are_recognized() {
        for (command, source, argument) in [
            (
                r#""C:\Program Files\Outil\unins000.exe""#,
                Source::User,
                None,
            ),
            (r"C:\Outil\unins000.EXE", Source::Machine32, None),
            (
                r#""C:\ProgramData\Package Cache\{x}\setup.exe"  /uninstall "#,
                Source::Machine32,
                Some("/uninstall"),
            ),
            (
                r#""C:\Outil\Uninstall Outil.exe" /allusers"#,
                Source::Machine64,
                Some("/allusers"),
            ),
            (
                r"D:\Outil\u.exe /CurrentUser",
                Source::User,
                Some("/CurrentUser"),
            ),
        ] {
            let parsed = parse(command.trim(), source);
            assert_eq!(parsed.map(|p| p.1), Some(argument), "{command}");
        }
        for command in [
            "",
            r"C:\Program Files\Outil\unins000.exe",
            r#""C:\Program Files\Outil\unins000.exe"#,
            r#""C:\Outil\unins000.exe"/uninstall"#,
            r#""C:\Outil\unins000.exe" /S"#,
            r#""C:\Outil\unins000.exe" /VERYSILENT"#,
            r#""C:\Outil\unins000.exe" /uninstall /quiet"#,
            r#""C:\Outil\Update.exe" --uninstall"#,
            r#""C:\Outil\unins000.exe" /currentuser"#,
            r"MsiExec.exe /X{0A1B2C3D-1111-2222-3333-444455556666}",
            r"RunDll32 C:\Outil\x.dll,Remove",
            r"unins000.exe",
            r"C:unins000.exe",
            r"\Outil\unins000.exe",
            r"\\serveur\partage\unins000.exe",
            r"\\?\C:\Outil\unins000.exe",
            r"C:\Outil\..\unins000.exe",
            r"C:\Outil\.\unins000.exe",
            r"C:\Outil\\unins000.exe",
            r"C:/Outil/unins000.exe",
            r"%ProgramFiles%\Outil\unins000.exe",
            r"C:\%APP%\unins000.exe",
            r"C:\Outil\notes.txt:unins000.exe",
            r"C:\Outil\unins000.bat",
            r"C:\Outil\unins000.exe.",
            r"C:\Outil\unins000",
            r"C:\.exe",
            r"C:\é",
        ] {
            assert_eq!(parse(command, Source::Machine64), None, "{command}");
        }
        let all_users = r#""C:\Outil\u.exe" /allusers"#;
        assert_eq!(parse(all_users, Source::User), None);
    }

    #[test]
    fn product_codes_are_strict() {
        assert!(is_guid(GUID));
        for key in [
            "0A1B2C3D-1111-2222-3333-444455556666",
            "{0A1B2C3D-1111-2222-3333-44445555666}",
            "{0A1B2C3D-1111-2222-3333-44445555666G}",
            "{0A1B2C3D-1111-2222-3333-444455556666} /qn",
            "{0A1B2C3D11112222-3333-444455556666}",
            "Outil",
        ] {
            assert!(!is_guid(key), "{key}");
        }
    }

    #[test]
    fn an_executable_is_launched_exactly_as_declared() {
        let fake = Fake::new(exe_entry(&format!("\"{EXE}\" /uninstall")));
        let prepared = prepare(&machine(), &fake).ok().unwrap();
        assert_eq!(prepared.command(), format!("\"{EXE}\" /uninstall"));
        assert_eq!(prepared.installer_name(), None);
        assert!(fake.launched().is_empty(), "rien avant le clic");
        assert_eq!(prepared.launch(&fake), Outcome::Started);
        assert_eq!(fake.launched(), [format!(r#"{EXE}|Some("/uninstall")"#)]);
    }

    #[test]
    fn each_refusal_has_its_reason_and_launches_nothing() {
        type Case = (fn(&mut Fake, &mut EntryId), Refusal);
        let cases: [Case; 9] = [
            (|_, id| id.key = OWN_KEY.to_lowercase(), Refusal::Itself),
            (
                |fake, _| {
                    *fake.entry.get_mut().unwrap() = EntryState::Present(Box::new(RawEntry {
                        no_remove: Some(1),
                        ..exe_entry(EXE)
                    }));
                },
                Refusal::NotOffered,
            ),
            (
                |fake, _| {
                    *fake.entry.get_mut().unwrap() = EntryState::Present(Box::new(exe_entry(" ")));
                },
                Refusal::NoCommand,
            ),
            (
                |fake, _| *fake.entry.get_mut().unwrap() = EntryState::Unreadable,
                Refusal::NoCommand,
            ),
            (
                |fake, _| *fake.file.get_mut().unwrap() = Err(Refusal::Missing),
                Refusal::Missing,
            ),
            (
                |fake, _| {
                    let cmd = PathBuf::from(r"C:\Windows\System32\cmd.exe");
                    *fake.file.get_mut().unwrap() = Ok((cmd, 1));
                },
                Refusal::Unsupported,
            ),
            (
                |fake, _| {
                    let script = PathBuf::from(r"C:\Outil\remove.cmd");
                    *fake.file.get_mut().unwrap() = Ok((script, 1));
                },
                Refusal::Unsupported,
            ),
            (
                |fake, id| {
                    *fake.rights.get_mut().unwrap() = Rights::Elevated;
                    id.source = Source::User;
                },
                Refusal::ElevatedUser,
            ),
            (
                |fake, _| *fake.rights.get_mut().unwrap() = Rights::Elevated,
                Refusal::Elevated,
            ),
        ];
        for (change, reason) in cases {
            let mut fake = Fake::new(exe_entry(&format!("\"{EXE}\"")));
            let mut id = machine();
            change(&mut fake, &mut id);
            assert_eq!(try_all(&id, &fake), Err(reason));
            assert!(fake.launched().is_empty(), "{reason:?}");
        }
    }

    #[test]
    fn a_change_between_confirmation_and_click_launches_nothing() {
        let changes: [fn(&Fake); 8] = [
            // Explorateur disparu ou remplacé, ou droits devenus illisibles.
            |fake| *fake.rights.lock().unwrap() = Rights::Elevated,
            |fake| *fake.rights.lock().unwrap() = Rights::ElevatedWithShell,
            // Exécutable remplacé, même commande.
            |fake| *fake.file.lock().unwrap() = Ok((PathBuf::from(EXE), 2)),
            // Chemin redirigé.
            |fake| {
                let elsewhere = PathBuf::from(r"D:\Outil\unins000.exe");
                *fake.file.lock().unwrap() = Ok((elsewhere, 1));
            },
            |fake| *fake.file.lock().unwrap() = Err(Refusal::Missing),
            |fake| {
                let entry = RawEntry {
                    display_version: Some("2".into()),
                    ..exe_entry(&format!("\"{EXE}\""))
                };
                *fake.entry.lock().unwrap() = EntryState::Present(Box::new(entry));
            },
            |fake| *fake.entry.lock().unwrap() = EntryState::Absent,
            |fake| *fake.entry.lock().unwrap() = EntryState::Unreadable,
        ];
        for (index, change) in changes.into_iter().enumerate() {
            let fake = Fake::new(exe_entry(&format!("\"{EXE}\"")));
            let prepared = prepare(&machine(), &fake).ok().unwrap();
            change(&fake);
            assert_eq!(prepared.launch(&fake), Outcome::Changed, "{index}");
            assert!(fake.launched().is_empty(), "{index}");
        }
    }

    #[test]
    fn a_package_is_removed_by_its_product_code_in_its_own_context() {
        let (yes, no) = (
            MsiState::Installed("Outil MSI".into()),
            MsiState::NotInstalled,
        );
        let run = |source, elevated: bool, msi: [&MsiState; 3]| {
            let rights = if elevated {
                Rights::Elevated
            } else {
                Rights::Normal
            };
            let fake = Fake {
                rights: Mutex::new(rights),
                msi: msi.map(Clone::clone),
                ..Fake::new(msi_entry())
            };
            let result = try_all(&id(source, GUID), &fake);
            assert_eq!(fake.launched().len(), usize::from(result.is_ok()));
            result
        };
        let started = Ok(Outcome::Started);
        assert_eq!(run(Source::Machine64, false, [&yes, &no, &no]), started);
        assert_eq!(run(Source::Machine32, true, [&yes, &no, &no]), started);
        assert_eq!(run(Source::User, false, [&no, &yes, &no]), started);
        assert_eq!(run(Source::User, false, [&no, &no, &yes]), started);
        let refused = Err(Refusal::Unsupported);
        // Inconnu ou seulement annoncé, autre contexte, deux contextes, contexte illisible.
        assert_eq!(run(Source::Machine64, false, [&no, &no, &no]), refused);
        assert_eq!(run(Source::Machine64, false, [&no, &yes, &no]), refused);
        assert_eq!(run(Source::User, false, [&yes, &no, &no]), refused);
        assert_eq!(run(Source::Machine64, false, [&yes, &no, &yes]), refused);
        let unreadable = MsiState::Unreadable;
        assert_eq!(
            run(Source::Machine64, false, [&yes, &unreadable, &no]),
            refused
        );
        assert_eq!(
            run(Source::User, true, [&no, &no, &yes]),
            Err(Refusal::ElevatedUser)
        );
    }

    #[test]
    fn the_package_command_ignores_the_declared_one() {
        let fake = Fake::new(msi_entry());
        let prepared = prepare(&id(Source::Machine64, GUID), &fake).ok().unwrap();
        let command = format!(r"C:\Windows\System32\msiexec.exe /x {GUID}");
        assert_eq!(prepared.command(), command);
        assert_eq!(prepared.installer_name(), Some("Outil MSI"));
        prepared.launch(&fake);
        assert_eq!(fake.launched(), [command]);
        // Sans `WindowsInstaller`, « MsiExec.exe /I… » n'est pas une forme admise.
        let entry = RawEntry {
            windows_installer: None,
            ..msi_entry()
        };
        let fake = Fake::new(entry);
        let result = try_all(&id(Source::Machine64, GUID), &fake);
        assert_eq!(result, Err(Refusal::Unsupported));
    }

    fn with_shell(entry: RawEntry) -> Fake {
        Fake {
            rights: Mutex::new(Rights::ElevatedWithShell),
            ..Fake::new(entry)
        }
    }

    #[test]
    fn an_administrator_relays_everything_but_machine_packages() {
        for source in [Source::Machine64, Source::Machine32, Source::User] {
            let fake = with_shell(exe_entry(&format!("\"{EXE}\" /uninstall")));
            let result = try_all(&id(source, "Outil \"é\" 2"), &fake);
            assert_eq!(result, Ok(Outcome::Started), "{source:?}");
            let command = format!(r#"{EXE}|Some("/uninstall")"#);
            assert_eq!(fake.launched(), ["relais", &command], "{source:?}");
        }
        let command = format!(r"C:\Windows\System32\msiexec.exe /x {GUID}");
        let fake = with_shell(msi_entry());
        let result = try_all(&id(Source::Machine64, GUID), &fake);
        assert_eq!(result, Ok(Outcome::Started));
        assert_eq!(
            fake.launched(),
            [command.as_str()],
            "paquet de l'ordinateur"
        );
        let mut fake = with_shell(msi_entry());
        fake.msi.swap(0, 2);
        let result = try_all(&id(Source::User, GUID), &fake);
        assert_eq!(result, Ok(Outcome::Started));
        assert_eq!(fake.launched(), ["relais", &command], "paquet du compte");
        let fake = Fake {
            outcome: Outcome::Cancelled,
            ..with_shell(exe_entry(EXE_ALONE))
        };
        assert_eq!(try_all(&machine(), &fake), Ok(Outcome::Cancelled));
    }

    #[test]
    fn the_relay_launches_only_what_was_confirmed() {
        let changes: [fn(&Fake); 4] = [
            |fake| *fake.file.lock().unwrap() = Ok((PathBuf::from(EXE), 2)),
            |fake| *fake.file.lock().unwrap() = Err(Refusal::Unsupported),
            |fake| {
                let entry = RawEntry {
                    display_version: Some("2".into()),
                    ..exe_entry(EXE_ALONE)
                };
                *fake.entry.lock().unwrap() = EntryState::Present(Box::new(entry));
            },
            |fake| *fake.entry.lock().unwrap() = EntryState::Absent,
        ];
        for (index, before_relay) in changes.into_iter().enumerate() {
            let fake = Fake {
                before_relay,
                ..with_shell(exe_entry(EXE_ALONE))
            };
            assert_eq!(try_all(&machine(), &fake), Ok(Outcome::Changed), "{index}");
            assert_eq!(fake.launched(), ["relais"], "{index}");
        }
    }

    #[test]
    fn a_relay_without_a_confirmation_or_with_privileges_launches_nothing() {
        let arguments = |fake: &Fake| -> Vec<String> {
            let prepared = prepare(&machine(), fake).ok().unwrap();
            let arguments = prepared.relay_arguments();
            arguments.split(' ').skip(1).map(str::to_string).collect()
        };
        let fake = Fake::new(exe_entry(EXE_ALONE));
        let good = arguments(&fake);
        let with = |index: usize, value: &str| {
            let mut arguments = good.clone();
            arguments[index] = value.to_string();
            arguments
        };
        for wrong in [
            Vec::new(),
            good[..2].to_vec(),
            with(0, "3"),
            with(0, "x"),
            with(1, "4f7"),
            with(1, "zz"),
            with(1, "ff"),
            with(2, "0"),
        ] {
            assert_eq!(relay(&wrong, &fake), Outcome::Changed, "{wrong:?}");
        }
        for rights in [Rights::Elevated, Rights::ElevatedWithShell] {
            *fake.rights.lock().unwrap() = rights;
            assert_eq!(relay(&good, &fake), Outcome::Changed, "{rights:?}");
        }
        assert!(fake.launched().is_empty());
        *fake.rights.lock().unwrap() = Rights::Normal;
        assert_eq!(relay(&good, &fake), Outcome::Started);
    }

    #[test]
    fn a_shell_lost_after_the_confirmation_launches_nothing() {
        let fake = Fake {
            rights: Mutex::new(Rights::ElevatedWithShell),
            ..Fake::new(exe_entry(&format!("\"{EXE}\"")))
        };
        let prepared = prepare(&machine(), &fake).ok().unwrap();
        *fake.rights.lock().unwrap() = Rights::Elevated;
        assert_eq!(prepared.launch(&fake), Outcome::Changed);
        assert!(fake.launched().is_empty());
    }

    #[test]
    fn a_cancelled_permission_prompt_is_not_a_start() {
        let fake = Fake {
            outcome: Outcome::Cancelled,
            ..Fake::new(exe_entry(&format!("\"{EXE}\"")))
        };
        assert_eq!(try_all(&machine(), &fake), Ok(Outcome::Cancelled));
    }
}
