//! Fichiers et dossiers système de Windows qui intriguent les clients : ce que c'est, et
//! ce qu'on peut en faire sans risque.

use std::ffi::OsStr;

use crate::text;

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
    fn same_name_of_the_other_kind_or_ordinary_items_are_not_explained() {
        assert_eq!(explain(OsStr::new("pagefile.sys"), true), None);
        assert_eq!(explain(OsStr::new("Windows.old"), false), None);
        assert_eq!(explain(OsStr::new("Documents"), true), None);
        assert_eq!(explain(OsStr::new("photo.jpg"), false), None);
    }
}
