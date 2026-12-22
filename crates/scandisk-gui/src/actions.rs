//! Actions sur le système : afficher un élément dans le gestionnaire de fichiers et
//! l'envoyer à la corbeille (jamais de suppression définitive).

use std::io;
use std::path::{Path, PathBuf};

use scandisk_core::platform::FileId;
pub use scandisk_core::platform::TrashError;
use scandisk_core::{
    CancelToken, NodeFlags, NodeId, Progress, ScanOptions, Tree, platform, scan, text,
};

/// Ouvre le gestionnaire de fichiers sur l'élément, sélectionné si possible.
///
/// - Windows : `explorer.exe /select,"chemin"` ; la corbeille du lecteur et celle du compte,
///   que l'Explorateur cache, ouvrent sa Corbeille (`shell:RecycleBinFolder`).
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

/// Ouvre une page dans le navigateur, avec les droits de la session et non ceux, plus élevés, de
/// ScanDisk. Rend la réussite ; à appeler hors du thread de l'interface.
pub fn open_page(url: &str) -> bool {
    platform::open_page_without_elevation(url).unwrap_or_else(|| opener::open(url).is_ok())
}

/// Programme de Windows, par son chemin complet.
fn windows_command(name: &str) -> io::Result<std::process::Command> {
    platform::windows_program(name)
        .map(std::process::Command::new)
        .ok_or_else(|| io::ErrorKind::NotFound.into())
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
    let Ok(mut command) = windows_command("cleanmgr.exe") else {
        return;
    };
    if let Some(letter) = drive {
        command.arg("/d").arg(letter.to_string());
    }
    let _ = command.spawn();
}

/// Ouvre « Désinstaller ou modifier un programme » du Panneau de configuration.
pub fn open_uninstall() {
    let _ = windows_command("control.exe").and_then(|mut c| c.arg("appwiz.cpl").spawn());
}

/// Ouvre Paramètres › Applications, sinon le Panneau de configuration.
pub fn open_apps_settings() {
    std::thread::spawn(|| {
        if opener::open("ms-settings:appsfeatures").is_err() {
            open_uninstall();
        }
    });
}

/// Ouvre la Protection du système de Windows (points de restauration).
pub fn open_system_protection() {
    let _ = windows_command("SystemPropertiesProtection.exe").and_then(|mut c| c.spawn());
}

#[cfg(windows)]
fn reveal_selected(path: &Path) -> io::Result<()> {
    use std::os::windows::process::CommandExt;
    if scandisk_core::system_items::shown_in_recycle_bin(
        path,
        platform::current_user_sid().as_deref(),
    ) {
        windows_command("explorer.exe")?
            .arg("shell:RecycleBinFolder")
            .spawn()?;
        return Ok(());
    }
    let mut arg = std::ffi::OsString::from("/select,\"");
    arg.push(path.as_os_str());
    arg.push("\"");
    // explorer.exe renvoie souvent un code non nul même en cas de succès : on ne
    // vérifie que le lancement.
    windows_command("explorer.exe")?.raw_arg(arg).spawn()?;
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

/// Élément à mettre à la corbeille, vérifié sur le disque : son chemin et son identité
/// (lien non suivi) au moment de la vérification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrashTarget {
    pub path: PathBuf,
    pub id: FileId,
}

/// Élément à mettre à la corbeille, revérifié sur le disque. La corbeille du système
/// résout le chemin : la racine doit donc être le même dossier qu'à l'analyse (même
/// identité, lien résolu), aucun dossier entre la racine et l'élément ne doit être un
/// lien ou une jonction (suivi pendant l'analyse, ou devenu lien depuis), et l'élément
/// doit avoir le type, la taille et la date de l'analyse. Sinon, la raison du refus.
pub fn trash_target(tree: &Tree, id: NodeId) -> Result<TrashTarget, &'static str> {
    if id == NodeId::ROOT || tree.under_link(id) {
        return Err(text::GUI_TRASH_UNDER_LINK.get());
    }
    let root = tree.root_path();
    let root_now = std::fs::metadata(root)
        .ok()
        .and_then(|meta| platform::dir_id(root, &meta));
    if tree.root_id().is_none() || root_now != tree.root_id() {
        return Err(text::GUI_TRASH_CHANGED.get());
    }
    let real_now = std::fs::canonicalize(root).ok();
    if tree.root_real().is_none() || real_now.as_deref() != tree.root_real() {
        return Err(text::GUI_TRASH_CHANGED.get());
    }
    let path = tree.path(id);
    let relative = path
        .strip_prefix(tree.root_path())
        .map_err(|_| text::GUI_TRASH_CHANGED.get())?;
    let mut dir = tree.root_path().to_path_buf();
    let mut parents: Vec<_> = relative.components().collect();
    parents.pop();
    for component in parents {
        dir.push(component);
        let real_dir = std::fs::symlink_metadata(&dir)
            .is_ok_and(|meta| meta.is_dir() && !meta.file_type().is_symlink());
        if !real_dir {
            return Err(text::GUI_TRASH_CHANGED.get());
        }
    }
    let node = tree.get(id);
    let meta = std::fs::symlink_metadata(&path).map_err(|_| text::GUI_TRASH_CHANGED.get())?;
    let link = node.flags.contains(NodeFlags::LINK);
    let file = !link && !node.is_dir();
    let unchanged = meta.file_type().is_symlink() == link
        && (link || meta.is_dir() == node.is_dir())
        && (!file || meta.len() == node.logical)
        && (!file
            || node
                .modified_secs()
                .is_none_or(|secs| platform::modified_secs(&meta) == Some(secs)));
    if !unchanged {
        return Err(text::GUI_TRASH_CHANGED.get());
    }
    let entry = platform::entry_id(&path).ok_or(text::GUI_TRASH_CHANGED.get())?;
    Ok(TrashTarget { path, id: entry })
}

/// À l'ouverture de la confirmation : la cible est vérifiée comme au clic
/// ([`trash_target`]), et un dossier est de plus réanalysé avec les options de
/// l'analyse : il doit avoir la taille et les nombres de fichiers et de dossiers que
/// l'arbre affiche. Un dossier remplacé depuis l'analyse est ainsi refusé, et il faut
/// relancer l'analyse. Son identité est relevée ensuite, pour le clic.
pub fn open_target(
    tree: &Tree,
    id: NodeId,
    options: &ScanOptions,
) -> Result<TrashTarget, &'static str> {
    let target = trash_target(tree, id)?;
    let node = tree.get(id);
    if node.is_dir() && !node.flags.contains(NodeFlags::LINK) {
        let options = ScanOptions {
            fast_ntfs: false,
            whole: tree.root_real().map(Path::to_path_buf),
            ..options.clone()
        };
        let fresh = scan(
            &target.path,
            &options,
            &CancelToken::default(),
            &Progress::default(),
        )
        .map_err(|_| text::GUI_TRASH_CHANGED.get())?
        .tree;
        let now = fresh.get(NodeId::ROOT);
        // Compté ailleurs : ce qui partirait n'est pas ce qui est affiché.
        let elsewhere = now.flags.contains(NodeFlags::SKIPPED);
        if elsewhere || (now.logical, now.files, now.dirs) != (node.logical, node.files, node.dirs)
        {
            return Err(text::GUI_TRASH_CHANGED.get());
        }
    }
    Ok(target)
}

/// Au clic final : la cible est revérifiée comme à l'ouverture de la confirmation (un
/// dossier est donc réanalysé de nouveau), et doit être le même élément (même chemin,
/// même identité) que celui vérifié alors.
pub fn confirm_target(
    tree: &Tree,
    id: NodeId,
    seen: &TrashTarget,
    options: &ScanOptions,
) -> Result<TrashTarget, &'static str> {
    let now = open_target(tree, id, options)?;
    if now == *seen {
        Ok(now)
    } else {
        Err(text::GUI_TRASH_CHANGED.get())
    }
}

/// Envoie à la corbeille du système l'élément vérifié, sans jamais le supprimer
/// définitivement : sous Windows, une suppression que le système ferait hors de la
/// corbeille (partage, clé, corbeille désactivée ou trop petite) est arrêtée avant ; sous
/// Linux, seule une corbeille du même système de fichiers est utilisée, par renommage.
/// L'identité de l'élément est relue juste avant l'opération.
pub fn trash(target: &TrashTarget) -> Result<(), TrashError> {
    #[cfg(windows)]
    {
        platform::recycle_only(&target.path, target.id)
    }
    #[cfg(not(windows))]
    {
        platform::trash_same_volume(&target.path, target.id)
    }
}

/// Supprime définitivement un fichier, un lien ou un dossier et tout son contenu, après la
/// confirmation explicite, s'il est toujours l'élément vérifié (identité relue juste
/// avant). Un lien ou une jonction est retiré sans toucher à sa cible.
pub fn delete_permanently(target: &TrashTarget) -> Result<(), TrashError> {
    let path = target.path.as_path();
    if platform::entry_id(path) != Some(target.id) {
        return Err(TrashError::Changed);
    }
    let removed = match std::fs::symlink_metadata(path).map(|m| m.file_type()) {
        Ok(kind) if kind.is_symlink() => {
            std::fs::remove_file(path).or_else(|_| std::fs::remove_dir(path))
        }
        Ok(kind) if kind.is_dir() => std::fs::remove_dir_all(path),
        Ok(_) => std::fs::remove_file(path),
        Err(error) => Err(error),
    };
    removed.map_err(|error: io::Error| TrashError::Failed(error.to_string()))
}

#[cfg(all(test, not(windows)))]
mod tests {
    use super::{confirm_target, file_uri, open_target, trash_target};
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
            trash_target(&tree, f).map(|t| t.path),
            Ok(base.join("analyse/dossier/f.txt"))
        );
        assert_eq!(
            trash_target(&tree, NodeId::ROOT),
            Err(text::GUI_TRASH_UNDER_LINK.get())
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
        assert_eq!(trash_target(&tree, f), Err(text::GUI_TRASH_CHANGED.get()));

        fs::write(base.join("analyse/g.txt"), b"abcdef").expect("écriture");
        assert_eq!(trash_target(&tree, g), Err(text::GUI_TRASH_CHANGED.get()));
        fs::remove_file(base.join("analyse/g.txt")).expect("suppression");
        assert_eq!(trash_target(&tree, g), Err(text::GUI_TRASH_CHANGED.get()));
        assert!(base.join("ailleurs/f.txt").exists());
        let _ = fs::remove_dir_all(&base);
    }

    /// Remplace `to` par une copie de `from` : même taille, même date, autre fichier.
    fn same_looking_copy(from: &Path, to: &Path) -> std::io::Result<()> {
        let modified = fs::metadata(from)?.modified()?;
        let staged = to.with_extension("copie");
        fs::copy(from, &staged)?;
        fs::File::options()
            .write(true)
            .open(&staged)?
            .set_modified(modified)?;
        fs::rename(&staged, to)
    }

    /// La racine analysée est un lien, qui pointe ensuite vers un autre dossier ayant un
    /// « photos » de même forme : ni ce dossier ni son fichier ne doivent être visés.
    #[test]
    fn trash_target_checks_the_root_identity() {
        let base = std::env::temp_dir().join(format!("scandisk-racine-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        for side in ["a", "b"] {
            fs::create_dir_all(base.join(side).join("photos")).expect("création");
        }
        fs::write(base.join("a/photos/p.jpg"), b"0123456789").expect("écriture");
        same_looking_copy(&base.join("a/photos/p.jpg"), &base.join("b/photos/p.jpg"))
            .expect("copie");
        std::os::unix::fs::symlink("a", base.join("racine")).expect("lien");
        let tree = scan(
            &base.join("racine"),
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
        let photos = id_of("photos");
        let p = id_of("p.jpg");
        assert!(trash_target(&tree, photos).is_ok());
        assert!(trash_target(&tree, p).is_ok());

        fs::remove_file(base.join("racine")).expect("suppression");
        std::os::unix::fs::symlink("b", base.join("racine")).expect("lien");
        let photos_now = trash_target(&tree, photos);
        let p_now = trash_target(&tree, p);
        let _ = fs::remove_dir_all(&base);
        assert_eq!(photos_now, Err(text::GUI_TRASH_CHANGED.get()));
        assert_eq!(p_now, Err(text::GUI_TRASH_CHANGED.get()));
    }

    /// Avant l'ouverture de la confirmation, le dossier est remplacé par un autre dossier
    /// de même nom : la confirmation est refusée, il faut relancer l'analyse.
    #[test]
    fn a_replaced_folder_is_refused_when_the_confirmation_opens() {
        let base = std::env::temp_dir().join(format!("scandisk-remplace-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(base.join("analyse/photos")).expect("création");
        fs::create_dir_all(base.join("autre")).expect("création");
        fs::write(base.join("analyse/photos/a.jpg"), b"0123456789").expect("écriture");
        fs::write(base.join("analyse/photos/b.jpg"), b"0123456789").expect("écriture");
        fs::write(base.join("autre/c.jpg"), b"012").expect("écriture");
        let options = ScanOptions::default();
        let tree = scan(
            &base.join("analyse"),
            &options,
            &CancelToken::default(),
            &Progress::default(),
        )
        .expect("analyse")
        .tree;
        let photos = tree
            .descendants(NodeId::ROOT)
            .find(|&id| tree.get(id).name() == "photos")
            .expect("nœud");
        assert!(open_target(&tree, photos, &options).is_ok());

        fs::rename(base.join("analyse/photos"), base.join("ancien")).expect("déplacement");
        fs::rename(base.join("autre"), base.join("analyse/photos")).expect("remplacement");
        let opened = open_target(&tree, photos, &options);
        let _ = fs::remove_dir_all(&base);
        assert_eq!(opened, Err(text::GUI_TRASH_CHANGED.get()));
    }

    /// Entre l'ouverture de la confirmation et le clic, un fichier arrive dans le dossier
    /// (même dossier, même identité) : le clic est refusé.
    #[test]
    fn a_folder_changed_before_the_click_is_refused() {
        let base = std::env::temp_dir().join(format!("scandisk-clic-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(base.join("photos")).expect("création");
        fs::write(base.join("photos/a.jpg"), b"0123456789").expect("écriture");
        let options = ScanOptions::default();
        let tree = scan(
            &base,
            &options,
            &CancelToken::default(),
            &Progress::default(),
        )
        .expect("analyse")
        .tree;
        let photos = tree
            .descendants(NodeId::ROOT)
            .find(|&id| tree.get(id).name() == "photos")
            .expect("nœud");
        let seen = open_target(&tree, photos, &options).expect("cible");
        fs::write(base.join("photos/nouveau.jpg"), b"012").expect("écriture");
        let clicked = confirm_target(&tree, photos, &seen, &options);
        let _ = fs::remove_dir_all(&base);
        assert_eq!(clicked, Err(text::GUI_TRASH_CHANGED.get()));
    }

    /// Entre l'ouverture de la confirmation et le clic, le fichier est remplacé par un
    /// autre de même taille et de même date : le clic est refusé.
    #[test]
    fn confirmed_target_is_the_same_file() {
        let base = std::env::temp_dir().join(format!("scandisk-meme-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base).expect("création");
        fs::write(base.join("g.txt"), b"abc").expect("écriture");
        let tree = scan(
            &base,
            &ScanOptions::default(),
            &CancelToken::default(),
            &Progress::default(),
        )
        .expect("analyse")
        .tree;
        let g = tree
            .descendants(NodeId::ROOT)
            .find(|&id| tree.get(id).name() == "g.txt")
            .expect("nœud");
        let seen = trash_target(&tree, g).expect("cible");
        assert_eq!(
            confirm_target(&tree, g, &seen, &ScanOptions::default()).map(|t| t.path),
            Ok(base.join("g.txt"))
        );
        same_looking_copy(&base.join("g.txt"), &base.join("g.txt")).expect("copie");
        let now = confirm_target(&tree, g, &seen, &ScanOptions::default());
        let _ = fs::remove_dir_all(&base);
        assert_eq!(now, Err(text::GUI_TRASH_CHANGED.get()));
    }

    /// Identité relue juste avant l'action : un fichier remplacé après le clic par un autre
    /// de même apparence n'est ni mis à la corbeille ni supprimé.
    #[test]
    fn action_rereads_the_identity_just_before() {
        let base =
            std::env::temp_dir().join(format!("scandisk-juste-avant-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base).expect("création");
        fs::write(base.join("g.txt"), b"abc").expect("écriture");
        let target = super::TrashTarget {
            path: base.join("g.txt"),
            id: scandisk_core::platform::entry_id(&base.join("g.txt")).expect("identité"),
        };
        same_looking_copy(&base.join("g.txt"), &base.join("g.txt")).expect("copie");
        let trashed = super::trash(&target);
        let deleted = super::delete_permanently(&target);
        let kept = fs::read(base.join("g.txt")).ok();
        let _ = fs::remove_dir_all(&base);
        assert_eq!(trashed, Err(super::TrashError::Changed));
        assert_eq!(deleted, Err(super::TrashError::Changed));
        assert_eq!(kept.as_deref(), Some(&b"abc"[..]));
    }

    #[test]
    fn uri_encoding() {
        assert_eq!(
            file_uri(Path::new("/srv/a b/é'x.txt")),
            "file:///srv/a%20b/%C3%A9%27x.txt"
        );
    }
}
