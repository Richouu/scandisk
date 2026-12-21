//! Fichiers et dossiers système de Windows qui intriguent les clients : ce que c'est, et
//! ce qu'on peut en faire sans risque.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use crate::cleanup::root_parts;
use crate::{platform, text};

/// Dossiers à la racine d'un lecteur Windows qu'on ne met pas à la corbeille, ni eux ni
/// leur contenu : la corbeille elle-même, les points de restauration, l'environnement
/// de récupération et le démarrage.
const PROTECTED_TREES: [&str; 6] = [
    "$Recycle.Bin",
    "System Volume Information",
    "Recovery",
    "$WinREAgent",
    "Boot",
    "Config.Msi",
];

/// Éléments à la racine d'un lecteur Windows qu'on ne met pas à la corbeille eux-mêmes
/// (leur contenu reste libre) : dossiers du système et fichiers que Windows garde ouverts.
const PROTECTED_ITEMS: [&str; 9] = [
    "Windows",
    "Users",
    "Documents and Settings",
    "pagefile.sys",
    "hiberfil.sys",
    "swapfile.sys",
    "bootmgr",
    "BOOTNXT",
    "DumpStack.log.tmp",
];

/// Dossiers de `Windows` qu'on ne met pas à la corbeille, ni eux ni leur contenu, sur
/// un lecteur dont le dossier `Windows` n'est pas celui du système en marche (ancienne
/// installation, disque d'un autre poste). Celui du système est protégé en entier.
const PROTECTED_WINDOWS_TREES: [&str; 4] = ["System32", "SysWOW64", "WinSxS", "servicing"];

/// Dossiers des programmes installés et de leurs données, à la racine d'un lecteur : eux-mêmes
/// ne sont jamais mis à la corbeille ; leur contenu peut l'être, après un avertissement
/// (voir [`in_program_folder`]).
const PROGRAM_TREES: [&str; 3] = ["Program Files", "Program Files (x86)", "ProgramData"];

/// Dossier Windows du système en marche (%SystemRoot%), protégé en entier. Sans valeur
/// du système (Linux), `C:\Windows`, son emplacement par défaut.
fn system_root() -> &'static Path {
    static ROOT: OnceLock<PathBuf> = OnceLock::new();
    ROOT.get_or_init(|| platform::system_root().unwrap_or_else(|| PathBuf::from(r"C:\Windows")))
}

/// Élément système de Windows qu'on ne peut pas mettre à la corbeille : la corbeille et ce
/// qu'elle contient, tout le dossier Windows du système (%SystemRoot%), les dossiers et
/// fichiers du système à la racine d'un lecteur. Reconnu à son chemin depuis la lettre de
/// lecteur ou depuis un partage administratif (`\\poste\C$`, `\\poste\ADMIN$`), sans
/// tenir compte de la casse. Faux hors d'un lecteur Windows.
pub fn is_protected(path: &Path) -> bool {
    protected_in(path, system_root())
}

/// Élément rangé dans un dossier de programmes (`Program Files`, `Program Files (x86)`,
/// `ProgramData` à la racine d'un lecteur ou d'un partage administratif `\\poste\X$`) :
/// sa mise à la corbeille peut casser un programme installé, on avertit avant de la
/// confirmer. Faux pour ces dossiers eux-mêmes, qui sont protégés, et hors d'un lecteur
/// Windows.
pub fn in_program_folder(path: &Path) -> bool {
    let Some((Place::Drive(_) | Place::Share(_), names)) = locate(path) else {
        return false;
    };
    match names.as_slice() {
        [top, _, ..] => PROGRAM_TREES.iter().any(|n| n.eq_ignore_ascii_case(top)),
        _ => false,
    }
}

fn protected_in(path: &Path, system_root: &Path) -> bool {
    let Some((place, names)) = locate(path) else {
        return false;
    };
    let letter = match place {
        // `\\poste\ADMIN$` : le dossier Windows de ce poste.
        Place::AdminWindows => return true,
        Place::Drive(letter) | Place::Share(letter) => letter,
    };
    let same = |a: &str, b: &str| a.eq_ignore_ascii_case(b);
    let in_system_root = locate(system_root).is_some_and(|(root_place, root_names)| {
        matches!(root_place, Place::Drive(root) if root.eq_ignore_ascii_case(&letter))
            && !root_names.is_empty()
            && names.len() >= root_names.len()
            && root_names.iter().zip(&names).all(|(a, b)| same(a, b))
    });
    if in_system_root {
        return true;
    }
    let [top, rest @ ..] = names.as_slice() else {
        return false;
    };
    // Sur un partage administratif, la lettre du système du serveur est inconnue : tout
    // dossier `Windows` à la racine du partage est protégé en entier.
    if matches!(place, Place::Share(_)) && same(top, "Windows") {
        return true;
    }
    let named = |list: &[&str], name: &str| list.iter().any(|n| same(n, name));
    named(&PROTECTED_TREES, top)
        || (rest.is_empty() && named(&PROTECTED_ITEMS, top))
        || (rest.is_empty() && named(&PROGRAM_TREES, top))
        || (same(top, "Windows")
            && rest
                .first()
                .is_some_and(|name| named(&PROTECTED_WINDOWS_TREES, name)))
}

/// Où mène un chemin Windows.
enum Place {
    /// Lecteur local (`C:\…`).
    Drive(char),
    /// Partage administratif d'un lecteur (`\\poste\C$\…`), d'un poste qui peut être
    /// un autre.
    Share(char),
    /// `\\poste\ADMIN$\…` : le dossier Windows du poste.
    AdminWindows,
}

/// Lecteur ou partage administratif d'un chemin Windows (aussi sous la forme
/// `\\?\UNC\…`), et noms qui suivent. Sans lecteur ni partage administratif (chemin
/// Linux, partage ordinaire), `None`.
fn locate(path: &Path) -> Option<(Place, Vec<String>)> {
    let text = path.to_string_lossy().replace('/', "\\");
    let names = |rest: &str| -> Vec<String> {
        rest.split('\\')
            .filter(|name| !name.is_empty())
            .map(str::to_owned)
            .collect()
    };
    let (local, unc) = match text.strip_prefix(r"\\?\") {
        Some(rest) => (rest, rest.strip_prefix(r"UNC\")),
        None => (text.as_str(), text.strip_prefix(r"\\")),
    };
    if let Some(unc) = unc {
        let mut parts = names(unc).into_iter();
        parts.next()?;
        let share = parts.next()?;
        let rest: Vec<String> = parts.collect();
        if share.eq_ignore_ascii_case("ADMIN$") {
            return Some((Place::AdminWindows, rest));
        }
        return match share.as_bytes() {
            [letter, b'$'] if letter.is_ascii_alphabetic() => {
                Some((Place::Share(char::from(*letter)), rest))
            }
            _ => None,
        };
    }
    let mut parts = names(local);
    let letter = match parts.first().map(String::as_bytes) {
        Some([letter, b':']) if letter.is_ascii_alphabetic() => char::from(*letter),
        _ => return None,
    };
    parts.remove(0);
    Some((Place::Drive(letter), parts))
}

/// Lettre et noms d'un chemin d'un lecteur (`C:\…`, `\\?\C:\…`). `None` pour un partage, même
/// administratif, et hors de Windows.
pub(crate) fn local_parts(path: &Path) -> Option<(char, Vec<String>)> {
    match locate(path)? {
        (Place::Drive(letter), names) => Some((letter, names)),
        _ => None,
    }
}

/// Élément que l'Explorateur ne montre que dans sa Corbeille : le dossier `$Recycle.Bin`
/// d'un lecteur, ou la corbeille du compte `sid` et son contenu. La corbeille d'un autre
/// compte reste visible dans `$Recycle.Bin`.
pub fn shown_in_recycle_bin(path: &Path, sid: Option<&str>) -> bool {
    let parts = root_parts(path);
    let [drive, top, rest @ ..] = parts.as_slice() else {
        return false;
    };
    drive.len() == 2
        && drive.ends_with(':')
        && top.eq_ignore_ascii_case("$Recycle.Bin")
        && rest
            .first()
            .is_none_or(|name| sid.is_some_and(|sid| name.eq_ignore_ascii_case(sid)))
}

/// Explication d'un élément système reconnu à son nom (sans tenir compte de la casse),
/// ou `None`.
pub fn explain(name: &OsStr, is_dir: bool) -> Option<&'static str> {
    let name = name.to_str()?.to_ascii_lowercase();
    let explanation = match (name.as_str(), is_dir) {
        ("pagefile.sys", false) => text::EXPLAIN_PAGEFILE.get(),
        ("swapfile.sys", false) => text::EXPLAIN_SWAPFILE.get(),
        ("hiberfil.sys", false) => text::EXPLAIN_HIBERFIL.get(),
        ("winsxs", true) => text::EXPLAIN_WINSXS.get(),
        ("windows.old", true) => text::EXPLAIN_WINDOWS_OLD.get(),
        ("$recycle.bin", true) => text::EXPLAIN_RECYCLE_BIN.get(),
        ("system volume information", true) => text::EXPLAIN_SYSTEM_VOLUME.get(),
        _ => return None,
    };
    Some(explanation)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_system_items_are_explained_whatever_the_case() {
        assert_eq!(
            explain(OsStr::new("pagefile.sys"), false),
            Some(text::EXPLAIN_PAGEFILE.get())
        );
        assert_eq!(
            explain(OsStr::new("HIBERFIL.SYS"), false),
            Some(text::EXPLAIN_HIBERFIL.get())
        );
        assert_eq!(
            explain(OsStr::new("swapfile.sys"), false),
            Some(text::EXPLAIN_SWAPFILE.get())
        );
        assert_eq!(
            explain(OsStr::new("WinSxS"), true),
            Some(text::EXPLAIN_WINSXS.get())
        );
        assert_eq!(
            explain(OsStr::new("Windows.old"), true),
            Some(text::EXPLAIN_WINDOWS_OLD.get())
        );
        assert_eq!(
            explain(OsStr::new("$Recycle.Bin"), true),
            Some(text::EXPLAIN_RECYCLE_BIN.get())
        );
        assert_eq!(
            explain(OsStr::new("System Volume Information"), true),
            Some(text::EXPLAIN_SYSTEM_VOLUME.get())
        );
    }

    #[test]
    fn recycle_bin_and_system_items_are_protected_whatever_the_case() {
        for path in [
            r"C:\$Recycle.Bin",
            r"C:\$RECYCLE.BIN\S-1-5-21-1-2-3-1001",
            r"D:\$Recycle.Bin\S-1-5-21-1-2-3-1001\$RABC123.docx",
            r"\\?\C:\$Recycle.Bin",
            r"C:\System Volume Information",
            r"C:\System Volume Information\tracking.log",
            r"C:\Recovery\WindowsRE",
            r"C:\pagefile.sys",
            r"C:\hiberfil.sys",
            r"C:\Windows",
            r"C:\windows\system32\drivers",
            r"C:\Windows\WinSxS",
            r"C:\Program Files",
            r"C:\Users",
            "C:/$Recycle.Bin/S-1-5-21-1-2-3-1001",
        ] {
            assert!(is_protected(Path::new(path)), "{path}");
        }
    }

    #[test]
    fn ordinary_items_and_contents_of_system_folders_are_not_protected() {
        for path in [
            r"C:\Users\Jean",
            r"C:\Users\Jean\Documents\rapport.docx",
            r"C:\Program Files\Ancien logiciel",
            r"C:\ProgramData\Cache",
            r"D:\Windows\Temp",
            r"D:\Windows\Temp\setup.log",
            r"C:\Windows.old",
            r"C:\Données\$Recycle.Bin",
            r"C:\Données\pagefile.sys",
            r"C:\",
            "/home/jean/$Recycle.Bin",
            "/mnt/c/Windows",
        ] {
            assert!(!is_protected(Path::new(path)), "{path}");
        }
    }

    #[test]
    fn the_whole_system_root_is_protected() {
        let windows = Path::new(r"C:\Windows");
        for path in [
            r"C:\Windows\assembly",
            r"C:\Windows\Microsoft.NET\assembly\GAC_MSIL\System.dll",
            r"C:\Windows\Installer\1a2b3c.msi",
            r"C:\Windows\SystemApps",
            r"C:\WINDOWS\explorer.exe",
            r"C:\Windows\Temp\setup.log",
            r"\\?\C:\Windows\Fonts",
            "c:/windows/inf",
        ] {
            assert!(protected_in(Path::new(path), windows), "{path}");
        }
        for path in [
            r"C:\Windows.old\Windows\assembly",
            r"C:\WindowsApps",
            r"D:\Windows\assembly",
            r"D:\Windows\Temp\setup.log",
        ] {
            assert!(!protected_in(Path::new(path), windows), "{path}");
        }
        // Système installé ailleurs : c'est ce dossier-là qui est protégé en entier ;
        // un autre dossier Windows garde seulement System32, SysWOW64, WinSxS, servicing.
        let elsewhere = Path::new(r"D:\WINNT");
        assert!(protected_in(Path::new(r"D:\WINNT\assembly"), elsewhere));
        assert!(protected_in(Path::new(r"C:\Windows\System32"), elsewhere));
        assert!(!protected_in(Path::new(r"C:\Windows\assembly"), elsewhere));
    }

    #[test]
    fn administrative_shares_are_recognized_without_a_drive_letter() {
        let windows = Path::new(r"C:\Windows");
        for path in [
            r"\\localhost\C$\Windows\System32",
            r"\\localhost\c$\Windows\assembly",
            r"\\127.0.0.1\ADMIN$",
            r"\\127.0.0.1\ADMIN$\assembly\x.dll",
            r"\\?\UNC\localhost\C$\Windows\Installer",
            r"\\?\UNC\127.0.0.1\admin$\Temp",
            r"\\SERVEUR\D$\$Recycle.Bin\S-1-5-21-1-2-3-1001",
            r"\\localhost\C$\pagefile.sys",
            "//localhost/C$/Windows/SysWOW64",
        ] {
            assert!(protected_in(Path::new(path), windows), "{path}");
        }
        for path in [
            r"\\localhost\C$\Users\Jean\rapport.docx",
            r"\\localhost\C$",
            r"\\serveur\partage\Windows\System32",
            r"\\?\UNC\serveur\docs\$Recycle.Bin",
            r"\\localhost\C$\Program Files\Ancien logiciel",
        ] {
            assert!(!protected_in(Path::new(path), windows), "{path}");
        }
    }

    /// Partage administratif d'une autre lettre que celle du système de ce poste : le
    /// serveur peut avoir son système sur D:, son dossier Windows est protégé en entier, et
    /// ses dossiers de programmes donnent l'avertissement.
    #[test]
    fn administrative_shares_of_any_letter_protect_windows_and_warn_for_programs() {
        let windows = Path::new(r"C:\Windows");
        for path in [
            r"\\serveur\D$\Windows",
            r"\\serveur\D$\Windows\Installer\1a2b3c.msi",
            r"\\?\UNC\serveur\e$\WINDOWS\assembly\x.dll",
            r"\\serveur\D$\Windows\Temp\setup.log",
        ] {
            assert!(protected_in(Path::new(path), windows), "{path}");
        }
        for path in [
            r"\\serveur\D$\Program Files\Ancien logiciel\app.exe",
            r"\\?\UNC\serveur\E$\ProgramData\Éditeur\cache.bin",
            r"\\serveur\D$\Program Files (x86)\Outil",
        ] {
            assert!(!protected_in(Path::new(path), windows), "{path}");
            assert!(in_program_folder(Path::new(path)), "{path}");
        }
        assert!(protected_in(
            Path::new(r"\\serveur\D$\Program Files"),
            windows
        ));
        assert!(!in_program_folder(Path::new(
            r"\\serveur\ADMIN$\Program Files\x"
        )));
        for path in [
            r"\\serveur\D$\Données\Windows\Installer\x.msi",
            r"\\serveur\D$\Windows.old\Users\x.txt",
            r"\\serveur\partage\Windows\Installer\x.msi",
        ] {
            assert!(!protected_in(Path::new(path), windows), "{path}");
        }
        // Un autre dossier Windows sur un lecteur local garde la liste (ancienne
        // installation, disque d'un autre poste branché ici).
        assert!(!protected_in(
            Path::new(r"D:\Windows\Installer\x.msi"),
            windows
        ));
        assert!(protected_in(Path::new(r"D:\Windows\System32"), windows));
    }

    #[test]
    fn program_folders_contents_come_with_a_warning() {
        let windows = Path::new(r"C:\Windows");
        for folder in ["Program Files", "Program Files (x86)", "ProgramData"] {
            let top = format!(r"C:\{folder}");
            assert!(protected_in(Path::new(&top), windows), "{top}");
            assert!(!in_program_folder(Path::new(&top)), "{top}");
            for inside in [
                format!(r"C:\{folder}\Ancien logiciel"),
                format!(r"D:\{folder}\Ancien logiciel\app.exe"),
                format!(r"\\?\C:\{}\Ancien logiciel\app.exe", folder.to_uppercase()),
                format!(r"\\localhost\C$\{folder}\Ancien logiciel\app.exe"),
            ] {
                assert!(!protected_in(Path::new(&inside), windows), "{inside}");
                assert!(in_program_folder(Path::new(&inside)), "{inside}");
            }
        }
        for path in [
            r"C:\Users\Jean\Program Files\app.exe",
            r"C:\Windows\Program Files\app.exe",
            r"C:\Programmes\app.exe",
            r"\\serveur\partage\Program Files\app.exe",
            r"\\localhost\ADMIN$\Program Files\app.exe",
            "/home/jean/Program Files/app.exe",
        ] {
            assert!(!in_program_folder(Path::new(path)), "{path}");
        }
    }

    #[test]
    fn the_account_s_own_recycle_bin_is_shown_in_the_recycle_bin_folder() {
        let sid = Some("S-1-5-21-1-2-3-1000");
        for path in [
            r"C:\$Recycle.Bin",
            r"D:\$RECYCLE.BIN",
            r"C:\$Recycle.Bin\S-1-5-21-1-2-3-1000",
            r"C:\$Recycle.Bin\s-1-5-21-1-2-3-1000\$RABC123.docx",
            r"\\?\C:\$Recycle.Bin\S-1-5-21-1-2-3-1000\$RABC123\photo.jpg",
        ] {
            assert!(shown_in_recycle_bin(Path::new(path), sid), "{path}");
        }
        for path in [
            r"C:\$Recycle.Bin\S-1-5-21-1-2-3-1001",
            r"C:\$Recycle.Bin\S-1-5-21-1-2-3-1001\$RABC123.docx",
            r"C:\System Volume Information",
            r"C:\Données\$Recycle.Bin",
            r"C:\",
            "/home/jean/$Recycle.Bin",
        ] {
            assert!(!shown_in_recycle_bin(Path::new(path), sid), "{path}");
        }
        assert!(shown_in_recycle_bin(Path::new(r"C:\$Recycle.Bin"), None));
        assert!(!shown_in_recycle_bin(
            Path::new(r"C:\$Recycle.Bin\S-1-5-21-1-2-3-1000"),
            None
        ));
    }

    #[test]
    fn same_name_of_the_other_kind_or_ordinary_items_are_not_explained() {
        assert_eq!(explain(OsStr::new("pagefile.sys"), true), None);
        assert_eq!(explain(OsStr::new("Windows.old"), false), None);
        assert_eq!(explain(OsStr::new("Documents"), true), None);
        assert_eq!(explain(OsStr::new("photo.jpg"), false), None);
    }
}
