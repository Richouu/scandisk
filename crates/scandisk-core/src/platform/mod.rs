//! Code spécifique au système d'exploitation, isolé derrière `#[cfg]`.
//!
//! Chaque implémentation expose la même interface :
//! - [`VolumeCtx`] : informations sur le volume scanné (taille de cluster…) ;
//! - `file_info` : tailles logique/allouée et identité d'un fichier ;
//! - `dir_id` : identité d'un dossier (détection des boucles quand on suit les liens) ;
//! - `device_id` : identifiant du système de fichiers d'un élément ;
//! - `mount_table` : points de montage connus et montages réseau ;
//! - `default_excluded` : dossiers ignorés par défaut ;
//! - `modified_secs` : date de modification en secondes Unix ;
//! - `online_only` : fichier dont le contenu n'est qu'en ligne (Windows) ;
//! - `list_volumes` : volumes montés / lecteurs, avec leur espace total et libre ;
//! - `machine` : nom de l'ordinateur et session de l'utilisateur ;
//! - `work_area` : écran d'une fenêtre (Windows ; inconnu ailleurs) ;
//! - `uninstall_entries` : entrées de désinstallation du registre (Windows ; aucune ailleurs) ;
//! - `final_local_path` : chemin final d'un élément d'un disque local (Windows) ;
//! - `app_data_dirs` : dossiers où les programmes rangent leurs données (Windows) ;
//! - `mount_points`, `homes`, `personal_dirs` : disques, comptes et dossiers personnels ;
//! - `NativeSystem` : lancement d'un désinstalleur (Windows ; tout est refusé ailleurs) ;
//! - `windows_program` : chemin complet d'un programme de Windows ;
//! - `open_page_without_elevation` : page web ouverte sans les droits d'administrateur (Windows) ;
//! - `other_account` : la session est, ou peut être, celle d'un autre compte (Windows) ;
//! - `smb_share_path` : chemin local d'un partage `smb://serveur/partage`.

#[cfg(unix)]
mod udisks;
#[cfg(unix)]
mod unix;
#[cfg(unix)]
pub use unix::*;

#[cfg(windows)]
mod launch;
#[cfg(windows)]
mod registry;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use launch::{NativeSystem, open_page_without_elevation, windows_program};
#[cfg(windows)]
pub use registry::{uninstall_entries, uninstall_entry};
#[cfg(windows)]
pub use windows::*;

use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};

use crate::text::{self, COLON};

/// Identité stable d'un fichier sur la machine : `(dev, ino)` sous Unix,
/// `(numéro de série du volume, index de fichier)` sous Windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FileId {
    pub volume: u64,
    pub index: u64,
}

/// Résultat de la lecture des métadonnées d'un fichier.
#[derive(Debug, Clone, Copy, Default)]
pub struct FileInfo {
    /// Taille logique (contenu du fichier).
    pub logical: u64,
    /// Taille réellement allouée sur le disque.
    pub allocated: u64,
    /// Identité du fichier, si on a pu l'obtenir.
    pub id: Option<FileId>,
    /// Nombre de liens durs vers ce fichier (1 si inconnu).
    pub links: u32,
    /// Fichier « à la demande » dont le contenu n'est pas présent localement.
    pub cloud: bool,
}

/// Ce que le système viderait en vidant la corbeille, mesuré au moment de le demander.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BinContents {
    pub bytes: u64,
    /// Éléments mis à la corbeille (un dossier compte pour un).
    pub items: u64,
    /// Empreinte de la liste de premier niveau (noms et identités des éléments), relevée
    /// avant le parcours : elle est relue juste avant le vidage
    /// ([`recycle_bin_listing`]), qui n'a pas lieu si elle a changé.
    pub listing: u64,
    /// Un point de montage se trouve dans la corbeille : la vider peut effacer ce qu'il montre.
    pub mounted: bool,
}

/// Point de montage : chemin réel, et ce qui l'identifie (numéro, disque, dossier
/// monté).
pub type MountPlace = (PathBuf, Vec<u8>);

/// Bilan de « Libérer de l'espace ».
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FreeUpCount {
    /// Éléments marqués « non épinglés ».
    pub marked: u64,
    /// Éléments laissés tels quels : pas des fichiers du service de synchronisation.
    pub skipped: u64,
    /// Éléments illisibles, ou dont l'attribut n'a pas pu être posé.
    pub failed: u64,
}

/// Échec d'une mise à la corbeille ou d'une suppression définitive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrashError {
    /// Windows aurait supprimé l'élément définitivement au lieu de le recycler :
    /// l'opération a été arrêtée avant, rien n'a été supprimé.
    NotRecycled,
    /// L'élément n'est plus celui vérifié (identité relue juste avant l'action) : rien
    /// n'a été fait.
    Changed,
    /// Échec sans effet constaté, avec le message du système.
    Failed(String),
    /// Issue inconnue : le système n'a rendu compte d'aucun élément, ou son état d'arrêt
    /// n'a pas pu être lu. Jamais présentée comme une réussite.
    Unknown,
    /// Échec après un effet partiel : `recycled` éléments mis à la corbeille et `deleted`
    /// supprimés définitivement avant l'arrêt, d'après le compte rendu du système.
    Partial {
        recycled: u32,
        deleted: u32,
        reason: Option<String>,
    },
}

/// Compte rendu d'une mise à la corbeille par `IFileOperation` : ce que le suivi a vu
/// élément par élément, et le résultat de l'opération.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RecycleReport {
    /// `PreDeleteItem` sans recyclage possible : l'opération a été arrêtée.
    pub would_delete: bool,
    /// `PostDeleteItem` réussis avec un élément créé dans la corbeille.
    pub recycled: u32,
    /// `PostDeleteItem` réussis sans élément dans la corbeille : suppression définitive.
    pub deleted: u32,
    /// Premier `PostDeleteItem` en échec, avec le message du système.
    pub item_error: Option<String>,
    /// Erreur de `PerformOperations`.
    pub error: Option<String>,
    /// `GetAnyOperationsAborted`.
    pub aborted: bool,
    /// `GetAnyOperationsAborted` illisible.
    pub aborted_unknown: bool,
}

/// Ce que la mise à la corbeille a vraiment fait. Réussite seulement sans erreur, sans
/// arrêt et sans suppression définitive. Arrêtée avant tout effet : `NotRecycled` (le
/// recyclage n'était pas possible) ou `Failed`. Tout effet constaté avant un échec ou un
/// arrêt donne `Partial` : le message ne doit jamais dire que rien n'a été fait.
pub fn recycle_outcome(report: &RecycleReport, aborted_text: &str) -> Result<(), TrashError> {
    let reason = report
        .item_error
        .clone()
        .or_else(|| report.error.clone())
        .or_else(|| report.aborted.then(|| aborted_text.to_string()));
    let effect = report.recycled > 0 || report.deleted > 0;
    if effect && (report.deleted > 0 || report.would_delete || reason.is_some()) {
        return Err(TrashError::Partial {
            recycled: report.recycled,
            deleted: report.deleted,
            reason,
        });
    }
    match reason {
        _ if report.would_delete && !effect => Err(TrashError::NotRecycled),
        Some(reason) => Err(TrashError::Failed(reason)),
        None if effect && !report.aborted_unknown => Ok(()),
        None => Err(TrashError::Unknown),
    }
}

/// Pourquoi Windows ne mettrait pas un élément à la corbeille : il le supprimerait
/// définitivement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoRecycleBin {
    /// Partage réseau ou lecteur réseau : Windows ne garde pas les éléments supprimés.
    Network,
    /// Lecteur amovible (clé USB, carte mémoire).
    Removable,
    /// Corbeille désactivée pour ce lecteur (Propriétés de la Corbeille).
    Disabled,
    /// Élément plus grand que la taille maximale de la corbeille de ce lecteur.
    TooLarge,
    /// Windows a refusé de le recycler au moment de l'opération, pour une autre raison.
    Refused,
}

impl NoRecycleBin {
    /// Phrase d'avertissement de la confirmation de suppression définitive.
    pub fn warning(self) -> &'static str {
        match self {
            NoRecycleBin::Network => text::NO_BIN_NETWORK.get(),
            NoRecycleBin::Removable => text::NO_BIN_REMOVABLE.get(),
            NoRecycleBin::Disabled => text::NO_BIN_DISABLED.get(),
            NoRecycleBin::TooLarge => text::NO_BIN_TOO_LARGE.get(),
            NoRecycleBin::Refused => text::NO_BIN_REFUSED.get(),
        }
    }
}

/// Ce que ferait Windows d'un élément de `size` octets, d'après le lecteur qui le porte :
/// `drive_type` (`GetDriveTypeW`), `unc` (chemin `\\serveur\partage`), et les réglages
/// de la corbeille de ce volume pour le compte (`NukeOnDelete`, `MaxCapacity` en Mio),
/// absents si Windows ne les a pas encore écrits.
pub fn no_recycle_reason(
    unc: bool,
    drive_type: u32,
    nuke_on_delete: Option<u32>,
    max_capacity_mib: Option<u32>,
    size: u64,
) -> Option<NoRecycleBin> {
    const DRIVE_REMOVABLE: u32 = 2;
    const DRIVE_REMOTE: u32 = 4;
    const DRIVE_CDROM: u32 = 5;
    if unc || drive_type == DRIVE_REMOTE {
        return Some(NoRecycleBin::Network);
    }
    if matches!(drive_type, DRIVE_REMOVABLE | DRIVE_CDROM) {
        return Some(NoRecycleBin::Removable);
    }
    if nuke_on_delete.is_some_and(|nuke| nuke != 0) {
        return Some(NoRecycleBin::Disabled);
    }
    if max_capacity_mib.is_some_and(|max| size > u64::from(max) * 1024 * 1024) {
        return Some(NoRecycleBin::TooLarge);
    }
    None
}

/// Pourquoi « Libérer de l'espace » est refusé sur un chemin.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FreeUpRefusal {
    /// Hors d'une racine de synchronisation (Cloud Files) : un dossier nommé « OneDrive »
    /// n'en est pas forcément une, par exemple après la dissociation du compte.
    NotSynced,
    /// Le chemin, ou un de ses dossiers parents, est un lien ou une jonction.
    ThroughLink,
}

impl std::fmt::Display for FreeUpRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            FreeUpRefusal::NotSynced => text::FREE_UP_NOT_SYNCED.get(),
            FreeUpRefusal::ThroughLink => text::FREE_UP_THROUGH_LINK.get(),
        })
    }
}

impl std::error::Error for FreeUpRefusal {}

/// Table des montages lue au démarrage du scan.
#[derive(Debug, Clone, Default)]
pub struct MountTable {
    /// Tous les points de montage connus. `None` si la table est indisponible : on se
    /// rabat alors sur la comparaison des identifiants de périphérique.
    pub mount_points: Option<HashSet<PathBuf>>,
    /// Points de montage de systèmes de fichiers réseau (jamais traversés par défaut).
    pub network: HashSet<PathBuf>,
}

/// Ce que l'analyse fait d'un dossier ou d'un fichier du disque visible à plusieurs endroits.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Place {
    /// Compté à cet endroit.
    #[default]
    Counted,
    /// Compté ailleurs, mais traversé : un dossier compté ici se trouve plus bas.
    Crossed,
    /// Compté ailleurs, laissé de côté ici.
    Elsewhere,
}

/// [`Place`] des éléments visibles à plusieurs endroits : par dossier, puis par nom. Les autres
/// suivent le dossier qui les contient.
pub type Places = HashMap<PathBuf, HashMap<OsString, Place>>;

/// Nature d'un volume.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VolumeKind {
    Fixed,
    Removable,
    Network,
    Optical,
    Other,
}

/// Espace d'un volume, en octets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Space {
    pub total: u64,
    /// Espace disponible pour l'utilisateur courant.
    pub free: u64,
}

/// Volume monté (Linux) ou lecteur (Windows) proposé à l'analyse.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Volume {
    pub mount_point: PathBuf,
    /// Nom du volume (Windows) ou périphérique source (Linux).
    pub label: String,
    pub fs_type: String,
    pub kind: VolumeKind,
    /// `None` si l'espace n'a pas pu être lu (ou volume réseau non interrogé).
    pub space: Option<Space>,
}

/// Rectangle du bureau en pixels physiques : gauche, haut, largeur, hauteur.
pub type ScreenRect = [i32; 4];

/// Racine du partage réseau qui contient `path`, reconnue au chemin seul : `\\serveur\partage`
/// (ou `\\?\UNC\serveur\partage`) sous Windows, partage ouvert par le gestionnaire de
/// fichiers sous Linux (gvfs : `/run/user/N/gvfs/smb-share:…`, kio-fuse :
/// `/run/user/N/kio-fuse-…/smb/serveur/partage`). `None` pour un chemin local, ou pour un
/// partage monté ailleurs (lecteur réseau, montage NFS ou CIFS), reconnu par son volume.
pub fn network_root(path: &Path) -> Option<PathBuf> {
    let text = path.to_string_lossy();
    if let Some(rest) = text.strip_prefix(r"\\?\UNC\").or_else(|| {
        text.strip_prefix(r"\\")
            .filter(|r| !r.starts_with(['?', '.']))
    }) {
        let mut parts = rest.split(['\\', '/']).filter(|p| !p.is_empty());
        let (server, share) = (parts.next()?, parts.next()?);
        return Some(PathBuf::from(format!(r"\\{server}\{share}")));
    }
    let parts: Vec<&str> = text.split('/').collect();
    // ["", "run", "user", "1000", "gvfs" | "kio-fuse-XXXX", …]
    if parts.len() < 6 || parts[1] != "run" || parts[2] != "user" {
        return None;
    }
    let depth = match parts[4] {
        "gvfs" => 6,
        dir if dir.starts_with("kio-fuse-") => 8,
        _ => return None,
    };
    (parts.len() >= depth && parts[depth - 1..depth].iter().all(|p| !p.is_empty()))
        .then(|| PathBuf::from(parts[..depth].join("/")))
}

/// Adresse `smb://[compte@]serveur/partage[/chemin]`, découpée, pourcentages décodés.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SmbUrl {
    pub server: String,
    pub share: String,
    /// Dossiers sous le partage.
    pub rest: Vec<String>,
}

impl SmbUrl {
    /// `None` si `arg` n'est pas une adresse `smb://` avec un serveur et un partage, ou
    /// si elle pourrait sortir du partage : un élément `..`, un séparateur encodé (`%2F`,
    /// `%5C`) dans un élément, ou un `:` après le serveur (`C:` remplacerait le chemin
    /// sous Windows). Les éléments `.` et vides sont ignorés.
    pub fn parse(arg: &str) -> Option<SmbUrl> {
        let rest = arg.get(SMB_SCHEME.len()..).filter(|_| is_smb_url(arg))?;
        let parts: Vec<String> = rest
            .split('/')
            .map(percent_decode)
            .filter(|p| !p.is_empty() && p != ".")
            .collect();
        let escapes = |(i, p): (usize, &String)| {
            p == ".." || p.contains(['/', '\\', '\0']) || (i > 0 && p.contains(':'))
        };
        if parts.iter().enumerate().any(escapes) {
            return None;
        }
        let mut parts = parts.into_iter();
        let host = parts.next()?;
        let server = host.rsplit_once('@').map_or(host.as_str(), |(_, s)| s);
        Some(SmbUrl {
            server: server.to_string(),
            share: parts.next()?,
            rest: parts.collect(),
        })
    }
}

const SMB_SCHEME: &str = "smb://";

/// `arg` commence par `smb://` (sans tenir compte de la casse).
pub fn is_smb_url(arg: &str) -> bool {
    arg.get(..SMB_SCHEME.len())
        .is_some_and(|s| s.eq_ignore_ascii_case(SMB_SCHEME))
}

/// Décode les `%XX` d'un élément d'adresse ; un `%` mal formé est gardé tel quel.
pub(crate) fn percent_decode(part: &str) -> String {
    let bytes = part.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = bytes
            .get(i + 1..i + 3)
            .and_then(|h| std::str::from_utf8(h).ok())
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        match (bytes[i], hex) {
            (b'%', Some(byte)) => {
                out.push(byte);
                i += 3;
            }
            (byte, _) => {
                out.push(byte);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Chemin à analyser pour l'argument `arg` : une adresse `smb://` devient le chemin du
/// partage (`\\serveur\partage` sous Windows, partage déjà ouvert sous Linux) ; tout
/// autre argument est rendu tel quel.
pub fn resolve_arg(arg: &Path) -> io::Result<PathBuf> {
    let Some(text) = arg.to_str().filter(|t| is_smb_url(t)) else {
        return Ok(arg.to_path_buf());
    };
    let url = SmbUrl::parse(text)
        .ok_or_else(|| io::Error::other(format!("{text}{COLON}{}", text::SMB_INCOMPLETE.get())))?;
    let share = smb_share_path(&url.server, &url.share).ok_or_else(|| {
        io::Error::other(format!(
            "smb://{}/{}{COLON}{}",
            url.server,
            url.share,
            text::SMB_NOT_OPEN.get()
        ))
    })?;
    Ok(url.rest.iter().fold(share, |path, part| path.join(part)))
}

/// Chemin reçu en argument (fenêtre et ligne de commande). Windows : un lecteur passé sous la
/// forme `"C:\"` (par l'Explorateur, ou saisi ainsi dans cmd) arrive en `C:"`, la barre
/// oblique inverse y protégeant le guillemet. Un nom Windows ne contient jamais de guillemet,
/// donc un guillemet final redevient la barre oblique inverse.
pub fn path_arg(arg: impl Into<OsString>) -> PathBuf {
    let arg = arg.into();
    if cfg!(windows)
        && let Some(path) = arg.to_str().and_then(|a| a.strip_suffix('"'))
    {
        return PathBuf::from(format!("{path}\\"));
    }
    PathBuf::from(arg)
}

/// Arguments de la ligne de commande. Windows : `"N:\" --health` saisi dans cmd arrive en un
/// seul argument, `N:" --health` : la barre oblique inverse protège le guillemet, et la suite
/// reste entre guillemets. Un nom Windows ne contient jamais de guillemet : l'argument est
/// coupé au premier guillemet, qui redevient la barre oblique inverse, et la suite est
/// redécoupée aux espaces.
pub fn command_line(args: impl IntoIterator<Item = OsString>) -> Vec<OsString> {
    let mut out = Vec::new();
    for arg in args {
        match arg
            .to_str()
            .filter(|_| cfg!(windows))
            .and_then(|a| a.split_once('"'))
        {
            Some((path, rest)) => {
                out.push(OsString::from(format!("{path}\\")));
                out.extend(
                    rest.split_whitespace()
                        .map(|word| OsString::from(word.replace('"', ""))),
                );
            }
            None => out.push(arg),
        }
    }
    out
}

/// Arrondit `size` au multiple supérieur de `unit` (unit = 0 : inchangé).
pub fn round_up(size: u64, unit: u64) -> u64 {
    if unit == 0 {
        return size;
    }
    size.div_ceil(unit).saturating_mul(unit)
}

#[cfg(test)]
mod tests {
    use super::{
        NoRecycleBin, RecycleReport, SmbUrl, TrashError, command_line, network_root,
        no_recycle_reason, path_arg, percent_decode, recycle_outcome, round_up,
    };
    use std::path::{Path, PathBuf};

    #[test]
    fn closing_quote_after_a_drive_becomes_a_backslash() {
        assert_eq!(path_arg("dossier"), PathBuf::from("dossier"));
        if cfg!(windows) {
            assert_eq!(path_arg("N:\""), PathBuf::from("N:\\"));
            assert_eq!(
                path_arg("C:\\Users\\Jean\""),
                PathBuf::from("C:\\Users\\Jean\\")
            );
        } else {
            assert_eq!(path_arg("a\""), PathBuf::from("a\""));
        }
    }

    #[test]
    fn options_after_a_quoted_drive_are_kept() {
        let line = |args: &[&str]| -> Vec<String> {
            command_line(args.iter().map(std::ffi::OsString::from))
                .into_iter()
                .map(|a| a.to_string_lossy().into_owned())
                .collect()
        };
        assert_eq!(
            line(&["scandisk-cli", "N:", "--health"]),
            ["scandisk-cli", "N:", "--health"]
        );
        if cfg!(windows) {
            assert_eq!(
                line(&["scandisk-cli", "N:\" --health -q  --depth 0"]),
                ["scandisk-cli", "N:\\", "--health", "-q", "--depth", "0"]
            );
            assert_eq!(line(&["scandisk-cli", "N:\""]), ["scandisk-cli", "N:\\"]);
        } else {
            assert_eq!(line(&["x", "a\" b"]), ["x", "a\" b"]);
        }
    }

    #[test]
    fn smb_urls_are_split_and_decoded() {
        let url = |server: &str, share: &str, rest: &[&str]| SmbUrl {
            server: server.into(),
            share: share.into(),
            rest: rest.iter().map(|s| s.to_string()).collect(),
        };
        assert_eq!(
            SmbUrl::parse("smb://nas/photos"),
            Some(url("nas", "photos", &[]))
        );
        assert_eq!(
            SmbUrl::parse("SMB://bob@NAS.local/Mes%20Photos/2024/été/"),
            Some(url("NAS.local", "Mes Photos", &["2024", "été"]))
        );
        assert_eq!(
            SmbUrl::parse("smb://domaine;bob@nas//compta"),
            Some(url("nas", "compta", &[]))
        );
        assert_eq!(SmbUrl::parse("smb://nas"), None, "partage manquant");
        assert_eq!(SmbUrl::parse("smb:/nas/photos"), None);
        assert_eq!(SmbUrl::parse("/srv/smb://x"), None);
        assert_eq!(
            SmbUrl::parse("smb://nas/photos/./2024/."),
            Some(url("nas", "photos", &["2024"])),
            "« . » ignoré"
        );
        for escape in [
            "smb://serveur/partage/../..",
            "smb://serveur/partage/a/../../b",
            "smb://serveur/..",
            "smb://serveur/partage/%2E%2E",
            "smb://serveur/partage/..%2F..%2Fetc",
            "smb://serveur/partage/a%5C..%5C..",
            "smb://serveur/partage/C:/Windows",
        ] {
            assert_eq!(SmbUrl::parse(escape), None, "{escape}");
        }
        assert_eq!(percent_decode("100%25%2"), "100%%2");
        assert_eq!(percent_decode("%C3%A9t%C3%A9"), "été");
    }

    #[test]
    fn plain_paths_are_kept_and_bad_smb_urls_refused() {
        let plain = Path::new("/srv/moi/smb:");
        assert_eq!(super::resolve_arg(plain).ok(), Some(plain.to_path_buf()));
        let error = super::resolve_arg(Path::new("smb://nas")).expect_err("incomplète");
        assert!(
            error
                .to_string()
                .contains(crate::text::SMB_INCOMPLETE.get())
        );
        let error = super::resolve_arg(Path::new("smb://nas/partage/../.."))
            .expect_err("sortie du partage");
        assert!(
            error
                .to_string()
                .contains(crate::text::SMB_INCOMPLETE.get())
        );
    }

    #[cfg(windows)]
    #[test]
    fn smb_urls_become_unc_paths_on_windows() {
        assert_eq!(
            super::resolve_arg(Path::new("smb://nas/photos/2024")).ok(),
            Some(PathBuf::from(r"\\nas\photos\2024"))
        );
    }

    #[test]
    fn network_shares_are_recognised_from_their_path() {
        let root = |p: &str| network_root(Path::new(p));
        let unc = Some(PathBuf::from(r"\\serveur\Partage"));
        assert_eq!(root(r"\\serveur\Partage"), unc);
        assert_eq!(root(r"\\serveur\Partage\Compta\2026"), unc);
        assert_eq!(root(r"\\?\UNC\serveur\Partage\Compta"), unc);
        assert_eq!(root(r"\\serveur"), None, "serveur sans partage");
        assert_eq!(root(r"\\?\C:\Users"), None);
        assert_eq!(root(r"\\.\PhysicalDrive0"), None);
        assert_eq!(root(r"C:\Users"), None);
        assert_eq!(
            root("/run/user/1000/gvfs/smb-share:server=nas,share=photos/2024"),
            Some(PathBuf::from(
                "/run/user/1000/gvfs/smb-share:server=nas,share=photos"
            ))
        );
        assert_eq!(
            root("/run/user/1000/kio-fuse-AbCd/smb/nas/photos/2024"),
            Some(PathBuf::from("/run/user/1000/kio-fuse-AbCd/smb/nas/photos"))
        );
        assert_eq!(root("/run/user/1000/gvfs"), None);
        assert_eq!(root("/run/user/1000/kio-fuse-AbCd/smb/nas"), None);
        assert_eq!(root("/srv/moi/gvfs/x/y"), None);
        assert_eq!(root("/mnt/nas/photos"), None, "reconnu par son volume");
    }

    #[test]
    fn rounding() {
        assert_eq!(round_up(0, 4096), 0);
        assert_eq!(round_up(1, 4096), 4096);
        assert_eq!(round_up(4096, 4096), 4096);
        assert_eq!(round_up(4097, 4096), 8192);
        assert_eq!(round_up(7, 0), 7);
    }

    /// Compte rendu de `IFileOperation` : un effet constaté avant un échec ou un arrêt
    /// n'est jamais présenté comme « rien n'a été fait ».
    #[test]
    fn recycle_outcome_reports_what_really_happened() {
        let out = |report: RecycleReport| recycle_outcome(&report, "arrêt");
        assert_eq!(
            out(RecycleReport {
                recycled: 1,
                ..Default::default()
            }),
            Ok(())
        );
        assert_eq!(
            out(RecycleReport {
                would_delete: true,
                aborted: true,
                error: Some("E_ABORT".into()),
                ..Default::default()
            }),
            Err(TrashError::NotRecycled)
        );
        assert_eq!(
            out(RecycleReport {
                item_error: Some("accès refusé".into()),
                error: Some("E_FAIL".into()),
                ..Default::default()
            }),
            Err(TrashError::Failed("accès refusé".into()))
        );
        assert_eq!(
            out(RecycleReport {
                aborted: true,
                ..Default::default()
            }),
            Err(TrashError::Failed("arrêt".into()))
        );
        assert_eq!(
            out(RecycleReport {
                would_delete: true,
                recycled: 2,
                aborted: true,
                ..Default::default()
            }),
            Err(TrashError::Partial {
                recycled: 2,
                deleted: 0,
                reason: Some("arrêt".into())
            })
        );
        assert_eq!(
            out(RecycleReport {
                recycled: 3,
                item_error: Some("fichier ouvert".into()),
                ..Default::default()
            }),
            Err(TrashError::Partial {
                recycled: 3,
                deleted: 0,
                reason: Some("fichier ouvert".into())
            })
        );
        assert_eq!(
            out(RecycleReport::default()),
            Err(TrashError::Unknown),
            "aucun compte rendu"
        );
        assert_eq!(
            out(RecycleReport {
                recycled: 1,
                aborted_unknown: true,
                ..Default::default()
            }),
            Err(TrashError::Unknown),
            "état d'arrêt illisible"
        );
        assert_eq!(
            out(RecycleReport {
                deleted: 1,
                ..Default::default()
            }),
            Err(TrashError::Partial {
                recycled: 0,
                deleted: 1,
                reason: None
            })
        );
    }

    /// Cas mesurés en VM : partage réseau, clé FAT32, corbeille désactivée et élément plus
    /// grand que la corbeille sont supprimés définitivement par Windows ; NTFS ou exFAT sur
    /// un disque fixe vont à la corbeille.
    #[test]
    fn items_windows_would_not_recycle() {
        const FIXED: u32 = 3;
        let mib = 1024 * 1024;
        assert_eq!(
            no_recycle_reason(true, FIXED, None, None, 1),
            Some(NoRecycleBin::Network)
        );
        assert_eq!(
            no_recycle_reason(false, 4, None, None, 1),
            Some(NoRecycleBin::Network)
        );
        assert_eq!(
            no_recycle_reason(false, 2, None, None, 1),
            Some(NoRecycleBin::Removable)
        );
        assert_eq!(
            no_recycle_reason(false, 5, None, None, 1),
            Some(NoRecycleBin::Removable)
        );
        assert_eq!(
            no_recycle_reason(false, FIXED, Some(1), Some(5284), 1),
            Some(NoRecycleBin::Disabled)
        );
        assert_eq!(
            no_recycle_reason(false, FIXED, Some(0), Some(1), 3_000_000),
            Some(NoRecycleBin::TooLarge)
        );
        assert_eq!(no_recycle_reason(false, FIXED, Some(0), Some(1), mib), None);
        assert_eq!(
            no_recycle_reason(false, FIXED, None, None, 3_000_000_000),
            None
        );
        assert_eq!(
            no_recycle_reason(false, FIXED, Some(0), Some(5284), 3_000_000),
            None
        );
        assert_eq!(no_recycle_reason(false, 0, None, None, 1), None);
    }
}
