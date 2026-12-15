//! Fichiers et dossiers système de Windows qui intriguent les clients : ce que c'est, et
//! ce qu'on peut en faire sans risque.

use std::ffi::OsStr;
use std::path::Path;

use crate::cleanup::root_parts;
use crate::text;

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
const PROTECTED_ITEMS: [&str; 12] = [
    "Windows",
    "Program Files",
    "Program Files (x86)",
    "ProgramData",
    "Users",
    "Documents and Settings",
    "pagefile.sys",
    "hiberfil.sys",
    "swapfile.sys",
    "bootmgr",
    "BOOTNXT",
    "DumpStack.log.tmp",
];

/// Dossiers de `Windows` qu'on ne met pas à la corbeille, ni eux ni leur contenu.
const PROTECTED_WINDOWS_TREES: [&str; 4] = ["System32", "SysWOW64", "WinSxS", "servicing"];

/// Élément système de Windows qu'on ne peut pas mettre à la corbeille (la corbeille et ce
/// qu'elle contient, les dossiers et fichiers du système), reconnu à son chemin depuis
/// la lettre de lecteur, sans tenir compte de la casse. Faux hors d'un lecteur Windows.
pub fn is_protected(path: &Path) -> bool {
    let parts = root_parts(path);
    let [drive, top, rest @ ..] = parts.as_slice() else {
        return false;
    };
    if drive.len() != 2 || !drive.ends_with(':') {
        return false;
    }
    let named = |list: &[&str], name: &str| list.iter().any(|n| n.eq_ignore_ascii_case(name));
    named(&PROTECTED_TREES, top)
        || (rest.is_empty() && named(&PROTECTED_ITEMS, top))
        || (top.eq_ignore_ascii_case("Windows")
            && rest
                .first()
                .is_some_and(|name| named(&PROTECTED_WINDOWS_TREES, name)))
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
            r"C:\Windows\Temp",
            r"C:\Windows\Temp\setup.log",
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
    fn same_name_of_the_other_kind_or_ordinary_items_are_not_explained() {
        assert_eq!(explain(OsStr::new("pagefile.sys"), true), None);
        assert_eq!(explain(OsStr::new("Windows.old"), false), None);
        assert_eq!(explain(OsStr::new("Documents"), true), None);
        assert_eq!(explain(OsStr::new("photo.jpg"), false), None);
    }
}
