//! Parcours parallèle d'une arborescence.
//!
//! Chaque dossier est lu par une tâche `rayon` : elle lit toutes ses entrées et leurs
//! métadonnées sans verrou, puis verrouille l'arbre une seule fois pour insérer le lot
//! d'enfants et propager leurs tailles aux ancêtres (agrégation au fil de l'eau : l'arbre
//! partagé est cohérent à tout instant, ce qui permet l'affichage progressif). Les
//! sous-dossiers sont ensuite confiés à de nouvelles tâches.

use std::collections::{HashMap, HashSet};
use std::ffi::{OsStr, OsString};
use std::fs::{self, DirEntry, Metadata};

use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use rayon::prelude::*;

use crate::model::{Node, NodeFlags, NodeId, Totals, Tree};
use crate::platform::{self, FileId, MountTable, Place, Places, VolumeCtx};
use crate::progress::{CancelToken, Progress};
use crate::text;

const ENTRY_BATCH_SIZE: usize = 256;
/// Au-delà de ce nombre d'entrées, les éléments d'un même dossier sont examinés en
/// parallèle : sous Windows, chaque fichier demande une ouverture (identité, taille
/// compressée), et un dossier de 20 000 fichiers ne doit pas reposer sur un seul thread.
const PARALLEL_ENTRIES: usize = 64;

/// Options d'un scan.
#[derive(Debug, Clone)]
pub struct ScanOptions {
    /// Suivre les liens symboliques et jonctions (désactivé par défaut).
    pub follow_links: bool,
    /// Traverser les points de montage (désactivé par défaut) : les autres disques et partitions.
    /// Les sous-volumes btrfs montés du disque analysé le sont toujours ; les montages réseau et
    /// les dossiers de `excluded`, jamais.
    pub cross_mounts: bool,
    /// Dossiers jamais parcourus (par défaut `/proc`, `/sys`, `/dev`, `/run` sous Linux).
    pub excluded: Vec<PathBuf>,
    /// Analyse dont ce dossier fait partie (chemin réel de sa racine), pour en réanalyser une
    /// partie sans recompter un sous-volume btrfs déjà compté ailleurs : la racine de l'arbre
    /// porte alors `SKIPPED`. `None` : analyse à part.
    pub whole: Option<PathBuf>,
    /// Nombre de threads de travail (0 = nombre de cœurs).
    pub threads: usize,
    /// Sous Windows, lire directement la MFT NTFS quand c'est possible (administrateur,
    /// volume NTFS à lettre de lecteur, sans suivi des liens ni traversée des montages) ;
    /// sinon, ou en cas d'échec, parcours classique.
    pub fast_ntfs: bool,
}

impl ScanOptions {
    /// Faut-il mémoriser les dossiers parcourus ? Oui dès qu'un même dossier peut être
    /// atteint par deux chemins : liens suivis (boucles) ou montages traversés (un
    /// montage lié réexpose un dossier déjà compté, avec le même `(dev, ino)`).
    pub fn dedup_dirs(&self) -> bool {
        self.follow_links || self.cross_mounts
    }
}

impl Default for ScanOptions {
    fn default() -> ScanOptions {
        ScanOptions {
            follow_links: false,
            cross_mounts: false,
            excluded: platform::default_excluded(),
            whole: None,
            threads: 0,
            fast_ntfs: true,
        }
    }
}

/// Erreurs empêchant de démarrer un scan (les erreurs pendant le scan, elles, ne
/// l'interrompent jamais : elles sont comptées et marquées sur les nœuds).
#[derive(Debug, thiserror::Error)]
pub enum ScanError {
    #[error("{} {}{}{source}", text::ERR_ROOT_UNREADABLE.get(), path.display(), text::COLON.get())]
    Root { path: PathBuf, source: io::Error },
    #[error("{} {}", path.display(), text::ERR_NOT_A_DIRECTORY.get())]
    NotADirectory { path: PathBuf },
    #[error("{}{}{source}", text::ERR_THREAD.get(), text::COLON.get())]
    Thread { source: io::Error },
}

/// Résultat d'un scan terminé ou annulé.
#[derive(Debug)]
pub struct ScanOutcome {
    pub tree: Tree,
    /// Nombre d'erreurs d'accès rencontrées.
    pub errors: u64,
    /// Vrai si le scan a été interrompu (l'arbre est alors partiel mais cohérent).
    pub cancelled: bool,
    /// Vrai si un dossier est compté à un autre endroit (sous-volume btrfs visible par plusieurs
    /// chemins). `SKIPPED` seul ne le dit pas : il marque aussi les liens déjà suivis, les
    /// dossiers exclus et les autres disques.
    pub elsewhere: bool,
    pub elapsed: Duration,
}

/// Racine du scan préparée : chemin affiché et chemin réellement parcouru.
pub(crate) struct Root {
    /// Chemin absolu tel que donné par l'utilisateur (sert à reconstruire les chemins).
    pub display: PathBuf,
    /// Chemin canonique (liens résolus) : comparable aux points de montage du système.
    pub walk: PathBuf,
    /// Chemin canonique s'il a pu être obtenu (sinon `walk` est le chemin affiché).
    pub real: Option<PathBuf>,
    pub meta: Metadata,
}

impl Root {
    pub(crate) fn prepare(root: &Path) -> Result<Root, ScanError> {
        let root_err = |source| ScanError::Root {
            path: root.to_path_buf(),
            source,
        };
        let display = std::path::absolute(root).map_err(root_err)?;
        // La racine elle-même est suivie si c'est un lien : c'est ce que l'utilisateur vise.
        let meta = fs::metadata(&display).map_err(root_err)?;
        if !meta.is_dir() {
            return Err(ScanError::NotADirectory { path: display });
        }
        let real = fs::canonicalize(&display).ok();
        let walk = real.clone().unwrap_or_else(|| display.clone());
        Ok(Root {
            display,
            walk,
            real,
            meta,
        })
    }

    pub(crate) fn empty_tree(&self) -> Tree {
        let mut tree = Tree::new(self.display.clone(), platform::modified_secs(&self.meta));
        tree.set_root_id(platform::dir_id(&self.walk, &self.meta));
        tree.set_root_real(self.real.clone());
        tree
    }
}

/// Scanne `root` de façon synchrone (bloque jusqu'à la fin ou l'annulation).
pub fn scan(
    root: &Path,
    options: &ScanOptions,
    cancel: &CancelToken,
    progress: &Progress,
) -> Result<ScanOutcome, ScanError> {
    let root = Root::prepare(root)?;
    let tree = Mutex::new(root.empty_tree());
    let elsewhere = run(&tree, root, options, cancel, progress);
    Ok(ScanOutcome {
        tree: tree.into_inner().unwrap_or_else(PoisonError::into_inner),
        errors: progress.errors(),
        cancelled: cancel.is_cancelled(),
        elsewhere,
        elapsed: progress.snapshot().elapsed,
    })
}

/// Lance le parcours dans un pool de threads dédié et remplit `tree`. Rend
/// [`ScanOutcome::elsewhere`].
pub(crate) fn run(
    tree: &Mutex<Tree>,
    root: Root,
    options: &ScanOptions,
    cancel: &CancelToken,
    progress: &Progress,
) -> bool {
    #[cfg(windows)]
    if options.fast_ntfs
        && !options.follow_links
        && !options.cross_mounts
        && try_mft(tree, &root, &options.excluded, cancel, progress)
    {
        return false;
    }
    let (places, place) = platform::shared_places(
        options.whole.as_deref().unwrap_or(&root.walk),
        &root.walk,
        &options.excluded,
        options.cross_mounts,
    );
    if place != Place::Counted {
        let mut tree = tree.lock().unwrap_or_else(PoisonError::into_inner);
        tree.add_flags(NodeId::ROOT, NodeFlags::SKIPPED);
        if place == Place::Elsewhere {
            return true;
        }
    }
    let ctx = Ctx {
        tree,
        options,
        cancel,
        progress,
        volume: VolumeCtx::for_root(&root.walk),
        mounts: platform::mount_table(),
        places,
        elsewhere: AtomicBool::new(place != Place::Counted),
        seen_files: Mutex::new(HashSet::new()),
        seen_dirs: Mutex::new(HashSet::new()),
    };
    let dev = platform::device_id(&root.walk, &root.meta);
    if options.dedup_dirs() {
        if let Some(id) = platform::dir_id(&root.walk, &root.meta) {
            ctx.seen_dirs
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert(id);
        }
    }
    let walk = root.walk;
    let job = || rayon::scope(|s| scan_dir(s, &ctx, NodeId::ROOT, walk, dev, place));
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(options.threads)
        .thread_name(|i| format!("scandisk-{i}"))
        .build();
    match pool {
        Ok(pool) => pool.install(job),
        // Impossible de créer un pool dédié : on se rabat sur le pool global.
        Err(_) => job(),
    }
    ctx.elsewhere.into_inner()
}

/// Scan rapide par la MFT (Windows). Renvoie `false` s'il faut faire un parcours classique
/// (droits insuffisants, volume non NTFS, dossier introuvable dans la MFT…).
#[cfg(windows)]
fn try_mft(
    tree: &Mutex<Tree>,
    root: &Root,
    excluded: &[PathBuf],
    cancel: &CancelToken,
    progress: &Progress,
) -> bool {
    use crate::mft::{MftError, build_tree};
    let Ok((volume_root, entries)) = platform::read_mft(&root.walk, cancel) else {
        return cancel.is_cancelled();
    };
    match build_tree(
        &entries,
        &volume_root,
        &root.walk,
        excluded,
        tree,
        cancel,
        progress,
    ) {
        Ok(()) | Err(MftError::Cancelled) => {
            progress.set_fast_ntfs();
            true
        }
        // Dossier introuvable ou MFT incohérente : rien n'a été inséré (l'échec survient
        // avant le premier lot), le parcours classique prend le relais.
        Err(_) => false,
    }
}

/// Contexte partagé par toutes les tâches d'un scan.
struct Ctx<'a> {
    tree: &'a Mutex<Tree>,
    options: &'a ScanOptions,
    cancel: &'a CancelToken,
    progress: &'a Progress,
    volume: VolumeCtx,
    mounts: MountTable,
    /// Où compter ce qui est visible à plusieurs endroits du disque analysé.
    places: Places,
    /// Un dossier est compté à un autre endroit.
    elsewhere: AtomicBool,
    /// Fichiers déjà comptés (liens durs, ou tous les fichiers si on suit les liens).
    seen_files: Mutex<HashSet<FileId>>,
    /// Dossiers déjà parcourus (uniquement si [`ScanOptions::dedup_dirs`]).
    seen_dirs: Mutex<HashSet<FileId>>,
}

/// Sous-dossier à parcourir après insertion du lot courant.
struct Pending {
    /// Position dans le lot d'enfants.
    slot: usize,
    descent: Descent,
}

/// Sous-dossier à parcourir : son chemin, son périphérique et ce qu'on y compte.
type Descent = (PathBuf, Option<u64>, Place);

/// Lit un dossier, insère ses enfants et lance le parcours des sous-dossiers.
fn scan_dir<'s>(
    s: &rayon::Scope<'s>,
    ctx: &'s Ctx<'s>,
    id: NodeId,
    path: PathBuf,
    dev: Option<u64>,
    place: Place,
) {
    if ctx.cancel.is_cancelled() {
        return;
    }
    ctx.progress.set_current(&path);
    let entries = match fs::read_dir(&path) {
        Ok(entries) => entries,
        Err(_) => {
            ctx.progress.add_error();
            ctx.lock_tree().add_flags(id, NodeFlags::ERROR);
            return;
        }
    };

    let parent = Parent {
        dev,
        place,
        shared: ctx.places.get(&path),
    };
    let mut batch = Batch::default();
    for made in entry_batches(entries, ctx.cancel, |entry| {
        entry.map(|entry| ctx.make_node(&entry, parent))
    }) {
        for entry in made {
            match entry {
                Ok(Some((node, descend))) => batch.push(node, descend),
                Ok(None) => {}
                Err(_) => {
                    ctx.progress.add_error();
                    batch.error = true;
                }
            }
        }
    }

    let first = ctx.insert(id, batch.nodes, batch.totals, batch.error);
    ctx.progress.add(
        u64::from(batch.totals.files),
        u64::from(batch.totals.dirs),
        batch.totals.logical,
    );
    let Some(first) = first else { return };
    for pending in batch.pending {
        let child = first.offset(pending.slot);
        let (path, dev, place) = pending.descent;
        s.spawn(move |s| scan_dir(s, ctx, child, path, dev, place));
    }
}

/// Dossier en cours de lecture, vu de ses enfants.
#[derive(Clone, Copy)]
struct Parent<'a> {
    dev: Option<u64>,
    place: Place,
    /// Enfants visibles aussi ailleurs sur le disque.
    shared: Option<&'a HashMap<OsString, Place>>,
}

impl Parent<'_> {
    /// Ce qu'on fait de l'enfant `name`, s'il est visible aussi ailleurs.
    fn shared(&self, name: &OsStr) -> Option<Place> {
        self.shared.and_then(|names| names.get(name)).copied()
    }

    /// Le contenu est compté à un autre endroit.
    fn elsewhere(&self, name: &OsStr) -> bool {
        self.shared(name).unwrap_or(self.place) != Place::Counted
    }
}

fn entry_batches<'a, T: Send + 'a, U: Send + 'a>(
    mut entries: impl Iterator<Item = T> + 'a,
    cancel: &'a CancelToken,
    make: impl Fn(T) -> U + Sync + 'a,
) -> impl Iterator<Item = Vec<U>> + 'a {
    std::iter::from_fn(move || {
        if cancel.is_cancelled() {
            return None;
        }
        let items: Vec<_> = entries.by_ref().take(ENTRY_BATCH_SIZE).collect();
        if items.is_empty() || cancel.is_cancelled() {
            return None;
        }
        Some(if items.len() >= PARALLEL_ENTRIES {
            items.into_par_iter().map(&make).collect()
        } else {
            items.into_iter().map(&make).collect()
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancellation_during_metadata_keeps_the_completed_batch_only() {
        let cancel = CancelToken::new();
        let total = 8192;
        let completed: Vec<_> = entry_batches(0..total, &cancel, |i| {
            if i == 0 {
                cancel.cancel();
            }
            i
        })
        .flatten()
        .collect();
        assert_eq!(completed.len(), ENTRY_BATCH_SIZE, "annulation ignorée");
        assert!(completed.iter().copied().eq(0..completed.len()));
    }
}

/// Enfants d'un dossier en cours de lecture.
#[derive(Default)]
struct Batch {
    nodes: Vec<Node>,
    totals: Totals,
    pending: Vec<Pending>,
    error: bool,
}

impl Batch {
    fn push(&mut self, node: Node, descend: Option<Descent>) {
        if node.is_dir() {
            self.totals.dirs += 1;
        } else {
            self.totals.files += 1;
            if node.counts_toward_totals() {
                self.totals.logical += node.logical;
                self.totals.allocated += node.allocated;
            }
        }
        if let Some(descent) = descend {
            self.pending.push(Pending {
                slot: self.nodes.len(),
                descent,
            });
        }
        self.nodes.push(node);
    }
}

impl Ctx<'_> {
    fn lock_tree(&self) -> std::sync::MutexGuard<'_, Tree> {
        self.tree.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Insère le lot sous `id` et propage les totaux. Renvoie l'id du premier enfant.
    fn insert(&self, id: NodeId, nodes: Vec<Node>, totals: Totals, error: bool) -> Option<NodeId> {
        let mut tree = self.lock_tree();
        if error {
            tree.add_flags(id, NodeFlags::ERROR);
        }
        if nodes.is_empty() {
            return None;
        }
        let first = tree.push_children(id, nodes);
        match first {
            Some(_) => tree.add_to_ancestors(id, totals),
            // Arène pleine (plus de 4 milliards d'entrées) : on signale sans planter.
            None => {
                tree.add_flags(id, NodeFlags::ERROR);
                self.progress.add_error();
            }
        }
        first
    }

    /// Construit le nœud d'une entrée ; renvoie aussi le dossier à parcourir, s'il y a lieu.
    /// `None` : fichier d'un dossier seulement traversé, compté à un autre endroit.
    fn make_node(&self, entry: &DirEntry, parent: Parent<'_>) -> Option<(Node, Option<Descent>)> {
        let name = entry.file_name().into_boxed_os_str();
        let Ok(file_type) = entry.file_type() else {
            return Some((self.error_node(name, false), None));
        };
        let mut flags = NodeFlags::empty();
        if !file_type.is_dir() && parent.elsewhere(&name) {
            if parent.place != Place::Counted {
                return None;
            }
            // Fichier monté sur un autre : le même, comme un lien dur.
            flags = NodeFlags::HARDLINK_DUP;
        }
        if file_type.is_symlink() {
            return Some(self.link_node(entry, name, parent));
        }
        let Ok(meta) = entry.metadata() else {
            return Some((self.error_node(name, file_type.is_dir()), None));
        };
        Some(if file_type.is_dir() {
            self.dir_node(entry.path(), name, &meta, parent, flags)
        } else {
            (self.file_node(entry, name, &meta, false, flags), None)
        })
    }

    fn error_node(&self, name: Box<std::ffi::OsStr>, is_dir: bool) -> Node {
        self.progress.add_error();
        let mut flags = NodeFlags::ERROR;
        if is_dir {
            flags.insert(NodeFlags::DIR);
        }
        Node::new(name, flags)
    }

    fn file_node(
        &self,
        entry: &DirEntry,
        name: Box<std::ffi::OsStr>,
        meta: &Metadata,
        follow: bool,
        mut flags: NodeFlags,
    ) -> Node {
        let info = platform::file_info(&self.volume, entry, meta, follow);
        if info.cloud {
            flags.insert(NodeFlags::CLOUD);
        }
        // Déjà compté ailleurs : il ne doit pas passer pour la première occurrence.
        let shared = !flags.contains(NodeFlags::HARDLINK_DUP)
            && (info.links > 1 || self.options.follow_links);
        if let Some(id) = info.id.filter(|_| shared) {
            let first_time = self
                .seen_files
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert(id);
            if !first_time {
                flags.insert(NodeFlags::HARDLINK_DUP);
            }
        }
        let mut node = Node::new(name, flags);
        node.logical = info.logical;
        node.allocated = info.allocated;
        node.modified = platform::modified_secs(meta).unwrap_or(Node::UNKNOWN_TIME);
        node
    }

    fn dir_node(
        &self,
        path: PathBuf,
        name: Box<std::ffi::OsStr>,
        meta: &Metadata,
        parent: Parent<'_>,
        mut flags: NodeFlags,
    ) -> (Node, Option<Descent>) {
        flags.insert(NodeFlags::DIR);
        let dev = platform::device_id(&path, meta);
        let excluded = self.options.excluded.contains(&path);
        let mount = !excluded && self.is_mount_point(&path, dev, parent.dev);
        if mount {
            flags.insert(NodeFlags::MOUNT_POINT);
        }
        let shared = parent.shared(&name);
        // Un autre disque monté dans un dossier compté ailleurs n'est pas, lui, compté ailleurs.
        let other_disk = mount && shared.is_none();
        let place = match shared {
            Some(place) => place,
            None if other_disk || parent.place == Place::Counted => Place::Counted,
            None => Place::Elsewhere,
        };
        if place != Place::Counted {
            self.elsewhere.store(true, Ordering::Relaxed);
        }
        let network = self.mounts.network.contains(&path);
        let descend = place != Place::Elsewhere
            && !excluded
            && (!other_disk || (self.options.cross_mounts && !network));
        if !descend || place == Place::Crossed {
            flags.insert(NodeFlags::SKIPPED);
        }
        let descend =
            descend && (place == Place::Crossed || self.first_visit(&path, meta, &mut flags));
        let mut node = Node::new(name, flags);
        node.modified = platform::modified_secs(meta).unwrap_or(Node::UNKNOWN_TIME);
        (node, descend.then_some((path, dev, place)))
    }

    /// Quand on suit les liens ou traverse les montages, un dossier n'est parcouru
    /// qu'une fois : anti-boucle, et pas de double compte via un montage lié.
    fn first_visit(&self, path: &Path, meta: &Metadata, flags: &mut NodeFlags) -> bool {
        if !self.options.dedup_dirs() {
            return true;
        }
        let Some(id) = platform::dir_id(path, meta) else {
            return true;
        };
        let first = self
            .seen_dirs
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(id);
        if !first {
            flags.insert(NodeFlags::SKIPPED);
        }
        first
    }

    fn is_mount_point(&self, path: &Path, dev: Option<u64>, parent_dev: Option<u64>) -> bool {
        let dev_changed = matches!((dev, parent_dev), (Some(a), Some(b)) if a != b);
        match &self.mounts.mount_points {
            // La table est fiable pour les vrais montages (y compris les montages liés,
            // invisibles via st_dev) et ignore les sous-volumes btrfs, qui changent
            // st_dev sans être des montages. En suivant les liens, les chemins ne sont
            // plus canoniques : on ajoute alors la comparaison des périphériques.
            Some(set) => set.contains(path) || (self.options.follow_links && dev_changed),
            None => dev_changed,
        }
    }

    /// Lien symbolique ou jonction : suivi seulement si l'option est active.
    fn link_node(
        &self,
        entry: &DirEntry,
        name: Box<std::ffi::OsStr>,
        parent: Parent<'_>,
    ) -> (Node, Option<Descent>) {
        let path = entry.path();
        if self.options.follow_links {
            // Lien cassé : on retombe sur le traitement du lien lui-même.
            if let Ok(meta) = fs::metadata(&path) {
                if meta.is_dir() {
                    return self.dir_node(path, name, &meta, parent, NodeFlags::LINK);
                }
                return (
                    self.file_node(entry, name, &meta, true, NodeFlags::LINK),
                    None,
                );
            }
        }
        match entry.metadata() {
            Ok(meta) => (
                self.file_node(entry, name, &meta, false, NodeFlags::LINK),
                None,
            ),
            Err(_) => (self.error_node(name, false), None),
        }
    }
}
