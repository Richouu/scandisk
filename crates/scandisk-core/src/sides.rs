//! De quel côté va un fichier en double : fichiers personnels, ou programmes et autres.
//!
//! Les copies d'un programme sont souvent utiles (chaque jeu garde ses bibliothèques) : elles
//! ne se mêlent pas aux photos et aux documents que l'utilisateur peut trier. La première
//! règle qui convient décide, d'après le chemin complet :
//! 1. dossier de programme, de jeu ou du système : programmes ;
//! 2. bibliothèque ou pilote, où qu'il soit : programmes ;
//! 3. Documents, Images, Bureau… : personnel, même d'un type inconnu ;
//! 4. ailleurs : personnel si le type est clair (document, photo, archive, installateur…) ;
//! 5. le reste : programmes et autres.

use std::path::{Path, PathBuf};

use crate::categories::{Category, dir_category, extension_of, name_category};
use crate::platform;
use crate::programs::ProgramList;
use crate::text::{self, Tr};

/// Liste où un groupe de doublons est rangé.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Side {
    Personal,
    Programs,
}

/// Pourquoi un fichier va du côté des programmes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Why {
    Trash,
    Steam,
    Games,
    System,
    Programs,
    Development,
    Cache,
    Wine,
    AppData,
    Hidden,
    Library,
    Unsure,
}

impl Side {
    pub const ALL: [Side; 2] = [Side::Personal, Side::Programs];

    pub fn label(self) -> &'static str {
        match self {
            Side::Personal => text::DUP_PERSONAL.get(),
            Side::Programs => text::DUP_PROGRAMS.get(),
        }
    }

    /// Suite d'une taille : « de copies en trop » ; du côté des programmes, une copie n'est
    /// pas « en trop ».
    pub fn copies(self) -> &'static str {
        match self {
            Side::Personal => text::DUP_EXTRA.get(),
            Side::Programs => text::DUP_EXTRA_PROGRAMS.get(),
        }
    }
}

impl Why {
    pub fn label(self) -> &'static str {
        let label: &Tr = match self {
            Why::Trash => &text::WHY_TRASH,
            Why::Steam => &text::WHY_STEAM,
            Why::Games => &text::WHY_GAMES,
            Why::System => &text::WHY_SYSTEM,
            Why::Programs => &text::WHY_PROGRAMS,
            Why::Development => &text::WHY_DEVELOPMENT,
            Why::Cache => &text::WHY_CACHE,
            Why::Wine => &text::WHY_WINE,
            Why::AppData => &text::WHY_APP_DATA,
            Why::Hidden => &text::WHY_HIDDEN,
            Why::Library => &text::WHY_LIBRARY,
            Why::Unsure => &text::WHY_UNSURE,
        };
        label.get()
    }
}

/// Dossiers de programmes et de pilotes, reconnus seulement à la racine d'un disque Windows.
const PROGRAM_ROOTS: &[&str] = &["program files", "program files (x86)", "programdata"];
const SYSTEM_ROOTS: &[&str] = &[
    "config.msi",
    "msocache",
    "perflogs",
    "nvidia",
    "amd",
    "intel",
];
/// Bibliothèques et pilotes (en plus de `libfoo.so.6`).
const LIBRARIES: &[&str] = &["dll", "so", "sys", "dylib", "ocx", "drv"];
const INSTALLERS: &[&str] = &["msi", "deb", "rpm", "appimage"];
/// Points de montage qui font partie du système, et non d'un autre disque.
const SYSTEM_MOUNTS: &[&str] = &[
    "boot", "efi", "etc", "home", "nix", "opt", "root", "snap", "usr", "var",
];

/// Emplacements de ce PC qui servent au tri, un chemin par liste de noms en minuscules.
#[derive(Debug, Clone, Default)]
pub struct Places {
    disks: Vec<Vec<String>>,
    homes: Vec<Vec<String>>,
    personal: Vec<Vec<String>>,
    programs: Vec<Vec<String>>,
}

impl Places {
    /// `disks` : points de montage ; `homes` : dossiers des comptes ; `personal` : Documents,
    /// Images… ; `programs` : dossiers d'installation des programmes connus.
    pub fn new(
        disks: Vec<PathBuf>,
        homes: Vec<PathBuf>,
        personal: Vec<PathBuf>,
        programs: Vec<PathBuf>,
    ) -> Places {
        let all = |paths: Vec<PathBuf>, least: usize| -> Vec<Vec<String>> {
            let names = paths.iter().map(|path| names(path));
            names.filter(|names| names.len() >= least).collect()
        };
        let mut disks = all(disks, 1);
        disks.retain(|disk| match disk.as_slice() {
            [only] if only == "tmp" => false,
            [top, ..] => !SYSTEM_MOUNTS.contains(&top.as_str()) && !top.starts_with("lib"),
            [] => false,
        });
        let homes = all(homes, 1);
        // Un compte peut déclarer son dossier entier comme « Bureau » : tout y serait personnel.
        let mut personal = all(personal, 2);
        personal.retain(|dir| home_len(&homes, dir).is_none_or(|len| dir.len() > len));
        Places {
            disks,
            homes,
            personal,
            programs: all(programs, 2),
        }
    }

    /// Emplacements lus sur ce PC, avec les dossiers d'installation que Windows connaît.
    pub fn read() -> Places {
        let homes = platform::homes();
        let personal = platform::personal_dirs(&homes);
        let installed = ProgramList::read().programs.into_iter();
        let installed = installed.filter_map(|program| program.location).collect();
        Places::new(platform::mount_points(), homes, personal, installed)
    }

    /// Raison qui met le fichier `path` (chemin complet) du côté des programmes ; `None` :
    /// fichier personnel.
    pub fn why(&self, path: &Path) -> Option<Why> {
        let names = names(path);
        let Some((file, dirs)) = names.split_last() else {
            return Some(Why::Unsure);
        };
        let place = self.place(dirs);
        if let Some(why) = self.folder(dirs, &place) {
            return Some(why);
        }
        let extension = extension_of(file.as_ref());
        let extension = extension.as_deref();
        if extension.is_some_and(|ext| LIBRARIES.contains(&ext))
            || name_category(file) == Some(Category::Program)
        {
            return Some(Why::Library);
        }
        let clear = extension.is_some_and(|ext| INSTALLERS.contains(&ext))
            || matches!(
                Category::of_extension(extension),
                Category::Document
                    | Category::Image
                    | Category::Video
                    | Category::Audio
                    | Category::Archive
                    | Category::Mail
                    | Category::DiskImage
                    | Category::Backup
            );
        (!clear && !self.is_personal(dirs, &place)).then_some(Why::Unsure)
    }

    /// Où commencent le compte et le disque dans `dirs`.
    fn place(&self, dirs: &[String]) -> Place {
        let name = |at: usize| dirs.get(at).map_or("", String::as_str);
        let windows = match name(0) {
            UNC => Some(3),
            drive if drive.ends_with(':') => Some(1),
            _ => None,
        };
        let mounted = self.disks.iter().filter(|disk| dirs.starts_with(disk));
        let mounted = mounted.map(Vec::len).max();
        if let Some(disk) = mounted.or(windows).filter(|_| windows.is_some()) {
            return Place {
                home: None,
                disk: Some(disk.min(dirs.len())),
            };
        }
        let usual = match (name(0), name(1)) {
            ("mnt" | "media", _) => Some(2),
            ("run", "media") => Some(4),
            _ => None,
        };
        let disk = mounted.or(usual);
        Place {
            home: home_len(&self.homes, dirs),
            disk: disk.map(|len| len.min(dirs.len())),
        }
    }

    /// Dossier de programme, de jeu ou du système au-dessus du fichier.
    fn folder(&self, dirs: &[String], place: &Place) -> Option<Why> {
        let name = |at: usize| dirs.get(at).map_or("", String::as_str);
        let base = match (place.home, place.disk) {
            (None, None) if name(0) == "tmp" => return Some(Why::Cache),
            (None, None) => return Some(Why::System),
            (home, disk) => home.max(disk).unwrap_or(0),
        };
        if name(0) == UNC && name(2) == "admin$" {
            return Some(Why::System);
        }
        let below = dirs.get(base..).unwrap_or_default();
        let forced = |at: usize| {
            let parent = at.checked_sub(1).and_then(|parent| below.get(parent));
            let root = at == 0 && place.disk == Some(base);
            dir_category(&below[at], parent.map(String::as_str), root)
        };
        let found: Vec<Category> = (0..below.len()).filter_map(forced).collect();
        if found.contains(&Category::Trash) {
            return Some(Why::Trash);
        }
        if found.contains(&Category::Games) {
            let steam = |name: &String| name == "steamapps" || name == "steamlibrary";
            return Some(if below.iter().any(steam) {
                Why::Steam
            } else {
                Why::Games
            });
        }
        let top = below.first().map_or("", String::as_str);
        if place.disk == Some(base) {
            if SYSTEM_ROOTS.contains(&top)
                || matches!(found.first(), Some(Category::System | Category::Backup))
            {
                return Some(Why::System);
            }
            if PROGRAM_ROOTS.contains(&top) {
                return Some(Why::Programs);
            }
        }
        if self.programs.iter().any(|dir| dirs.starts_with(dir)) {
            return Some(Why::Programs);
        }
        if below.iter().any(|name| name == "drive_c") {
            return Some(Why::Wine);
        }
        if found.contains(&Category::Development) {
            return Some(Why::Development);
        }
        if found.contains(&Category::Temporary) {
            return Some(Why::Cache);
        }
        if top == "users" && below.get(2).is_some_and(|name| name == "appdata") {
            return Some(Why::AppData);
        }
        let own = dirs.get(place.home?..).unwrap_or_default();
        if own.first().is_some_and(|name| name == "snap") {
            return Some(Why::AppData);
        }
        let hidden = own.iter().any(|name| name.starts_with('.'));
        hidden.then_some(Why::Hidden)
    }

    /// Dans Documents, Images, Bureau, OneDrive… d'un compte.
    fn is_personal(&self, dirs: &[String], place: &Place) -> bool {
        if self.personal.iter().any(|dir| dirs.starts_with(dir)) {
            return true;
        }
        // Comptes de ce PC, ou d'un disque Windows branché sur un autre.
        let from_home = place.home.and_then(|len| dirs.split_at_checked(len));
        let from_disk = place.disk.and_then(|len| dirs.get(len..));
        let (declared, folder) = match (from_home, from_disk) {
            (Some((home, own)), _) => {
                let declared = self.personal.iter().any(|dir| dir.starts_with(home));
                (declared, own.first())
            }
            (None, Some([users, _, folder, ..])) if users == "users" => (false, Some(folder)),
            _ => return false,
        };
        folder.is_some_and(|name| {
            name.starts_with("onedrive")
                || (!declared && text::PERSONAL_FOLDERS.contains(&name.as_str()))
        })
    }
}

/// Nombre de noms qui mènent au dossier du compte et à la racine du disque. Aucun des deux :
/// disque du système Linux.
#[derive(Debug)]
struct Place {
    home: Option<usize>,
    disk: Option<usize>,
}

fn home_len(homes: &[Vec<String>], dirs: &[String]) -> Option<usize> {
    let name = |at: usize| dirs.get(at).map(String::as_str);
    let usual = match (name(0), name(1), name(2)) {
        (Some("home"), Some(_), _) => Some(2),
        (Some("var"), Some("home"), Some(_)) => Some(3),
        (Some("root"), ..) => Some(1),
        _ => None,
    };
    let known = homes.iter().filter(|home| dirs.starts_with(home));
    known.map(Vec::len).max().or(usual)
}

/// Premier nom d'un chemin réseau `\\serveur\partage`.
const UNC: &str = r"\\";

/// Noms d'un chemin complet, en minuscules : `/home/Marie` ou `C:\Users\Marie`, quel que soit
/// le système (une analyse enregistrée s'ouvre sur un autre PC).
fn names(path: &Path) -> Vec<String> {
    let text = path.to_string_lossy();
    if text.starts_with('/') && !text.starts_with("//") {
        // Une analyse faite sous Linux et ouverte sous Windows : `/home/marie\Images`.
        let between = |c: char| c == '/' || (cfg!(windows) && c == '\\');
        let names = text.split(between).filter(|name| !name.is_empty());
        return names.map(str::to_lowercase).collect();
    }
    let text = text.replace('/', r"\");
    let (unc, rest) = match text.strip_prefix(r"\\?\") {
        Some(rest) => match rest.strip_prefix(r"UNC\") {
            Some(rest) => (true, rest),
            None => (false, rest),
        },
        None => match text.strip_prefix(UNC) {
            Some(rest) => (true, rest),
            None => (false, text.as_str()),
        },
    };
    let names = rest.split('\\').filter(|name| !name.is_empty());
    let first = unc.then(|| UNC.to_owned());
    first
        .into_iter()
        .chain(names.map(str::to_lowercase))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths(list: &[&str]) -> Vec<PathBuf> {
        list.iter().map(PathBuf::from).collect()
    }

    fn linux() -> Places {
        Places::new(
            paths(&["/", "/home", "/var/log", "/mnt/disque2", "/srv/data", "/boot"]),
            paths(&["/home/marie", "/home/paul"]),
            paths(&[
                "/home/marie/Images",
                "/home/marie/Mes papiers",
                "/home/marie/",
            ]),
            Vec::new(),
        )
    }

    fn windows() -> Places {
        Places::new(
            Vec::new(),
            Vec::new(),
            paths(&[r"D:\Mes photos", r"E:\"]),
            paths(&[r"D:\Compta\Logiciel"]),
        )
    }

    fn check(places: &Places, cases: &[(&str, Option<Why>)]) {
        for (path, why) in cases {
            assert_eq!(places.why(Path::new(path)), *why, "{path}");
        }
    }

    #[test]
    fn program_and_system_folders_come_first() {
        check(
            &linux(),
            &[
                ("/usr/share/doc/manuel.pdf", Some(Why::System)),
                ("/opt/logiciel/photo.jpg", Some(Why::System)),
                ("/var/log/rapport.pdf", Some(Why::System)),
                ("/tmp/photo.jpg", Some(Why::Cache)),
                ("/home/marie/.config/photo.jpg", Some(Why::Hidden)),
                ("/home/marie/Images/.vignettes/a.jpg", Some(Why::Hidden)),
                ("/home/marie/.cache/photo.jpg", Some(Why::Cache)),
                ("/home/marie/snap/firefox/a.pdf", Some(Why::AppData)),
                (
                    "/home/marie/.local/share/Steam/steamapps/common/Jeu/a.png",
                    Some(Why::Steam),
                ),
                (
                    "/home/marie/.local/share/Trash/files/a.jpg",
                    Some(Why::Trash),
                ),
                ("/home/marie/.wine/drive_c/a.pdf", Some(Why::Wine)),
                (
                    "/home/marie/Images/site/node_modules/logo.png",
                    Some(Why::Development),
                ),
                (
                    "/home/marie/code/target/debug/a.zip",
                    Some(Why::Development),
                ),
                ("/root/.config/a.pdf", Some(Why::Hidden)),
                ("/var/home/marie/.config/a.pdf", Some(Why::Hidden)),
                ("/mnt/disque2/SteamLibrary/a.png", Some(Why::Steam)),
                ("/run/media/marie/DISQUE/Windows/a.jpg", Some(Why::System)),
                (
                    "/run/media/marie/DISQUE/Program Files/X/a.jpg",
                    Some(Why::Programs),
                ),
            ],
        );
        check(
            &windows(),
            &[
                (r"C:\Windows\Web\Wallpaper\img0.jpg", Some(Why::System)),
                (
                    r"C:\Windows.old\Users\Jean\Documents\a.pdf",
                    Some(Why::System),
                ),
                (r"C:\NVIDIA\DisplayDriver\a.zip", Some(Why::System)),
                (r"C:\Program Files (x86)\X\manuel.pdf", Some(Why::Programs)),
                (r"C:\ProgramData\X\a.zip", Some(Why::Programs)),
                (r"C:\Users\Jean\AppData\Roaming\X\a.jpg", Some(Why::AppData)),
                (
                    r"\\?\C:\Users\Jean\AppData\Local\Temp\a.jpg",
                    Some(Why::Cache),
                ),
                (r"D:\Compta\Logiciel\modele.docx", Some(Why::Programs)),
                (r"D:\Compta\Logiciels\modele.docx", None),
                (r"D:\$RECYCLE.BIN\S-1-5-21\a.jpg", Some(Why::Trash)),
                (r"D:\Epic Games\Jeu\a.png", Some(Why::Games)),
                (r"\\poste\C$\Windows\a.jpg", Some(Why::System)),
                (r"\\poste\ADMIN$\a.jpg", Some(Why::System)),
            ],
        );
    }

    #[test]
    fn libraries_and_drivers_are_never_personal() {
        for name in [
            "a.dll",
            "A.DLL",
            "libx.so",
            "libx.so.6",
            "a.sys",
            "a.dylib",
            "a.ocx",
            "a.drv",
        ] {
            let path = Path::new("/home/marie/Images").join(name);
            assert_eq!(linux().why(&path), Some(Why::Library), "{name}");
            let path = PathBuf::from(format!(r"C:\Users\Jean\Documents\{name}"));
            assert_eq!(windows().why(&path), Some(Why::Library), "{name}");
        }
    }

    #[test]
    fn partages_keep_unknown_types() {
        check(
            &linux(),
            &[
                ("/home/marie/Images/plan.dwg", None),
                ("/home/marie/Mes papiers/coffre.kdbx", None),
                ("/home/marie/Images/installation.exe", None),
                ("/home/marie/OneDrive/plan.dwg", None),
                // Le compte a déclaré ses dossiers : celui-ci n'en est plus un.
                ("/home/marie/Documents/plan.dwg", Some(Why::Unsure)),
                // Rien de déclaré pour Paul : les noms habituels.
                ("/home/paul/Documents/plan.dwg", None),
                ("/home/paul/Téléchargements/plan.dwg", None),
                ("/home/paul/Projets/plan.dwg", Some(Why::Unsure)),
                ("/run/media/marie/DISQUE/Users/Jean/Desktop/plan.dwg", None),
            ],
        );
        check(
            &windows(),
            &[
                (r"C:\Users\Jean\Documents\plan.dwg", None),
                (r"C:\Users\Jean\OneDrive - Atelier\plan.dwg", None),
                (r"D:\Mes photos\plan.dwg", None),
                (r"\\?\D:\Mes photos\plan.dwg", None),
                // Un disque entier déclaré comme dossier personnel ne compte pas.
                (r"E:\plan.dwg", Some(Why::Unsure)),
                (r"C:\Users\Jean\plan.dwg", Some(Why::Unsure)),
            ],
        );
    }

    #[test]
    fn elsewhere_only_clear_types_are_personal() {
        let clear = [
            "a.pdf",
            "a.jpg",
            "a.mkv",
            "a.flac",
            "a.zip",
            "a.pst",
            "a.iso",
            "a.bak",
            "a.msi",
            "a.deb",
            "a.rpm",
            "a.AppImage",
        ];
        let unsure = [
            "a.exe", "a.dat", "a", "a.json", "a.py", "a.ttf", "a.db", "a.uasset",
        ];
        for folder in [
            "/mnt/disque2/Archives",
            "/srv/data",
            "/media/cle",
            "/home/marie/Tri",
        ] {
            let why = |name: &str| linux().why(&Path::new(folder).join(name));
            for name in clear {
                assert_eq!(why(name), None, "{folder}/{name}");
            }
            for name in unsure {
                assert_eq!(why(name), Some(Why::Unsure), "{folder}/{name}");
            }
        }
        for folder in [r"C:\Données", r"\\serveur\partage\Clients", r"D:"] {
            let why = |name: &str| windows().why(Path::new(&format!(r"{folder}\{name}")));
            for name in clear {
                assert_eq!(why(name), None, "{folder} {name}");
            }
            for name in unsure {
                assert_eq!(why(name), Some(Why::Unsure), "{folder} {name}");
            }
        }
    }

    /// Les emplacements réels de ce PC se lisent sans erreur.
    #[test]
    fn real_places_are_read() {
        let places = Places::read();
        #[cfg(unix)]
        assert_eq!(places.why(Path::new("/usr/lib/a.pdf")), Some(Why::System));
        #[cfg(windows)]
        assert!(!places.personal.is_empty());
        assert_eq!(
            places.why(Path::new(r"C:\Windows\a.pdf")),
            Some(Why::System)
        );
    }
}
