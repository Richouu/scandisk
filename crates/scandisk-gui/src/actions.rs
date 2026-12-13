//! Actions sur le système : afficher un élément dans le gestionnaire de fichiers et
//! l'envoyer à la corbeille (jamais de suppression définitive).

use std::io;
use std::path::{Path, PathBuf};

use scandisk_core::{NodeFlags, NodeId, Tree, platform, text};

/// Ouvre le gestionnaire de fichiers sur l'élément, sélectionné si possible.
///
/// - Windows : `explorer.exe /select,"chemin"`.
/// - Linux : interface D-Bus standard `org.freedesktop.FileManager1.ShowItems`
///   (Dolphin, Nautilus, Nemo…) via `gdbus` ; à défaut, ouverture du dossier parent
///   (ou du dossier lui-même) avec l'application par défaut.
///
/// Lancé dans un thread : l'interface ne se fige jamais en attendant le gestionnaire.
pub fn reveal(path: &Path) {
    let path = path.to_path_buf();
    std::thread::spawn(move || {
        if reveal_selected(&path).is_err() {
            let target = if path.is_dir() {
                path.as_path()
            } else {
                path.parent().unwrap_or(&path)
            };
            let _ = opener::open(target);
        }
    });
}

/// Ouvre un fichier avec l'application par défaut (lecteur PDF, navigateur…), dans un
/// thread pour ne pas figer l'interface.
pub fn open(path: &Path) {
    let path = path.to_path_buf();
    std::thread::spawn(move || {
        let _ = opener::open(&path);
    });
}

/// Ouvre le Nettoyage de disque de Windows sur le lecteur de `root` (`cleanmgr /d C`).
/// Sans objet ailleurs.
pub fn open_disk_cleanup(root: &Path) {
    let drive = root
        .to_string_lossy()
        .trim_start_matches(r"\\?\")
        .chars()
        .next()
        .filter(char::is_ascii_alphabetic);
    let mut command = std::process::Command::new("cleanmgr.exe");
    if let Some(letter) = drive {
        command.arg("/d").arg(letter.to_string());
    }
    let _ = command.spawn();
}

/// Ouvre « Désinstaller ou modifier un programme » du Panneau de configuration.
pub fn open_uninstall() {
    let _ = std::process::Command::new("control.exe")
        .arg("appwiz.cpl")
        .spawn();
}

/// Ouvre la Protection du système de Windows (points de restauration).
pub fn open_system_protection() {
    let _ = std::process::Command::new("SystemPropertiesProtection.exe").spawn();
}

#[cfg(windows)]
fn reveal_selected(path: &Path) -> io::Result<()> {
    use std::os::windows::process::CommandExt;
    let mut arg = std::ffi::OsString::from("/select,\"");
    arg.push(path.as_os_str());
    arg.push("\"");
    // explorer.exe renvoie souvent un code non nul même en cas de succès : on ne
    // vérifie que le lancement.
    std::process::Command::new("explorer.exe")
        .raw_arg(arg)
        .spawn()?;
    Ok(())
}

#[cfg(not(windows))]
fn reveal_selected(path: &Path) -> io::Result<()> {
    let uri = file_uri(path);
    let status = std::process::Command::new("gdbus")
        .args([
            "call",
            "--session",
            "--dest",
            "org.freedesktop.FileManager1",
            "--object-path",
            "/org/freedesktop/FileManager1",
            "--method",
            "org.freedesktop.FileManager1.ShowItems",
        ])
        .arg(format!("['{uri}']"))
        .arg("")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()?;
    if status.success() {
        Ok(())
    } else {
        Err(io::Error::other(status.to_string()))
    }
}

/// URI `file://` d'un chemin absolu, octets hors caractères sûrs encodés en `%XX`
/// (fonctionne aussi pour les noms non UTF-8).
#[cfg(not(windows))]
fn file_uri(path: &Path) -> String {
    use std::os::unix::ffi::OsStrExt;
    let mut uri = String::from("file://");
    for &b in path.as_os_str().as_bytes() {
        if b.is_ascii_alphanumeric() || b"/-_.~".contains(&b) {
            uri.push(char::from(b));
        } else {
            uri.push_str(&format!("%{b:02X}"));
        }
    }
    uri
}

/// Chemin à mettre à la corbeille, revérifié sur le disque juste avant d'agir. La
/// corbeille du système résout les dossiers parents du chemin : aucun dossier entre la
/// racine et l'élément ne doit donc être un lien ou une jonction (suivi pendant l'analyse,
/// ou devenu lien depuis), et l'élément doit avoir le type, la taille et la date de
/// l'analyse. Sinon, la raison du refus.
pub fn trash_target(tree: &Tree, id: NodeId) -> Result<PathBuf, &'static str> {
    if id == NodeId::ROOT || tree.under_link(id) {
        return Err(text::GUI_TRASH_UNDER_LINK);
    }
    let path = tree.path(id);
    let relative = path
        .strip_prefix(tree.root_path())
        .map_err(|_| text::GUI_TRASH_CHANGED)?;
    let mut dir = tree.root_path().to_path_buf();
    let mut parents: Vec<_> = relative.components().collect();
    parents.pop();
    for component in parents {
        dir.push(component);
        let real_dir = std::fs::symlink_metadata(&dir)
            .is_ok_and(|meta| meta.is_dir() && !meta.file_type().is_symlink());
        if !real_dir {
            return Err(text::GUI_TRASH_CHANGED);
        }
    }
    let node = tree.get(id);
    let meta = std::fs::symlink_metadata(&path).map_err(|_| text::GUI_TRASH_CHANGED)?;
    let link = node.flags.contains(NodeFlags::LINK);
    let file = !link && !node.is_dir();
    let unchanged = meta.file_type().is_symlink() == link
        && (link || meta.is_dir() == node.is_dir())
        && (!file || meta.len() == node.logical)
        && (!file
            || node
                .modified_secs()
                .is_none_or(|secs| platform::modified_secs(&meta) == Some(secs)));
    if unchanged {
        Ok(path)
    } else {
        Err(text::GUI_TRASH_CHANGED)
    }
}

/// Envoie un fichier ou un dossier à la corbeille du système.
pub fn trash(path: &Path) -> Result<(), String> {
    trash::delete(path).map_err(|e| e.to_string())
}

#[cfg(all(test, not(windows)))]
mod tests {
    use super::{file_uri, trash_target};
    use scandisk_core::{CancelToken, NodeId, Progress, ScanOptions, scan, text};
    use std::fs;
    use std::path::Path;

    /// La cible est revérifiée au moment d'agir : un dossier parent devenu lien (la
    /// corbeille le résoudrait et viserait un autre fichier), un fichier modifié ou
    /// disparu depuis l'analyse sont refusés. Aucun fichier n'est mis à la corbeille.
    #[test]
    fn trash_target_is_checked_against_the_scan() {
        let base = std::env::temp_dir().join(format!("scandisk-cible-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(base.join("analyse/dossier")).expect("création");
        fs::create_dir_all(base.join("ailleurs")).expect("création");
        fs::write(base.join("analyse/dossier/f.txt"), b"0123456789").expect("écriture");
        fs::write(base.join("analyse/g.txt"), b"abc").expect("écriture");
        let tree = scan(
            &base.join("analyse"),
            &ScanOptions::default(),
            &CancelToken::default(),
            &Progress::default(),
        )
        .expect("analyse")
        .tree;
        let id_of = |name: &str| {
            tree.descendants(NodeId::ROOT)
                .find(|&id| tree.get(id).name() == name)
                .expect("nœud")
        };
        let f = id_of("f.txt");
        let g = id_of("g.txt");
        assert_eq!(
            trash_target(&tree, f),
            Ok(base.join("analyse/dossier/f.txt"))
        );
        assert_eq!(
            trash_target(&tree, NodeId::ROOT),
            Err(text::GUI_TRASH_UNDER_LINK)
        );

        // Le dossier est remplacé par un lien vers un autre dossier, avec un fichier de
        // même nom et de même taille.
        fs::rename(
            base.join("analyse/dossier/f.txt"),
            base.join("ailleurs/f.txt"),
        )
        .expect("déplacement");
        fs::remove_dir(base.join("analyse/dossier")).expect("suppression");
        std::os::unix::fs::symlink("../ailleurs", base.join("analyse/dossier")).expect("lien");
        assert_eq!(trash_target(&tree, f), Err(text::GUI_TRASH_CHANGED));

        fs::write(base.join("analyse/g.txt"), b"abcdef").expect("écriture");
        assert_eq!(trash_target(&tree, g), Err(text::GUI_TRASH_CHANGED));
        fs::remove_file(base.join("analyse/g.txt")).expect("suppression");
        assert_eq!(trash_target(&tree, g), Err(text::GUI_TRASH_CHANGED));
        assert!(base.join("ailleurs/f.txt").exists());
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn uri_encoding() {
        assert_eq!(
            file_uri(Path::new("/home/a b/é'x.txt")),
            "file:///home/a%20b/%C3%A9%27x.txt"
        );
    }
}
