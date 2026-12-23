//! Actions sur le système : afficher un élément dans le gestionnaire de fichiers et
//! l'envoyer à la corbeille (jamais de suppression définitive).

use std::hash::{DefaultHasher, Hash, Hasher};
use std::io;
use std::path::{Path, PathBuf};

pub use scandisk_core::platform::TrashError;
use scandisk_core::platform::{FileId, MountPlace};
use scandisk_core::{
    CancelToken, Node, NodeFlags, NodeId, Progress, ScanOptions, ScanOutcome, Tree, platform, scan,
    text,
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
    /// Contenu réel du dossier, lu à part, quand tout ou partie est visible par un autre chemin et
    /// compté là-bas.
    pub shared: Option<Content>,
    /// Points de montage dans le dossier : ils partiraient avec lui.
    pub mounts: Vec<MountPlace>,
}

/// Contenu d'un dossier lu à part.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Content {
    pub logical: u64,
    pub files: u32,
    pub dirs: u32,
    /// Éléments qui n'ont pas pu être lus : ils partiraient aussi, sans être comptés.
    pub unread: u64,
    /// Empreinte des noms, tailles, dates et types : un élément remplacé par un autre se voit.
    pub entries: u64,
}

impl Content {
    fn of(out: &ScanOutcome) -> Content {
        let tree = &out.tree;
        let mut entries: Vec<_> = tree
            .iter()
            .map(|(id, n)| (tree.path(id), n.logical, n.modified, n.is_dir()))
            .collect();
        entries.sort_unstable();
        let mut hasher = DefaultHasher::new();
        entries.hash(&mut hasher);
        let (logical, files, dirs) = totals(tree.root());
        Content {
            logical,
            files,
            dirs,
            unread: out.errors,
            entries: hasher.finish(),
        }
    }
}

/// Taille et nombres de fichiers et de dossiers.
fn totals(node: &Node) -> (u64, u32, u32) {
    (node.logical, node.files, node.dirs)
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
    Ok(TrashTarget {
        path,
        id: entry,
        shared: None,
        mounts: Vec::new(),
    })
}

/// À l'ouverture de la confirmation : la cible est vérifiée comme au clic
/// ([`trash_target`]), et un dossier est de plus réanalysé avec les options de
/// l'analyse : il doit avoir la taille et les nombres de fichiers et de dossiers que
/// l'arbre affiche. Un dossier remplacé depuis l'analyse est ainsi refusé, et il faut
/// relancer l'analyse. Son identité est relevée ensuite, pour le clic. Si une partie du dossier
/// est comptée à un autre endroit, il est aussi lu à part, sans suivre les liens (leur cible ne
/// part pas avec eux) : la confirmation montre alors ce qui partirait, et dit si une partie n'a pas
/// pu être lue. Un point de montage n'est pas un dossier à déplacer ; ceux que contient le dossier
/// sont relevés en dernier, même apparus depuis l'analyse, pour que la confirmation prévienne.
pub fn open_target(
    tree: &Tree,
    id: NodeId,
    options: &ScanOptions,
) -> Result<TrashTarget, &'static str> {
    let mut target = trash_target(tree, id)?;
    let node = tree.get(id);
    if node.flags.contains(NodeFlags::MOUNT_POINT) {
        return Err(text::GUI_TRASH_MOUNT.get());
    }
    if node.is_dir() && !node.flags.contains(NodeFlags::LINK) {
        let read = |options: ScanOptions| {
            let (cancel, progress) = (CancelToken::default(), Progress::default());
            scan(&target.path, &options, &cancel, &progress)
                .map_err(|_| text::GUI_TRASH_CHANGED.get())
        };
        let as_shown = ScanOptions {
            fast_ntfs: false,
            whole: tree.root_real().map(Path::to_path_buf),
            ..options.clone()
        };
        let fresh = read(as_shown.clone())?;
        if totals(fresh.tree.root()) != totals(node) {
            return Err(text::GUI_TRASH_CHANGED.get());
        }
        if fresh.elsewhere {
            target.shared = Some(Content::of(&read(ScanOptions {
                whole: None,
                follow_links: false,
                ..as_shown
            })?));
        }
    }
    if !node.flags.contains(NodeFlags::LINK) {
        if platform::is_mounted(&target.path) {
            return Err(text::GUI_TRASH_MOUNT.get());
        }
        // Table illisible : la mise à la corbeille, qui la relit, s'arrêtera d'elle-même.
        target.mounts = platform::mounts_inside(&target.path).unwrap_or_default();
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
        platform::trash_same_volume(&target.path, target.id, &target.mounts)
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
    use scandisk_core::{CancelToken, NodeId, Progress, ScanOptions, Tree, scan, text};
    use std::fs;
    #[cfg(target_os = "linux")]
    use std::os::unix::fs::PermissionsExt;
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

    /// Un dossier compté à un autre endroit se met encore à la corbeille : la confirmation reçoit
    /// son contenu réel, un changement avant le clic est refusé, et un point de montage aussi.
    /// Dans un espace de noms de montage isolé ; sauté sans btrfs ou sans `unshare`.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_folder_counted_elsewhere_shows_its_real_content() {
        use std::process::Command;
        const INSIDE: &str = "SCANDISK_TEST_SHARED";
        const NAME: &str = "actions::tests::a_folder_counted_elsewhere_shows_its_real_content";
        const MOUNTS: &str = r#"
set -e
for place in b1 b2; do mount --bind "$1/source" "$1/racine/$place"; done
mount -t tmpfs none "$1/racine/b1/disque"
mount --bind "$1/source/ferme" "$1/racine/parent/alias"
no=-dac_override,-dac_read_search
SCANDISK_TEST_SHARED="$1/racine" exec setpriv --inh-caps=$no --bounding-set=$no \
    "$2" --exact "$3" --nocapture
"#;
        if let Some(root) = std::env::var_os(INSIDE) {
            return shared_folder(Path::new(&root));
        }
        let runs = |command: &mut Command| command.output().is_ok_and(|out| out.status.success());
        let exe = std::env::current_exe().expect("exécutable");
        let base = exe.with_file_name(format!("partage-{}", std::process::id()));
        let source = base.join("source");
        fs::create_dir_all(base.join("racine/b1")).expect("création");
        fs::create_dir_all(base.join("racine/b2")).expect("création");
        fs::create_dir_all(base.join("racine/parent/alias")).expect("création");
        let mut create = Command::new("btrfs");
        create.args(["subvolume", "create"]).arg(&source);
        if !runs(&mut create) || !runs(Command::new("unshare").args(["-rm", "true"])) {
            eprintln!("sauté : ni btrfs ni unshare ici");
            fs::remove_dir_all(&base).expect("nettoyage");
            return;
        }
        fs::create_dir_all(source.join("commun/sous")).expect("création");
        fs::create_dir_all(source.join("disque")).expect("création");
        fs::create_dir_all(source.join("ferme")).expect("création");
        fs::write(source.join("commun/sous/a.bin"), [1u8; 3000]).expect("écriture");
        fs::write(source.join("disque/b.bin"), [1u8; 4000]).expect("écriture");
        let mut inside = Command::new("unshare");
        inside.args(["-rm", "sh", "-c", MOUNTS, "sh"]);
        let output = inside
            .arg(&base)
            .arg(exe)
            .arg(NAME)
            .output()
            .expect("unshare");
        fs::remove_dir_all(&base).expect("nettoyage");
        let text = String::from_utf8_lossy(&output.stdout);
        let errors = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{text}\n{errors}");
        assert!(text.contains("1 passed"), "{text}\n{errors}");
    }

    #[cfg(target_os = "linux")]
    #[allow(clippy::expect_used)]
    fn shared_folder(root: &Path) {
        let options = ScanOptions::default();
        let tree = scanned(root, &options);
        let find = |path: &str| find_in(&tree, &root.join(path));
        // Compté en b1 : rien de caché.
        let counted = open_target(&tree, find("b1/commun"), &options).expect("cible");
        assert_eq!(counted.shared, None);
        // En b2, l'arbre montre 0 octet : la confirmation montre ce qui partirait.
        let other = find("b2/commun");
        assert_eq!(tree.get(other).logical, 0);
        let seen = open_target(&tree, other, &options).expect("cible");
        let content = |options: &ScanOptions| {
            let tree = scanned(root, options);
            let id = find_in(&tree, &root.join("b2/commun"));
            let target = open_target(&tree, id, options);
            let real = target.expect("cible").shared.expect("contenu");
            (real.logical, real.files, real.dirs, real.unread)
        };
        assert_eq!(content(&options), (3000, 1, 1, 0));
        assert_eq!(
            confirm_target(&tree, other, &seen, &options).as_ref(),
            Ok(&seen)
        );
        fs::write(root.join("b2/commun/nouveau.bin"), [1u8; 50]).expect("écriture");
        assert_eq!(
            confirm_target(&tree, other, &seen, &options),
            Err(text::GUI_TRASH_CHANGED.get())
        );
        assert_eq!(content(&options), (3050, 2, 1, 0));

        // Un fichier remplacé par un autre, de même taille, avant le clic.
        let seen = open_target(&tree, other, &options).expect("cible");
        let new = root.join("b2/commun/nouveau.bin");
        fs::rename(&new, root.join("b2/commun/autre.bin")).expect("remplacement");
        assert_eq!(
            confirm_target(&tree, other, &seen, &options),
            Err(text::GUI_TRASH_CHANGED.get())
        );

        // La cible d'un lien suivi ne part pas avec lui.
        let outside = root.with_file_name("dehors");
        fs::create_dir(&outside).expect("création");
        fs::write(outside.join("reste.bin"), [1u8; 7000]).expect("écriture");
        let link = root.join("b2/commun/lien");
        std::os::unix::fs::symlink(&outside, &link).expect("lien");
        let link = fs::symlink_metadata(&link).expect("lien").len();
        let follow = ScanOptions {
            follow_links: true,
            ..options.clone()
        };
        assert_eq!(content(&follow), (3050 + link, 3, 1, 0));

        // Un sous-dossier illisible est dit.
        let closed = root.join("b2/commun/ferme");
        fs::create_dir(&closed).expect("création");
        let mode = |mode| fs::Permissions::from_mode(mode);
        fs::set_permissions(&closed, mode(0o000)).expect("droits");
        let read = content(&options);
        fs::set_permissions(&closed, mode(0o700)).expect("droits");
        assert_eq!(read, (3050 + link, 3, 2, 1));

        // Seul un enfant compté ailleurs est illisible : les totaux ne changent pas, mais c'est
        // dit, et un fichier remplacé avant le clic se voit.
        let parent = root.join("parent");
        fs::write(parent.join("p.bin"), [1u8; 20]).expect("écriture");
        let alias = parent.join("alias");
        fs::set_permissions(&alias, mode(0o000)).expect("droits");
        let tree = scanned(root, &options);
        let id = find_in(&tree, &parent);
        assert!(!tree.get(id).flags.contains(super::NodeFlags::SKIPPED));
        let seen = open_target(&tree, id, &options).expect("cible");
        fs::rename(parent.join("p.bin"), parent.join("q.bin")).expect("remplacement");
        let clicked = confirm_target(&tree, id, &seen, &options);
        fs::set_permissions(&alias, mode(0o700)).expect("droits");
        let real = seen.shared.expect("contenu");
        let read = (real.logical, real.files, real.dirs, real.unread);
        assert_eq!(read, (20, 1, 1, 1));
        assert_eq!(clicked, Err(text::GUI_TRASH_CHANGED.get()));

        // Un point de montage est refusé, que l'analyse le traverse ou non.
        for cross_mounts in [false, true] {
            let options = ScanOptions {
                cross_mounts,
                ..options.clone()
            };
            let tree = scanned(root, &options);
            for mount in ["b1", "b2", "b1/disque"] {
                let id = find_in(&tree, &root.join(mount));
                assert_eq!(
                    open_target(&tree, id, &options),
                    Err(text::GUI_TRASH_MOUNT.get()),
                    "{mount}"
                );
            }
        }
    }

    /// Un point de montage part avec le dossier qui le contient, et vider la corbeille efface ce
    /// qu'il montre : la confirmation le sait, même s'il est apparu après l'analyse ou après
    /// l'ouverture. Dans un espace de noms de montage isolé ; sauté sans `unshare`.
    #[cfg(target_os = "linux")]
    #[test]
    fn mounts_inside_a_folder_are_known_before_the_trash() {
        use std::process::Command;
        const INSIDE: &str = "SCANDISK_TEST_MOUNTS";
        const NAME: &str = "actions::tests::mounts_inside_a_folder_are_known_before_the_trash";
        if let Some(root) = std::env::var_os(INSIDE) {
            return folder_with_mounts(Path::new(&root));
        }
        if !Command::new("unshare")
            .args(["-rm", "true"])
            .output()
            .is_ok_and(|out| out.status.success())
        {
            eprintln!("sauté : pas d'unshare ici");
            return;
        }
        let base = std::env::temp_dir().join(format!("scandisk-montages-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        for dir in ["partage", "parent/alias", "parent/disque", "seul/vide"] {
            fs::create_dir_all(base.join(dir)).expect("création");
        }
        fs::create_dir_all(base.join("donnees/Trash/files/ancien/alias")).expect("création");
        fs::write(base.join("partage/grand.bin"), [1u8; 3000]).expect("écriture");
        fs::write(base.join("parent/autre.bin"), [1u8; 500]).expect("écriture");
        fs::write(base.join("seul/a.bin"), [1u8; 100]).expect("écriture");
        let output = Command::new("unshare")
            .args(["-rm", "--"])
            .arg(std::env::current_exe().expect("exécutable"))
            .args(["--exact", NAME, "--nocapture"])
            .env(INSIDE, &base)
            .env("XDG_DATA_HOME", base.join("donnees"))
            .output()
            .expect("unshare");
        fs::remove_dir_all(&base).expect("nettoyage");
        let text = String::from_utf8_lossy(&output.stdout);
        let errors = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{text}\n{errors}");
        assert!(text.contains("1 passed"), "{text}\n{errors}");
    }

    #[cfg(target_os = "linux")]
    #[allow(clippy::expect_used)]
    fn folder_with_mounts(root: &Path) {
        use scandisk_core::platform;
        let mount = |args: &[&str], place: &str| {
            let mut mount = std::process::Command::new("mount");
            let status = mount.args(args).arg(root.join(place)).status();
            assert!(status.expect("mount").success(), "{place}");
        };
        let shared = root.join("partage");
        let bind = ["--bind", shared.to_str().expect("chemin")];
        let disk = ["-t", "tmpfs", "none"];
        mount(&bind, "parent/alias");
        mount(&disk, "parent/disque");
        let options = ScanOptions::default();
        let tree = scanned(root, &options);
        let find = |path: &str| find_in(&tree, &root.join(path));

        // Second chemin et autre disque.
        let seen = open_target(&tree, find("parent"), &options).expect("cible");
        let places = ["parent/alias", "parent/disque"].map(|place| root.join(place));
        let shown = |target: &super::TrashTarget| -> Vec<_> {
            target
                .mounts
                .iter()
                .map(|(place, _)| place.clone())
                .collect()
        };
        assert_eq!(shown(&seen), places);
        let clicked = confirm_target(&tree, find("parent"), &seen, &options);
        assert_eq!(clicked, Ok(seen));

        // Un montage apparu entre l'ouverture et le clic : refusé, puis dit à la réouverture.
        let alone = find("seul");
        let seen = open_target(&tree, alone, &options).expect("cible");
        assert!(seen.mounts.is_empty());
        mount(&disk, "seul/vide");
        assert_eq!(
            confirm_target(&tree, alone, &seen, &options),
            Err(text::GUI_TRASH_CHANGED.get())
        );
        let seen = open_target(&tree, alone, &options).expect("cible");
        assert_eq!(shown(&seen), [root.join("seul/vide")]);

        // Devenu lui-même un point de montage depuis l'analyse.
        assert_eq!(
            open_target(&tree, find("seul/vide"), &options),
            Err(text::GUI_TRASH_MOUNT.get())
        );

        // Dans la corbeille : vu avant de la vider, à tout niveau, et l'empreinte relue juste avant
        // le vidage change avec lui.
        let bin = || platform::recycle_bin_contents(root).expect("corbeille");
        let listing = || platform::recycle_bin_listing(root).expect("corbeille");
        let empty = bin();
        assert!(!empty.mounted);
        for (args, place) in [
            (&bind[..], "donnees/Trash/files/ancien/alias"),
            (&disk[..], "donnees/Trash/files"),
        ] {
            mount(args, place);
            assert!(bin().mounted, "{place}");
            assert_ne!(listing(), empty.listing, "{place}");
            let status = std::process::Command::new("umount")
                .arg(root.join(place))
                .status();
            assert!(status.expect("umount").success(), "{place}");
            assert_eq!(listing(), empty.listing, "{place}");
        }

        // Un montage que la confirmation n'a pas annoncé arrête le déplacement ; annoncé, il part.
        let unseen = super::TrashTarget {
            mounts: Vec::new(),
            ..seen.clone()
        };
        assert_eq!(super::trash(&unseen), Err(super::TrashError::Changed));
        assert!(root.join("seul/a.bin").exists());
        assert_eq!(super::trash(&seen), Ok(()));
        assert!(root.join("donnees/Trash/files/seul/a.bin").exists());
        assert!(bin().mounted);
    }

    #[cfg(target_os = "linux")]
    #[allow(clippy::expect_used)]
    fn scanned(root: &Path, options: &ScanOptions) -> Tree {
        let (cancel, progress) = (CancelToken::default(), Progress::default());
        let out = scan(root, options, &cancel, &progress);
        out.expect("analyse").tree
    }

    #[cfg(target_os = "linux")]
    #[allow(clippy::expect_used)]
    fn find_in(tree: &Tree, path: &Path) -> NodeId {
        let mut ids = tree.descendants(NodeId::ROOT);
        ids.find(|&id| tree.path(id) == path).expect("nœud")
    }

    /// Un lien vers son propre dossier n'est pas un second chemin vers le contenu : la
    /// confirmation reste l'habituelle, que les liens soient suivis ou non.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_link_to_its_own_folder_is_not_a_second_path() {
        let base = std::env::temp_dir().join(format!("scandisk-boucle-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(base.join("dossier")).expect("création");
        fs::write(base.join("dossier/a.bin"), [1u8; 100]).expect("écriture");
        std::os::unix::fs::symlink(".", base.join("dossier/boucle")).expect("lien");
        let opened = [false, true].map(|follow_links| {
            let options = ScanOptions {
                follow_links,
                ..ScanOptions::default()
            };
            let tree = scanned(&base, &options);
            let id = find_in(&tree, &base.join("dossier"));
            open_target(&tree, id, &options).map(|target| target.shared)
        });
        fs::remove_dir_all(&base).expect("nettoyage");
        assert_eq!(opened, [Ok(None), Ok(None)]);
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
            shared: None,
            mounts: Vec::new(),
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
