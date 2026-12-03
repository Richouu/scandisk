//! Actions sur le système : afficher un élément dans le gestionnaire de fichiers et
//! l'envoyer à la corbeille (jamais de suppression définitive).

use std::io;
use std::path::Path;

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

/// Envoie un fichier ou un dossier à la corbeille du système.
pub fn trash(path: &Path) -> Result<(), String> {
    trash::delete(path).map_err(|e| e.to_string())
}

#[cfg(all(test, not(windows)))]
mod tests {
    use super::file_uri;
    use std::path::Path;

    #[test]
    fn uri_encoding() {
        assert_eq!(
            file_uri(Path::new("/home/a b/é'x.txt")),
            "file:///home/a%20b/%C3%A9%27x.txt"
        );
    }
}
