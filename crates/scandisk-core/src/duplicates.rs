//! Recherche de fichiers en double, en entonnoir :
//! 1. regroupement par taille exacte (aucune lecture disque) ;
//! 2. empreinte `blake3` des 64 premiers Kio des fichiers de même taille ;
//! 3. empreinte complète seulement pour ceux qui coïncident encore.
//!
//! La lecture des fichiers se fait **hors du verrou de l'arbre** : on relève d'abord la
//! liste des candidats (`collect_candidates`, rapide), puis on lit les fichiers
//! (`find_duplicates`), éventuellement dans un autre thread. Lecture seule : aucun
//! fichier n'est jamais modifié.

use std::collections::HashMap;
use std::fs::File;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, AtomicU64, Ordering};

use rayon::prelude::*;

use crate::analysis::counted_file;
use crate::copy_check::same_content;
use crate::model::{NodeFlags, NodeId, Tree};
use crate::progress::CancelToken;
use crate::sides::{Places, Side, Why};
use crate::units::{UnitSystem, format_count, format_size};
use crate::{platform, text};

/// Taille lue pour l'empreinte partielle.
pub const PARTIAL_BYTES: usize = 64 * 1024;
/// Taille des lectures pour l'empreinte complète.
const READ_BUFFER: usize = 1024 * 1024;
/// Nombre de fichiers lus en parallèle : assez pour un SSD, sans écrouler un disque
/// dur à plateaux par des accès dispersés.
const READ_THREADS: usize = 4;

/// Options de la recherche.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DuplicateOptions {
    /// Taille minimale des fichiers comparés (au moins 1 octet : les fichiers vides
    /// sont tous « identiques » et sans intérêt).
    pub min_size: u64,
}

impl Default for DuplicateOptions {
    fn default() -> DuplicateOptions {
        DuplicateOptions { min_size: 1 }
    }
}

/// Fichier candidat, relevé dans l'arbre.
#[derive(Debug, Clone)]
pub struct Candidate {
    pub id: NodeId,
    pub path: PathBuf,
    pub size: u64,
}

/// Relève les fichiers à comparer sous `root` : fichiers comptés (les liens durs
/// supplémentaires sont déjà écartés), hors liens symboliques, erreurs d'accès et
/// fichiers « en ligne uniquement » (les lire déclencherait leur téléchargement),
/// d'au moins `min_size` octets, et dont au moins un autre a exactement la même taille.
pub fn collect_candidates(tree: &Tree, root: NodeId, options: DuplicateOptions) -> Vec<Candidate> {
    let min = options.min_size.max(1);
    let excluded = [NodeFlags::LINK, NodeFlags::CLOUD, NodeFlags::ERROR];
    let mut by_size: HashMap<u64, Vec<NodeId>> = HashMap::new();
    for id in tree.descendants(root) {
        let node = tree.get(id);
        if !counted_file(node)
            || node.logical < min
            || excluded.iter().any(|f| node.flags.contains(*f))
        {
            continue;
        }
        by_size.entry(node.logical).or_default().push(id);
    }
    let mut candidates: Vec<Candidate> = by_size
        .into_iter()
        .filter(|(_, ids)| ids.len() > 1)
        .flat_map(|(size, ids)| ids.into_iter().map(move |id| (size, id)))
        .map(|(size, id)| Candidate {
            id,
            path: tree.path(id),
            size,
        })
        .collect();
    // Ordre stable : par taille décroissante (les gros doublons sortent en premier).
    candidates.sort_by(|a, b| b.size.cmp(&a.size).then(a.id.cmp(&b.id)));
    candidates
}

/// Étape en cours.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    Partial,
    Full,
    Done,
}

impl Stage {
    pub fn label(self) -> &'static str {
        match self {
            Stage::Partial => text::DUP_STAGE_PARTIAL.get(),
            Stage::Full => text::DUP_STAGE_FULL.get(),
            Stage::Done => text::DUP_STAGE_DONE.get(),
        }
    }
}

/// Progression partagée avec l'appelant (lisible depuis un autre thread).
#[derive(Debug, Default)]
pub struct DuplicateProgress {
    stage: AtomicU8,
    total: AtomicU64,
    done: AtomicU64,
    bytes: AtomicU64,
    errors: AtomicU64,
}

/// Photographie de la progression.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DuplicateSnapshot {
    pub stage: Stage,
    /// Fichiers à lire à l'étape en cours, et déjà lus.
    pub total: u64,
    pub done: u64,
    /// Octets lus depuis le début.
    pub bytes: u64,
    /// Fichiers illisibles ou modifiés depuis le scan (ignorés).
    pub errors: u64,
}

impl DuplicateProgress {
    pub fn snapshot(&self) -> DuplicateSnapshot {
        DuplicateSnapshot {
            stage: match self.stage.load(Ordering::Relaxed) {
                0 => Stage::Partial,
                1 => Stage::Full,
                _ => Stage::Done,
            },
            total: self.total.load(Ordering::Relaxed),
            done: self.done.load(Ordering::Relaxed),
            bytes: self.bytes.load(Ordering::Relaxed),
            errors: self.errors.load(Ordering::Relaxed),
        }
    }

    fn start(&self, stage: Stage, total: usize) {
        self.stage.store(stage as u8, Ordering::Relaxed);
        self.total.store(total as u64, Ordering::Relaxed);
        self.done.store(0, Ordering::Relaxed);
    }
}

/// Groupe de fichiers au contenu identique.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DuplicateGroup {
    /// Taille de chaque exemplaire.
    pub size: u64,
    pub files: Vec<NodeId>,
}

impl DuplicateGroup {
    /// Espace libéré en ne gardant qu'un exemplaire (taille logique).
    pub fn wasted(&self) -> u64 {
        self.size * (self.files.len() as u64).saturating_sub(1)
    }
}

/// Résultat d'une recherche.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DuplicateReport {
    /// Groupes triés par espace récupérable décroissant.
    pub groups: Vec<DuplicateGroup>,
    /// Vrai si la recherche a été interrompue (résultat partiel ou vide).
    pub cancelled: bool,
    /// Vrai si des fichiers ont été réanalysés depuis : leur contenu n'a pas été relu.
    pub outdated: bool,
    /// Fichiers ignorés (illisibles, verrouillés, modifiés ou supprimés depuis le scan).
    pub errors: u64,
    /// Nombre de fichiers lus à chaque étape (partielle, complète).
    pub read_partial: u64,
    pub read_full: u64,
    /// Fichiers rangés avec les programmes, et pourquoi (voir [`arrange`](Self::arrange)).
    programs: HashMap<NodeId, Why>,
}

impl DuplicateReport {
    /// Range chaque fichier du côté personnel ou du côté des programmes, puis trie les
    /// groupes par place prise par leurs copies en trop.
    pub fn arrange(&mut self, tree: &Tree, places: &Places) {
        self.sort_files(tree, places);
        let mut groups = std::mem::take(&mut self.groups);
        groups.sort_by_key(|group| std::cmp::Reverse(self.extra(group)));
        self.groups = groups;
    }

    fn sort_files(&mut self, tree: &Tree, places: &Places) {
        let files = self.groups.iter().flat_map(|group| &group.files);
        self.programs = files
            .filter_map(|&id| Some((id, places.why(&tree.path(id))?)))
            .collect();
    }

    /// Pourquoi ce fichier est du côté des programmes ; `None` : fichier personnel.
    pub fn why(&self, id: NodeId) -> Option<Why> {
        self.programs.get(&id).copied()
    }

    /// Un groupe est personnel s'il a au moins deux copies personnelles : une seule, et
    /// l'utilisateur n'a rien à trier.
    pub fn side(&self, group: &DuplicateGroup) -> Side {
        if self.personal(group) > 1 {
            Side::Personal
        } else {
            Side::Programs
        }
    }

    /// Nombre d'exemplaires annoncé pour un groupe : du côté personnel, sans les copies des
    /// programmes.
    pub fn copies(&self, group: &DuplicateGroup) -> usize {
        match self.side(group) {
            Side::Personal => self.personal(group),
            Side::Programs => group.files.len(),
        }
    }

    /// Seule copie personnelle de son groupe encore dans l'arbre : les autres sont dans la
    /// corbeille ou avec les programmes.
    pub fn only_personal(&self, tree: &Tree, id: NodeId) -> bool {
        let personal = |id: &NodeId| !self.programs.contains_key(id);
        let mut groups = self.groups.iter();
        let group = groups.find(|group| group.files.contains(&id));
        personal(&id)
            && group.is_some_and(|group| {
                let mut others = group.files.iter().filter(|&&other| other != id);
                !others.any(|other| personal(other) && tree.is_attached(*other))
            })
    }

    fn personal(&self, group: &DuplicateGroup) -> usize {
        let personal = |id: &&NodeId| !self.programs.contains_key(id);
        group.files.iter().filter(personal).count()
    }

    /// Place prise par les copies en trop d'un groupe. Du côté personnel, seules les copies
    /// personnelles comptent.
    pub fn extra(&self, group: &DuplicateGroup) -> u64 {
        group.size * (self.copies(group) as u64).saturating_sub(1)
    }

    /// Nombre de groupes d'un côté, et place prise par leurs copies en trop.
    pub fn total(&self, side: Side) -> (usize, u64) {
        let groups = self.on(side);
        groups.fold((0, 0), |(count, extra), group| {
            (count + 1, extra + self.extra(group))
        })
    }

    /// Résumé d'un côté : « Fichiers personnels · 9 groupes de doublons · 4,7 Gio de copies en
    /// trop ».
    pub fn summary(&self, side: Side, units: UnitSystem) -> String {
        let (groups, extra) = self.total(side);
        let groups = groups as u64;
        format!(
            "{} · {} {} · {} {}",
            side.label(),
            format_count(groups),
            text::plural(groups, &text::GUI_DUP_GROUP, &text::GUI_DUP_GROUPS),
            self.space(format_size(extra, units)),
            side.copies()
        )
    }

    /// Groupes d'un côté, dans l'ordre d'affichage.
    pub fn on(&self, side: Side) -> impl Iterator<Item = &DuplicateGroup> {
        self.groups
            .iter()
            .filter(move |group| self.side(group) == side)
    }

    /// Fichiers d'un groupe encore dans l'arbre : copies personnelles d'abord, corbeille à la
    /// fin, et de la plus ancienne à la plus récente.
    pub fn present(&self, tree: &Tree, group: &DuplicateGroup) -> Vec<NodeId> {
        let files = group.files.iter().copied();
        let mut present: Vec<NodeId> = files.filter(|&id| tree.is_attached(id)).collect();
        present.sort_by_key(|&id| {
            let date = tree.get(id).modified_secs().unwrap_or(i64::MAX);
            let rank = match self.why(id) {
                None => 0,
                Some(Why::Trash) => 2,
                Some(_) => 1,
            };
            (rank, date)
        });
        present
    }

    /// Espace récupérable total.
    pub fn wasted(&self) -> u64 {
        self.groups.iter().map(DuplicateGroup::wasted).sum()
    }

    /// Espace récupérable à afficher, `size` étant déjà mis en forme. Après une réanalyse, ce
    /// n'est qu'un maximum : le contenu a pu changer, ou une copie devenir un lien dur, dont la
    /// suppression ne libère rien.
    pub fn space(&self, size: String) -> String {
        if self.outdated {
            format!("{} {size}", text::DUP_UP_TO.get())
        } else {
            size
        }
    }

    /// Retire les fichiers qui ne sont plus dans l'arbre (mis à la corbeille), et les groupes
    /// où il reste moins de deux fichiers. Renvoie les anciennes positions des groupes gardés,
    /// ou `None` si rien n'a changé.
    pub fn prune(&mut self, tree: &Tree) -> Option<Vec<usize>> {
        self.update(tree, |ids| {
            let present = |&id: &NodeId| tree.is_attached(id).then_some(id);
            ids.iter().map(present).collect()
        })
    }

    /// Après la réanalyse d'une partie de l'arbre : un fichier retrouvé au même endroit, avec
    /// la même taille et la même date, reste dans son groupe ; celui qui a disparu ou changé en
    /// sort, comme les groupes où il reste moins de deux fichiers. Le contenu n'est pas relu :
    /// le résultat est alors marqué [`outdated`](Self::outdated). Renvoie la même chose que
    /// [`prune`](Self::prune).
    pub fn refresh(&mut self, tree: &Tree) -> Option<Vec<usize>> {
        let excluded = [
            NodeFlags::DIR,
            NodeFlags::LINK,
            NodeFlags::CLOUD,
            NodeFlags::ERROR,
        ];
        let kept = self.update(tree, |ids| {
            let current = ids.iter().zip(tree.current_ids(ids));
            current
                .map(|(&old, now)| {
                    now.filter(|&now| {
                        let (before, node) = (tree.get(old), tree.get(now));
                        now == old
                            || (node.logical == before.logical
                                && node.modified == before.modified
                                && !excluded.iter().any(|&flag| node.flags.contains(flag)))
                    })
                })
                .collect()
        });
        self.outdated |= kept.is_some();
        kept
    }

    /// Remplace les fichiers du résultat par ceux que rend `current`, dans le même ordre.
    fn update(
        &mut self,
        tree: &Tree,
        current: impl FnOnce(&[NodeId]) -> Vec<Option<NodeId>>,
    ) -> Option<Vec<usize>> {
        let ids: Vec<NodeId> = self
            .groups
            .iter()
            .flat_map(|group| group.files.iter().copied())
            .collect();
        if ids.iter().all(|&id| tree.is_attached(id)) {
            return None;
        }
        let current = current(&ids);
        // Même chemin, donc même côté.
        let moved = ids.iter().zip(&current);
        self.programs = moved
            .filter_map(|(old, now)| Some(((*now)?, *self.programs.get(old)?)))
            .collect();
        let mut current = current.into_iter();
        let mut kept = Vec::new();
        for (index, mut group) in std::mem::take(&mut self.groups).into_iter().enumerate() {
            let count = group.files.len();
            group.files = current.by_ref().take(count).flatten().collect();
            if group.files.len() > 1 {
                kept.push(index);
                self.groups.push(group);
            }
        }
        Some(kept)
    }
}

/// Ce que donne la relecture de deux exemplaires avant la suppression de l'un d'eux.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Recheck {
    Identical,
    Different,
    /// L'exemplaire qui resterait n'est plus là, ou son chemin mène au fichier à supprimer.
    OtherMissing,
    /// La comparaison n'a rien prouvé : un des deux ne peut pas être lu, n'est plus qu'en ligne
    /// (le lire le téléchargerait), ou son chemin réel est inconnu.
    Unreadable,
}

/// Compare en entier `target`, à supprimer, et `other`, l'exemplaire qui resterait. `None` si
/// `cancel` a arrêté la lecture.
pub fn recheck(target: &Path, other: &Path, cancel: &CancelToken) -> Option<Recheck> {
    let missing = |error: &io::Error| {
        matches!(
            error.kind(),
            io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
        )
    };
    match std::fs::symlink_metadata(other) {
        Ok(meta) if !meta.is_file() => return Some(Recheck::OtherMissing),
        Ok(meta) if platform::online_only(&meta) => return Some(Recheck::Unreadable),
        Ok(_) => {}
        Err(error) if missing(&error) => return Some(Recheck::OtherMissing),
        Err(_) => return Some(Recheck::Unreadable),
    }
    match std::fs::symlink_metadata(target) {
        Ok(meta) if meta.is_file() && !platform::online_only(&meta) => {}
        _ => return Some(Recheck::Unreadable),
    }
    // Sans les deux chemins réels, rien ne dit que ce sont deux fichiers.
    match (std::fs::canonicalize(target), std::fs::canonicalize(other)) {
        (Ok(target), Ok(other)) if target == other => return Some(Recheck::OtherMissing),
        (Ok(_), Ok(_)) => {}
        _ => return Some(Recheck::Unreadable),
    }
    match same_content(target, other, cancel) {
        Ok(None) => None,
        Ok(Some(true)) => Some(Recheck::Identical),
        Ok(Some(false)) => Some(Recheck::Different),
        Err(_) => Some(Recheck::Unreadable),
    }
}

/// Empreinte d'un fichier : les `limit` premiers octets (ou tout le fichier).
/// Échoue si la taille a changé depuis le scan (fichier modifié entre-temps), ou si le contenu
/// n'est plus qu'en ligne : le lire le téléchargerait.
fn hash_file(
    path: &PathBuf,
    expected: u64,
    limit: Option<usize>,
    progress: &DuplicateProgress,
) -> io::Result<[u8; 32]> {
    if platform::online_only(&std::fs::symlink_metadata(path)?) {
        return Err(io::ErrorKind::Unsupported.into());
    }
    let mut file = File::open(path)?;
    if file.metadata()?.len() != expected {
        return Err(io::Error::other(text::DUP_ERR_SIZE_CHANGED.get()));
    }
    let mut hasher = blake3::Hasher::new();
    let mut buffer = vec![0u8; limit.unwrap_or(READ_BUFFER).min(READ_BUFFER)];
    let mut remaining = limit.map_or(u64::MAX, |l| l as u64);
    while remaining > 0 {
        let want = buffer
            .len()
            .min(usize::try_from(remaining).unwrap_or(usize::MAX));
        let read = file.read(&mut buffer[..want])?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
        progress.bytes.fetch_add(read as u64, Ordering::Relaxed);
        remaining -= read as u64;
    }
    Ok(*hasher.finalize().as_bytes())
}

/// Calcule les empreintes d'un lot de candidats en parallèle. Les fichiers illisibles
/// sont comptés en erreur et écartés ; renvoie `None` si la recherche est annulée.
fn hash_all(
    candidates: Vec<Candidate>,
    limit: Option<usize>,
    cancel: &CancelToken,
    progress: &DuplicateProgress,
) -> Option<Vec<(Candidate, [u8; 32])>> {
    let job = || {
        candidates
            .into_par_iter()
            .filter_map(|c| {
                if cancel.is_cancelled() {
                    return None;
                }
                let result = hash_file(&c.path, c.size, limit, progress);
                progress.done.fetch_add(1, Ordering::Relaxed);
                match result {
                    Ok(hash) => Some((c, hash)),
                    Err(_) => {
                        progress.errors.fetch_add(1, Ordering::Relaxed);
                        None
                    }
                }
            })
            .collect::<Vec<_>>()
    };
    let hashed = match rayon::ThreadPoolBuilder::new()
        .num_threads(READ_THREADS)
        .build()
    {
        Ok(pool) => pool.install(job),
        Err(_) => job(),
    };
    (!cancel.is_cancelled()).then_some(hashed)
}

/// Garde les candidats dont (taille, empreinte) apparaît au moins deux fois.
fn keep_collisions(hashed: Vec<(Candidate, [u8; 32])>) -> HashMap<(u64, [u8; 32]), Vec<Candidate>> {
    let mut groups: HashMap<(u64, [u8; 32]), Vec<Candidate>> = HashMap::new();
    for (c, hash) in hashed {
        groups.entry((c.size, hash)).or_default().push(c);
    }
    groups.retain(|_, v| v.len() > 1);
    groups
}

/// Exécute l'entonnoir sur des candidats relevés par [`collect_candidates`].
pub fn find_duplicates(
    candidates: Vec<Candidate>,
    cancel: &CancelToken,
    progress: &DuplicateProgress,
) -> DuplicateReport {
    let mut report = DuplicateReport::default();
    // Étape 2 : début des fichiers.
    progress.start(Stage::Partial, candidates.len());
    report.read_partial = candidates.len() as u64;
    let Some(partial) = hash_all(candidates, Some(PARTIAL_BYTES), cancel, progress) else {
        report.cancelled = true;
        report.errors = progress.snapshot().errors;
        return report;
    };

    // Les fichiers de 64 Kio au plus sont entièrement lus : leurs groupes sont finaux.
    let mut finals: Vec<Vec<Candidate>> = Vec::new();
    let mut to_full: Vec<Candidate> = Vec::new();
    for ((size, _), group) in keep_collisions(partial) {
        if size <= PARTIAL_BYTES as u64 {
            finals.push(group);
        } else {
            to_full.extend(group);
        }
    }

    // Étape 3 : contenu complet des gros fichiers encore candidats.
    progress.start(Stage::Full, to_full.len());
    report.read_full = to_full.len() as u64;
    let Some(full) = hash_all(to_full, None, cancel, progress) else {
        report.cancelled = true;
        report.errors = progress.snapshot().errors;
        return report;
    };
    finals.extend(keep_collisions(full).into_values());

    report.groups = finals
        .into_iter()
        .map(|group| {
            let size = group.first().map_or(0, |c| c.size);
            let mut files: Vec<NodeId> = group.into_iter().map(|c| c.id).collect();
            files.sort();
            DuplicateGroup { size, files }
        })
        .collect();
    report
        .groups
        .sort_by(|a, b| b.wasted().cmp(&a.wasted()).then(a.files.cmp(&b.files)));
    report.errors = progress.snapshot().errors;
    progress.start(Stage::Done, 0);
    report
}
