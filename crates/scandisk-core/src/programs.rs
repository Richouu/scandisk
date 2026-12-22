//! Programmes installés sous Windows : ce que déclarent les entrées de désinstallation du
//! registre ([`crate::platform::uninstall_entries`]), leur place sur le disque et les
//! dossiers qui leur correspondent. Lecture seule.
//!
//! Tout ce que contient une entrée vient de l'installateur du programme : rien n'y est
//! tenu pour vrai. Un emplacement n'est retenu qu'une fois résolu (jonctions, liens, noms
//! courts), sur un disque local, et s'il n'est pas commun à plusieurs programmes.

use std::cmp::Ordering;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

use chrono::NaiveDate;

use crate::model::{NodeFlags, NodeId, Tree};
use crate::progress::{CancelToken, Progress};
use crate::scan::{ScanOptions, scan};
use crate::{platform, system_items};

/// D'où vient une entrée de désinstallation. La vue 32 bits ne prouve pas que le programme
/// est en 32 bits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Source {
    /// Ordinateur, vue 64 bits du registre.
    Machine64,
    /// Ordinateur, vue 32 bits du registre.
    Machine32,
    /// Compte courant.
    User,
}

/// Une entrée du registre : sa source et le nom de sa sous-clé.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct EntryId {
    pub source: Source,
    pub key: String,
}

/// Valeurs d'une entrée, telles que lues.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RawEntry {
    pub display_name: Option<String>,
    pub display_version: Option<String>,
    pub publisher: Option<String>,
    pub install_date: Option<String>,
    pub install_location: Option<String>,
    /// En Kio.
    pub estimated_size: Option<u32>,
    pub uninstall_string: Option<String>,
    pub parent_key_name: Option<String>,
    pub release_type: Option<String>,
    pub windows_installer: Option<u32>,
    pub system_component: Option<u32>,
    pub no_remove: Option<u32>,
}

/// Une entrée relue : une lecture refusée ne veut pas dire qu'elle a disparu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EntryState {
    Present(Box<RawEntry>),
    Absent,
    Unreadable,
}

/// Lecture du registre.
#[derive(Debug, Clone, Default)]
pub struct RawList {
    pub entries: Vec<(EntryId, RawEntry)>,
    /// Une source ou une entrée n'a pas pu être lue.
    pub incomplete: bool,
    /// ScanDisk est exécuté par un autre compte que celui de la session.
    pub other_account: bool,
}

/// Programme de la liste.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Program {
    pub id: EntryId,
    pub name: String,
    pub version: Option<String>,
    pub publisher: Option<String>,
    pub installed: Option<NaiveDate>,
    /// Dossier d'installation déclaré, sans contrôle.
    pub declared_location: Option<PathBuf>,
    /// Dossier d'installation final, contrôlé par [`ProgramList::locate`].
    pub location: Option<PathBuf>,
    /// Taille déclarée, en octets.
    pub declared_size: Option<u64>,
    /// Entrée telle que lue.
    pub entry: RawEntry,
}

/// Place d'un programme sur le disque, et d'où vient le chiffre.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProgramSize {
    /// Taille allouée de son dossier d'installation.
    Measured(u64),
    /// Estimation de l'éditeur.
    Declared(u64),
    Unknown,
}

impl ProgramSize {
    pub fn bytes(self) -> Option<u64> {
        match self {
            ProgramSize::Measured(bytes) | ProgramSize::Declared(bytes) => Some(bytes),
            ProgramSize::Unknown => None,
        }
    }

    /// Ordre de la colonne « Taille » : une taille inconnue va à la fin dans les deux sens.
    pub fn compare(self, other: ProgramSize, descending: bool) -> Ordering {
        match (self.bytes(), other.bytes()) {
            (Some(a), Some(b)) if descending => b.cmp(&a),
            (Some(a), Some(b)) => a.cmp(&b),
            (a, b) => b.is_some().cmp(&a.is_some()),
        }
    }
}

impl Program {
    /// Programme d'une entrée, ou `None` si elle n'est pas à montrer.
    pub(crate) fn new(id: EntryId, raw: RawEntry) -> Option<Program> {
        let entry = raw.clone();
        let hidden = raw.system_component == Some(1)
            || filled(raw.parent_key_name).is_some()
            || filled(raw.release_type).is_some_and(|kind| {
                ["Update", "Hotfix", "Security Update"]
                    .iter()
                    .any(|update| kind.eq_ignore_ascii_case(update))
            });
        if hidden {
            return None;
        }
        Some(Program {
            id,
            name: filled(raw.display_name)?,
            version: filled(raw.display_version),
            publisher: filled(raw.publisher),
            installed: filled(raw.install_date).and_then(|date| {
                let digits = date.len() == 8 && date.bytes().all(|b| b.is_ascii_digit());
                digits
                    .then(|| NaiveDate::parse_from_str(&date, "%Y%m%d").ok())
                    .flatten()
            }),
            declared_location: filled(raw.install_location)
                .and_then(|path| filled(Some(path.trim_matches('"').to_string())))
                .map(PathBuf::from),
            location: None,
            declared_size: raw
                .estimated_size
                .filter(|&kib| kib > 0)
                .map(|kib| u64::from(kib) * 1024),
            entry,
        })
    }

    /// Place sur le disque : la taille mesurée du dossier, sinon l'estimation de l'éditeur.
    pub fn size(&self, measured: Option<u64>) -> ProgramSize {
        match (measured, self.declared_size) {
            (Some(bytes), _) => ProgramSize::Measured(bytes),
            (None, Some(bytes)) => ProgramSize::Declared(bytes),
            (None, None) => ProgramSize::Unknown,
        }
    }
}

/// Programmes installés, par nom.
#[derive(Debug, Clone, Default)]
pub struct ProgramList {
    pub programs: Vec<Program>,
    pub incomplete: bool,
    /// ScanDisk est exécuté par un autre compte que celui de la session : les programmes
    /// propres à un compte ne sont pas dans la liste, ce ne sont pas ceux de l'utilisateur.
    pub other_account: bool,
}

impl ProgramList {
    /// Programmes à montrer : sans les composants du système, les mises à jour ni les entrées
    /// sans nom.
    pub fn new(raw: RawList) -> ProgramList {
        let mut seen = HashSet::new();
        let mut programs: Vec<Program> = raw
            .entries
            .into_iter()
            .filter(|(id, _)| !(raw.other_account && id.source == Source::User))
            .filter(|(id, _)| seen.insert((id.source, id.key.to_lowercase())))
            .filter_map(|(id, entry)| Program::new(id, entry))
            .collect();
        programs.sort_by_cached_key(|program| program.name.to_lowercase());
        ProgramList {
            programs,
            incomplete: raw.incomplete,
            other_account: raw.other_account,
        }
    }

    /// Lit le registre et résout les dossiers d'installation. À appeler hors du thread de
    /// l'interface.
    pub fn read() -> ProgramList {
        let mut list = ProgramList::new(platform::uninstall_entries());
        list.locate(platform::final_local_path);
        list
    }

    /// Résout les dossiers d'installation avec `resolve` (chemin final d'un dossier d'un
    /// disque local, sinon `None`).
    pub fn locate(&mut self, resolve: impl Fn(&Path) -> Option<PathBuf>) {
        for program in &mut self.programs {
            program.location = program
                .declared_location
                .as_deref()
                .and_then(|path| usable_location(path, &resolve));
        }
    }

    /// Programmes dont le dossier d'installation est `folder` (chemin final) ou le contient,
    /// le plus précis d'abord.
    pub fn at(&self, folder: &Path) -> Vec<&Program> {
        let Some(folder) = parts(folder) else {
            return Vec::new();
        };
        let mut found: Vec<(usize, &Program)> = self
            .programs
            .iter()
            .filter_map(|program| {
                let location = parts(program.location.as_deref()?)?;
                folder
                    .starts_with(&location)
                    .then_some((location.len(), program))
            })
            .collect();
        found.sort_by_key(|&(depth, _)| std::cmp::Reverse(depth));
        found.into_iter().map(|(_, program)| program).collect()
    }

    /// Autres programmes dont le dossier d'installation est `folder`, le contient ou s'y
    /// trouve : `folder` n'est alors pas propre à `id`.
    pub fn sharing(&self, folder: &Path, id: &EntryId) -> Vec<&Program> {
        let Some(folder) = parts(folder) else {
            return Vec::new();
        };
        self.programs
            .iter()
            .filter(|program| program.id != *id)
            .filter(|program| {
                program
                    .location
                    .as_deref()
                    .and_then(parts)
                    .is_some_and(|other| other.starts_with(&folder) || folder.starts_with(&other))
            })
            .collect()
    }
}

/// Chemin final d'un dossier d'installation déclaré, s'il est utilisable : résolu par
/// `resolve` et propre à un programme.
pub fn usable_location(
    declared: &Path,
    resolve: impl Fn(&Path) -> Option<PathBuf>,
) -> Option<PathBuf> {
    resolve(declared).filter(|path| !too_broad(path))
}

/// Taille allouée du dossier `location` (chemin final) dans une analyse terminée. `None` s'il
/// n'y figure pas ou si une partie de son contenu n'a pas été lue : ce serait un minimum.
pub fn measure_in_tree(tree: &Tree, location: &Path) -> Option<u64> {
    let id = node_at(tree, location)?;
    let error = |id: NodeId| tree.get(id).flags.contains(NodeFlags::ERROR);
    let partial = error(id) || tree.descendants(id).any(error);
    (!partial).then_some(tree.get(id).allocated)
}

/// Dossier `location` (chemin final) dans une analyse terminée, si son contenu a été lu.
pub fn node_at(tree: &Tree, location: &Path) -> Option<NodeId> {
    let root = parts(tree.root_real()?)?;
    let location = parts(location)?;
    let unread = [
        NodeFlags::LINK,
        NodeFlags::ERROR,
        NodeFlags::MOUNT_POINT,
        NodeFlags::SKIPPED,
    ];
    location
        .strip_prefix(root.as_slice())?
        .iter()
        .try_fold(NodeId::ROOT, |dir, name| {
            tree.children(dir).find(|&child| {
                let node = tree.get(child);
                node.is_dir()
                    && !unread.iter().any(|&flag| node.flags.contains(flag))
                    && node.name().to_string_lossy().to_lowercase() == *name
            })
        })
}

/// Dossier d'installation encore là après la désinstallation de `removed`, et sa taille
/// allouée. `None` s'il a disparu, s'il sert à un autre programme ou si on ne peut pas le
/// savoir. À appeler hors du thread de l'interface.
pub fn remaining(removed: &Program, installed: &ProgramList) -> Option<(PathBuf, u64)> {
    let folder = own_folder(removed, installed, platform::final_local_path)?;
    let size = measure(&folder, &CancelToken::default())?;
    Some((folder, size))
}

fn own_folder(
    removed: &Program,
    installed: &ProgramList,
    resolve: impl Fn(&Path) -> Option<PathBuf>,
) -> Option<PathBuf> {
    let known = !installed.incomplete && !installed.other_account;
    let folder = usable_location(removed.declared_location.as_deref()?, resolve)?;
    (known && installed.sharing(&folder, &removed.id).is_empty()).then_some(folder)
}

/// Taille allouée du dossier `location`, lue sur le disque. `None` si la lecture est annulée,
/// impossible ou incomplète.
pub fn measure(location: &Path, cancel: &CancelToken) -> Option<u64> {
    let options = ScanOptions {
        fast_ntfs: false,
        ..ScanOptions::default()
    };
    let outcome = scan(location, &options, cancel, &Progress::default()).ok()?;
    let whole = !outcome.cancelled && outcome.errors == 0;
    whole.then_some(outcome.tree.root().allocated)
}

/// Dossier commun à plusieurs programmes ou au compte, qui ne peut pas être celui d'un seul
/// programme. Vrai aussi hors d'un lecteur, et pour un chemin avec `.` ou `..`.
fn too_broad(path: &Path) -> bool {
    let Some(parts) = parts(path) else {
        return true;
    };
    let names: Vec<&str> = parts.iter().skip(1).map(String::as_str).collect();
    system_items::is_protected(path)
        || matches!(
            names.as_slice(),
            [] | ["users", _]
                | [
                    "program files" | "program files (x86)",
                    "common files" | "windowsapps"
                ]
                | ["programdata", "microsoft" | "package cache"]
                | [
                    "users",
                    _,
                    "appdata" | "desktop" | "documents" | "downloads" | "onedrive"
                ]
                | ["users", _, "appdata", _]
                | [
                    "users",
                    _,
                    "appdata",
                    "local",
                    "programs" | "packages" | "microsoft" | "temp"
                ]
        )
}

/// Lecteur puis noms d'un chemin local, en minuscules : deux chemins se comparent nom par
/// nom, jamais comme des textes.
fn parts(path: &Path) -> Option<Vec<String>> {
    let (letter, names) = system_items::local_parts(path)?;
    if names.iter().any(|name| name == "." || name == "..") {
        return None;
    }
    Some(
        std::iter::once(letter.to_lowercase().to_string())
            .chain(names.iter().map(|name| name.to_lowercase()))
            .collect(),
    )
}

fn filled(value: Option<String>) -> Option<String> {
    let value = value?;
    let value = value.trim();
    (!value.is_empty()).then(|| value.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Node, Totals};
    use std::ffi::OsStr;

    fn entry(key: &str, name: &str) -> (EntryId, RawEntry) {
        entry_in(Source::Machine64, key, name)
    }

    fn entry_in(source: Source, key: &str, name: &str) -> (EntryId, RawEntry) {
        (
            EntryId {
                source,
                key: key.to_string(),
            },
            RawEntry {
                display_name: Some(name.to_string()),
                ..RawEntry::default()
            },
        )
    }

    fn list(entries: Vec<(EntryId, RawEntry)>) -> ProgramList {
        ProgramList::new(RawList {
            entries,
            ..RawList::default()
        })
    }

    /// Programmes installés dans ces dossiers, déjà résolus.
    fn installed_in(places: &[(&str, &str)]) -> ProgramList {
        let mut list = list(
            places
                .iter()
                .map(|(name, location)| {
                    let (id, mut raw) = entry(name, name);
                    raw.install_location = Some(location.to_string());
                    (id, raw)
                })
                .collect(),
        );
        list.locate(|path| Some(path.to_path_buf()));
        list
    }

    fn names(programs: &[&Program]) -> Vec<String> {
        programs.iter().map(|p| p.name.clone()).collect()
    }

    #[test]
    fn system_components_updates_and_unnamed_entries_are_left_out() {
        let with = |key: &str, change: fn(&mut RawEntry)| {
            let (id, mut raw) = entry(key, key);
            change(&mut raw);
            (id, raw)
        };
        let shown = list(vec![
            with("outil", |_| {}),
            with("Éditeur", |raw| raw.system_component = Some(0)),
            with("sans-commande", |raw| raw.uninstall_string = None),
            with("verrou", |raw| raw.no_remove = Some(1)),
            with("composant", |raw| raw.system_component = Some(1)),
            with("correctif", |raw| {
                raw.parent_key_name = Some("Office".into());
            }),
            with("hotfix", |raw| raw.release_type = Some("hotfix".into())),
            with("securite", |raw| {
                raw.release_type = Some("Security Update".into());
            }),
            with("maj", |raw| raw.release_type = Some("Update".into())),
            with("sans-nom", |raw| raw.display_name = None),
            with("nom-vide", |raw| raw.display_name = Some("  ".into())),
        ]);
        let shown: Vec<&str> = shown.programs.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(shown, ["outil", "sans-commande", "verrou", "Éditeur"]);
    }

    #[test]
    fn a_remaining_folder_belongs_to_the_removed_program_only() {
        let mut before = installed_in(&[("Outil", r"C:\Program Files\Outil")]);
        let removed = before.programs.remove(0);
        let left = |installed: &ProgramList| {
            own_folder(&removed, installed, |path| Some(path.to_path_buf()))
        };
        let folder = Some(PathBuf::from(r"C:\Program Files\Outil"));
        assert_eq!(left(&before), folder);
        let neighbour = installed_in(&[("Autre", r"C:\Program Files\Outil2")]);
        assert_eq!(left(&neighbour), folder);
        for shared in [r"C:\Program Files\Outil", r"C:\Program Files\Outil\Module"] {
            assert_eq!(left(&installed_in(&[("Autre", shared)])), None, "{shared}");
        }
        assert_eq!(own_folder(&removed, &before, |_| None), None, "disparu");
        for unknown in [
            ProgramList {
                incomplete: true,
                ..ProgramList::default()
            },
            ProgramList {
                other_account: true,
                ..ProgramList::default()
            },
        ] {
            assert_eq!(left(&unknown), None);
        }
    }

    #[test]
    fn programs_of_another_account_are_not_shown_as_the_users() {
        let raw = RawList {
            entries: vec![
                entry("commun", "Commun"),
                entry_in(Source::User, "perso", "Perso"),
            ],
            incomplete: false,
            other_account: true,
        };
        let names = |raw| -> Vec<String> {
            let list = ProgramList::new(raw);
            list.programs.into_iter().map(|p| p.name).collect()
        };
        assert_eq!(names(raw.clone()), ["Commun"]);
        let own = RawList {
            other_account: false,
            ..raw
        };
        assert_eq!(names(own), ["Commun", "Perso"]);
    }

    #[test]
    fn the_same_key_counts_once_per_source() {
        let shown = list(vec![
            entry_in(Source::Machine64, "{A}", "Outil"),
            entry_in(Source::Machine64, "{a}", "Outil"),
            entry_in(Source::Machine32, "{A}", "Outil"),
            entry_in(Source::User, "{A}", "Outil"),
        ]);
        let sources: Vec<Source> = shown.programs.iter().map(|p| p.id.source).collect();
        assert_eq!(
            sources,
            [Source::Machine64, Source::Machine32, Source::User]
        );
    }

    #[test]
    fn values_are_cleaned_and_doubtful_ones_dropped() {
        let (id, _) = entry("x", "x");
        let read = |raw: RawEntry| {
            Program::new(
                id.clone(),
                RawEntry {
                    display_name: Some(" Outil ".into()),
                    ..raw
                },
            )
            .unwrap()
        };
        let program = read(RawEntry {
            display_version: Some("1.2 ".into()),
            publisher: Some(String::new()),
            install_date: Some("20261221".into()),
            install_location: Some(r#" "C:\Program Files\Outil\" "#.into()),
            estimated_size: Some(2048),
            ..RawEntry::default()
        });
        assert_eq!(program.name, "Outil");
        assert_eq!(program.version.as_deref(), Some("1.2"));
        assert_eq!(program.publisher, None);
        assert_eq!(program.installed, NaiveDate::from_ymd_opt(2026, 12, 21));
        assert_eq!(
            program.declared_location.as_deref(),
            Some(Path::new(r"C:\Program Files\Outil\"))
        );
        assert_eq!(program.declared_size, Some(2048 * 1024));
        for date in ["21/12/2026", "20261340", "2026122", "+2026122"] {
            let program = read(RawEntry {
                install_date: Some(date.into()),
                install_location: Some("\"\"".into()),
                estimated_size: Some(0),
                ..RawEntry::default()
            });
            assert_eq!(program.installed, None, "{date}");
            assert_eq!(program.declared_location, None);
            assert_eq!(program.declared_size, None);
        }
    }

    #[test]
    fn a_folder_matches_the_programs_installed_in_it_or_above() {
        let list = installed_in(&[
            ("App", r"C:\Program Files\App\"),
            ("App2", r"C:\Program Files\App2"),
            ("Module", r"\\?\C:\Program Files\App\Modules\Un"),
            ("Autre disque", r"D:\Program Files\App"),
        ]);
        let at = |path: &str| names(&list.at(Path::new(path)));
        assert_eq!(at(r"C:\Program Files\App"), ["App"]);
        assert_eq!(at(r"c:\PROGRAM FILES\app\Données"), ["App"]);
        assert_eq!(at(r"C:\Program Files\App2\bin"), ["App2"]);
        assert_eq!(
            at(r"C:\Program Files\App\modules\un\lib"),
            ["Module", "App"],
            "le plus précis d'abord"
        );
        for elsewhere in [
            r"C:\Program Files",
            r"C:\Program Files\App3",
            r"C:\Program Files\App\..\App2",
            r"\\poste\C$\Program Files\App",
            r"\\serveur\partage\App",
            "/opt/App",
        ] {
            assert!(at(elsewhere).is_empty(), "{elsewhere}");
        }
    }

    #[test]
    fn shared_folders_are_detected_in_both_directions() {
        let list = installed_in(&[
            ("App", r"C:\Program Files\Éditeur\App"),
            ("App2", r"C:\Program Files\Éditeur\App2"),
            ("Suite", r"C:\Program Files\Suite"),
            ("Suite, module", r"C:\Program Files\Suite\Module"),
        ]);
        let sharing = |name: &str| {
            let program = list.programs.iter().find(|p| p.name == name).unwrap();
            names(&list.sharing(program.location.as_deref().unwrap(), &program.id))
        };
        assert!(sharing("App").is_empty());
        assert_eq!(sharing("Suite"), ["Suite, module"]);
        assert_eq!(sharing("Suite, module"), ["Suite"]);
    }

    #[test]
    fn broad_shared_or_unresolved_locations_are_not_used() {
        let same = |path: &Path| Some(path.to_path_buf());
        for path in [
            r"C:\",
            r"C:\Windows",
            r"C:\Windows\System32\Outil",
            r"C:\Program Files",
            r"C:\Program Files (x86)\",
            r"C:\Program Files\Common Files",
            r"C:\Program Files\WindowsApps",
            r"C:\ProgramData",
            r"C:\ProgramData\Package Cache",
            r"C:\Users",
            r"C:\Users\Jean",
            r"C:\Users\Jean\Downloads",
            r"C:\Users\Jean\AppData",
            r"C:\Users\Jean\AppData\Roaming",
            r"C:\Users\Jean\AppData\Local\Programs",
            r"C:\Program Files\App\..",
            r"\\serveur\partage\App",
            r"\\poste\C$\Program Files\App",
            r"App",
            "",
        ] {
            assert_eq!(usable_location(Path::new(path), same), None, "{path}");
        }
        for path in [
            r"C:\Program Files\App",
            r"C:\Program Files\Common Files\Éditeur",
            r"C:\Users\Jean\AppData\Local\Programs\App",
            r"C:\Users\Jean\AppData\Roaming\App",
            r"D:\Jeux\App",
        ] {
            assert!(usable_location(Path::new(path), same).is_some(), "{path}");
        }
        // Le chemin final compte, pas celui qui est déclaré.
        let app = Path::new(r"C:\Program Files\App");
        assert_eq!(usable_location(app, |_| None), None);
        assert_eq!(
            usable_location(app, |_| Some(PathBuf::from(r"C:\Users\Jean"))),
            None
        );
    }

    #[test]
    fn size_comes_from_the_disk_then_from_the_publisher() {
        let (id, raw) = entry("x", "x");
        let mut program = Program::new(id, raw).unwrap();
        assert_eq!(program.size(None), ProgramSize::Unknown);
        program.declared_size = Some(5);
        assert_eq!(program.size(None), ProgramSize::Declared(5));
        assert_eq!(program.size(Some(0)), ProgramSize::Measured(0));
    }

    #[test]
    fn unknown_sizes_sort_last_in_both_directions() {
        let sizes = [
            ProgramSize::Unknown,
            ProgramSize::Declared(10),
            ProgramSize::Measured(30),
            ProgramSize::Measured(5),
        ];
        let sorted = |descending| {
            let mut sizes = sizes;
            sizes.sort_by(|a, b| a.compare(*b, descending));
            sizes.map(ProgramSize::bytes)
        };
        assert_eq!(sorted(true), [Some(30), Some(10), Some(5), None]);
        assert_eq!(sorted(false), [Some(5), Some(10), Some(30), None]);
    }

    /// Analyse de `C:\` : `Program Files\App` (100 alloués) et un lien `Program Files\Lien`.
    fn drive_tree() -> Tree {
        let node = |name: &str, flags| Node::new(OsStr::new(name).into(), flags);
        let mut tree = Tree::new(PathBuf::from(r"C:\"), None);
        tree.set_root_real(Some(PathBuf::from(r"\\?\C:\")));
        let programs = tree
            .push_children(NodeId::ROOT, vec![node("Program Files", NodeFlags::DIR)])
            .unwrap();
        let app = tree
            .push_children(
                programs,
                vec![
                    node("App", NodeFlags::DIR),
                    node("Lien", NodeFlags::DIR | NodeFlags::LINK),
                    node("Fermé", NodeFlags::DIR | NodeFlags::ERROR),
                ],
            )
            .unwrap();
        tree.add_to_ancestors(
            app,
            Totals {
                logical: 90,
                allocated: 100,
                files: 1,
                dirs: 0,
            },
        );
        tree
    }

    #[test]
    fn a_program_is_measured_in_the_current_scan() {
        let mut tree = drive_tree();
        let size = |tree: &Tree, path: &str| measure_in_tree(tree, Path::new(path));
        assert_eq!(size(&tree, r"C:\PROGRAM FILES\app"), Some(100));
        for absent in [
            r"C:\Program Files\App2",
            r"C:\Program Files\Lien",
            r"C:\Program Files\Fermé",
            r"D:\Program Files\App",
        ] {
            assert_eq!(size(&tree, absent), None, "{absent}");
        }
        // Un sous-dossier illisible : la taille lue ne serait qu'un minimum.
        assert!(node_at(&tree, Path::new(r"C:\Program Files")).is_some());
        assert_eq!(size(&tree, r"C:\Program Files"), None);
        // Le chemin réel de la racine compte, pas la lettre affichée.
        tree.set_root_real(Some(PathBuf::from(r"\\?\E:\Copie")));
        assert_eq!(size(&tree, r"C:\Program Files\App"), None);
        assert_eq!(size(&tree, r"E:\Copie\Program Files\App"), Some(100));
        tree.set_root_real(None);
        assert_eq!(size(&tree, r"C:\Program Files\App"), None);
    }

    #[cfg(unix)]
    #[test]
    fn an_unreadable_part_leaves_the_size_unknown() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("scandisk-partiel-{}", std::process::id()));
        let closed = dir.join("prive");
        std::fs::create_dir_all(&closed).unwrap();
        let mode = |mode| {
            std::fs::set_permissions(&closed, std::fs::Permissions::from_mode(mode)).unwrap();
        };
        mode(0o000);
        // root lit tout : rien à constater.
        let refused = std::fs::read_dir(&closed).is_err();
        let partial = measure(&dir, &CancelToken::new());
        mode(0o755);
        let whole = measure(&dir, &CancelToken::new());
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(partial.is_none(), refused);
        assert!(whole.is_some());
    }

    #[test]
    fn a_program_outside_the_scan_is_measured_on_the_disk() {
        let dir = std::env::temp_dir().join(format!("scandisk-programme-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("bin")).unwrap();
        std::fs::write(dir.join("bin/app.exe"), vec![1u8; 100_000]).unwrap();
        let read = measure(&dir, &CancelToken::new());
        let cancelled = CancelToken::new();
        cancelled.cancel();
        let stopped = measure(&dir, &cancelled);
        std::fs::remove_dir_all(&dir).unwrap();
        let gone = measure(&dir, &CancelToken::new());
        assert!(read.is_some_and(|bytes| bytes >= 100_000), "{read:?}");
        assert_eq!(stopped, None);
        assert_eq!(gone, None);
    }
}
