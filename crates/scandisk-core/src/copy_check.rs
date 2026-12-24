//! Vérification d'une copie (écran « Migration », D6) : une source et sa copie, deux
//! dossiers différents, sont confrontées élément par élément. Ce qui manque dans la copie,
//! ce qu'elle a en plus, les fichiers de taille ou de date différente, et, en option, ceux
//! dont le contenu diffère.
//!
//! Les enfants sont appariés par nom, puis sans tenir compte de la casse (une copie vers
//! un disque Windows ou un partage peut changer la casse). Les dates sont comparées à
//! deux secondes près, la précision du FAT32 et de l'exFAT. Un dossier absent d'un côté
//! est listé seul, avec le nombre de fichiers qu'il contient.
//!
//! Liens (jonctions, liens symboliques) : un lien de la copie à la place d'un vrai élément
//! de la source est un écart, puisque les données ne sont pas copiées (une « copie » qui
//! renvoie vers la source passerait sinon pour complète). Deux liens se comparent par leur
//! cible, sans la suivre : un lien cassé n'est accepté que s'il reproduit celui de la
//! source. Un lien de la source recopié en vrai dossier est accepté ; son contenu n'est
//! comparé que si la source a été analysée en suivant les liens. Une copie qui est le
//! dossier source lui-même (racine identique une fois les liens résolus) est un écart.

use std::collections::{HashMap, HashSet};
use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::model::{Node, NodeFlags, NodeId, Tree};
use crate::nfd::nfd;
use crate::platform;
use crate::progress::CancelToken;
use crate::text;
use crate::units::format_count;

/// Écart de date toléré, en secondes.
pub const DATE_TOLERANCE_SECS: i64 = 2;
/// Profondeur maximale explorée (garde-fou contre des arbres anormalement profonds) ; au-delà,
/// le dossier est signalé « non comparé ».
pub const MAX_DEPTH: usize = 512;
/// Taille des blocs lus pour comparer deux fichiers.
const CHUNK: usize = 1 << 20;

/// Type d'écart entre la source et la copie.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Mismatch {
    Missing,
    Link,
    Extra,
    Size,
    Date,
    Content,
    Unreadable,
    TooDeep,
    Case,
    Unicode,
    /// Fichier en ligne uniquement, dont le contenu n'a pas été comparé.
    Online,
}

impl Mismatch {
    /// [`Mismatch::Online`] à part : il ne s'affiche que s'il y en a.
    pub const ALL: [Mismatch; 10] = [
        Mismatch::Missing,
        Mismatch::Link,
        Mismatch::Size,
        Mismatch::Content,
        Mismatch::Unreadable,
        Mismatch::TooDeep,
        Mismatch::Date,
        Mismatch::Case,
        Mismatch::Unicode,
        Mismatch::Extra,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Mismatch::Missing => text::CHECK_MISSING.get(),
            Mismatch::Link => text::CHECK_LINK.get(),
            Mismatch::Extra => text::CHECK_EXTRA.get(),
            Mismatch::Size => text::CHECK_SIZE.get(),
            Mismatch::Date => text::CHECK_DATE.get(),
            Mismatch::Content => text::CHECK_CONTENT.get(),
            Mismatch::Unreadable => text::CHECK_UNREADABLE.get(),
            Mismatch::TooDeep => text::CHECK_TOO_DEEP.get(),
            Mismatch::Case => text::CHECK_CASE.get(),
            Mismatch::Unicode => text::CHECK_UNICODE.get(),
            Mismatch::Online => text::CHECK_ONLINE.get(),
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            Mismatch::Missing => text::CHECK_MISSING_HINT.get(),
            Mismatch::Link => text::CHECK_LINK_HINT.get(),
            Mismatch::Extra => text::CHECK_EXTRA_HINT.get(),
            Mismatch::Size => text::CHECK_SIZE_HINT.get(),
            Mismatch::Date => text::CHECK_DATE_HINT.get(),
            Mismatch::Content => text::CHECK_CONTENT_HINT.get(),
            Mismatch::Unreadable => text::CHECK_UNREADABLE_HINT.get(),
            Mismatch::TooDeep => text::CHECK_TOO_DEEP_HINT.get(),
            Mismatch::Case => text::CHECK_CASE_HINT.get(),
            Mismatch::Unicode => text::CHECK_UNICODE_HINT.get(),
            Mismatch::Online => text::CHECK_ONLINE_HINT.get(),
        }
    }
}

/// Un côté d'un élément : taille logique, date, fichiers contenus (1 pour un fichier).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Side {
    pub size: u64,
    pub modified: Option<i64>,
    pub files: u64,
    /// Fichier en ligne uniquement : le lire le téléchargerait.
    pub online: bool,
}

/// Élément en écart, désigné par son chemin relatif aux deux racines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub path: PathBuf,
    /// Chemin dans la copie, quand il s'écrit autrement (casse, forme Unicode).
    pub copy_path: Option<PathBuf>,
    pub is_dir: bool,
    pub source: Option<Side>,
    pub copy: Option<Side>,
}

/// Résultat de la vérification.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CopyCheck {
    pub missing: Vec<Entry>,
    /// Liens de la copie à la place d'un vrai élément, ou dont la cible diffère.
    pub links: Vec<Entry>,
    pub extra: Vec<Entry>,
    pub size: Vec<Entry>,
    pub date: Vec<Entry>,
    pub content: Vec<Entry>,
    pub unreadable: Vec<Entry>,
    /// Dossiers au-delà de la profondeur maximale, dont le contenu n'est pas comparé.
    pub too_deep: Vec<Entry>,
    /// Éléments retrouvés sous un nom écrit autrement (casse).
    pub case: Vec<Entry>,
    /// Éléments retrouvés sous un nom de forme Unicode différente (NFC et NFD).
    pub unicode: Vec<Entry>,
    /// Fichiers en ligne uniquement, d'un côté au moins : leur taille et leur date sont
    /// comparées, pas leur contenu, qui était demandé.
    pub online: Vec<Entry>,
    pub refused: Option<Refusal>,
    /// Fichiers présents des deux côtés.
    pub compared: u64,
    /// Le contenu des fichiers de même taille et de même date a été relu et comparé.
    pub content_checked: bool,
}

/// Réponse de la vérification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Complete,
    /// Aucun écart, mais le contenu demandé n'a pas été comparé partout.
    Partial,
    Incomplete,
}

/// Fichiers en ligne uniquement (OneDrive…) à télécharger pour comparer leur contenu.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Online {
    pub files: u64,
    /// Octets à télécharger de chaque côté.
    pub source: u64,
    pub copy: u64,
}

impl Online {
    /// Ceux de l'analyse d'origine, avant de connaître la copie.
    pub fn in_source(tree: &Tree) -> Online {
        let mut online = Online::default();
        for (id, node) in tree.iter() {
            let counted = !node.is_dir() && node.flags.contains(NodeFlags::CLOUD);
            if counted && tree.is_attached(id) {
                online.files += 1;
                online.source += node.logical;
            }
        }
        online
    }

    pub fn among<'a>(entries: impl IntoIterator<Item = &'a Entry>) -> Online {
        let mut online = Online::default();
        for entry in entries {
            online.add(entry);
        }
        online
    }

    fn add(&mut self, entry: &Entry) {
        let size = |side: Option<Side>| side.filter(|s| s.online).map_or(0, |s| s.size);
        if entry.is_online() {
            self.files += 1;
            self.source = self.source.saturating_add(size(entry.source));
            self.copy = self.copy.saturating_add(size(entry.copy));
        }
    }

    pub fn bytes(&self) -> u64 {
        self.source.saturating_add(self.copy)
    }

    /// Place libre, si elle ne suffit pas pour tout télécharger. Appeler hors du thread de
    /// l'interface : un lecteur réseau déconnecté peut faire attendre.
    pub fn too_little_space(&self, source: &Path, copy: Option<&Path>) -> Option<u64> {
        let free = |path: &Path| platform::space_of_path(path).map(|space| space.free);
        let volume = |path: &Path| {
            let meta = std::fs::metadata(path).ok()?;
            platform::dir_id(path, &meta).map(|id| id.volume)
        };
        let copy_volume = copy.and_then(volume);
        let distinct = matches!((volume(source), copy_volume), (Some(a), Some(b)) if a != b);
        // Même volume, ou volume inconnu : les deux téléchargements s'ajoutent.
        let needs = if distinct {
            (self.source, self.copy)
        } else {
            (self.bytes(), self.bytes())
        };
        [(free(source), needs.0), (copy.and_then(free), needs.1)]
            .into_iter()
            .filter_map(|(free, needed)| free.filter(|&free| free < needed))
            .min()
    }
}

/// Pourquoi rien n'a été téléchargé malgré l'accord.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// Plus à télécharger que la taille acceptée.
    Larger,
    /// Place libre insuffisante.
    Space(u64),
}

impl Entry {
    pub fn is_online(&self) -> bool {
        [self.source, self.copy]
            .into_iter()
            .flatten()
            .any(|side| side.online)
    }
}

impl CopyCheck {
    pub fn items(&self, kind: Mismatch) -> &[Entry] {
        match kind {
            Mismatch::Missing => &self.missing,
            Mismatch::Link => &self.links,
            Mismatch::Extra => &self.extra,
            Mismatch::Size => &self.size,
            Mismatch::Date => &self.date,
            Mismatch::Content => &self.content,
            Mismatch::Unreadable => &self.unreadable,
            Mismatch::TooDeep => &self.too_deep,
            Mismatch::Case => &self.case,
            Mismatch::Unicode => &self.unicode,
            Mismatch::Online => &self.online,
        }
    }

    /// Rien ne manque ni ne diffère (fichiers en plus et dates mises à part).
    pub fn is_complete(&self) -> bool {
        [
            Mismatch::Missing,
            Mismatch::Link,
            Mismatch::Size,
            Mismatch::Content,
            Mismatch::Unreadable,
            Mismatch::TooDeep,
        ]
        .into_iter()
        .all(|kind| self.items(kind).is_empty())
    }

    pub fn is_identical(&self) -> bool {
        self.kinds().all(|kind| self.items(kind).is_empty())
    }

    /// Types d'écart à montrer.
    pub fn kinds(&self) -> impl Iterator<Item = Mismatch> + use<> {
        let online = !self.online.is_empty();
        Mismatch::ALL.into_iter().flat_map(move |kind| {
            let next = (online && kind == Mismatch::TooDeep).then_some(Mismatch::Online);
            std::iter::once(kind).chain(next)
        })
    }

    pub fn verdict(&self) -> Verdict {
        if !self.is_complete() {
            Verdict::Incomplete
        } else if self.online.is_empty() {
            Verdict::Complete
        } else {
            Verdict::Partial
        }
    }

    /// Réponse et ce qui a été comparé, en une ligne.
    pub fn title(&self) -> String {
        let answer = match self.verdict() {
            Verdict::Complete => text::GUI_CHECK_COMPLETE.get(),
            Verdict::Partial => {
                let read = self.compared.saturating_sub(self.online.len() as u64);
                return text::plural(read, &text::GUI_CHECK_PARTIAL_ONE, &text::GUI_CHECK_PARTIAL)
                    .replace("{read}", &format_count(read))
                    .replace("{all}", &format_count(self.compared));
            }
            Verdict::Incomplete => text::GUI_CHECK_INCOMPLETE.get(),
        };
        let method = if !self.content_checked {
            text::GUI_CHECK_BY_SIZE_DATE.get()
        } else if self.online.is_empty() {
            text::GUI_CHECK_BY_CONTENT.get()
        } else {
            text::GUI_CHECK_BY_CONTENT_PARTLY.get()
        };
        let compared = text::plural(
            self.compared,
            &text::GUI_CHECK_COMPARED_ONE,
            &text::GUI_CHECK_COMPARED,
        );
        format!(
            "{answer} · {} {compared} · {method}",
            format_count(self.compared)
        )
    }

    /// Explication d'un type d'écart ; pour la date, selon ce que l'on sait du contenu.
    pub fn hint(&self, kind: Mismatch) -> &'static str {
        match kind {
            Mismatch::Date if !self.content_checked => kind.hint(),
            Mismatch::Date if !self.online.is_empty() && self.date.iter().any(Entry::is_online) => {
                text::CHECK_DATE_ONLINE_HINT.get()
            }
            Mismatch::Date => text::CHECK_DATE_SAME_HINT.get(),
            _ => kind.hint(),
        }
    }

    /// Phrase sur les fichiers en ligne dont le contenu n'a pas été comparé.
    pub fn online_note(&self) -> Option<String> {
        let count = self.online.len() as u64;
        (count > 0).then(|| {
            text::plural(
                count,
                &text::CHECK_ONLINE_NOTE_ONE,
                &text::CHECK_ONLINE_NOTE,
            )
            .replace("{}", &format_count(count))
        })
    }
}

/// Confronte `source` et `copy` d'après leurs analyses, sans lire les fichiers. Rend aussi
/// les fichiers de même taille et de même date, à relire avec [`compare_contents`] si le
/// contenu doit être vérifié.
pub fn check(source: &Tree, copy: &Tree) -> (CopyCheck, Vec<Entry>) {
    let mut walk = Walk {
        source,
        copy,
        check: CopyCheck::default(),
        same: Vec::new(),
        pending: Vec::new(),
    };
    let same_dir = match (
        std::fs::canonicalize(source.root_path()),
        std::fs::canonicalize(copy.root_path()),
    ) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    };
    if same_dir {
        let entry = walk.entry(PathBuf::new(), None, Some(NodeId::ROOT), Some(NodeId::ROOT));
        walk.check.links.push(entry);
    } else {
        let root = Paths {
            source: PathBuf::new(),
            copy: PathBuf::new(),
        };
        walk.pending.push((NodeId::ROOT, NodeId::ROOT, root, 0));
        while let Some((s, c, at, depth)) = walk.pending.pop() {
            walk.dir(s, c, at, depth);
        }
    }
    (walk.check, walk.same)
}

/// Clé d'appariement d'un nom : sans la casse, lettres accentuées décomposées (NFC et
/// NFD donnent la même clé).
fn name_key(name: &OsStr) -> String {
    nfd(&name.to_string_lossy().to_lowercase())
}

fn is_link(node: &Node) -> bool {
    node.flags.contains(NodeFlags::LINK)
}

/// Chemin relatif d'un élément de chaque côté (ils diffèrent par la casse ou la forme
/// Unicode d'un nom).
struct Paths {
    source: PathBuf,
    copy: PathBuf,
}

impl Paths {
    fn join(&self, source: &OsStr, copy: &OsStr) -> Paths {
        Paths {
            source: self.source.join(source),
            copy: self.copy.join(copy),
        }
    }
}

struct Walk<'a> {
    source: &'a Tree,
    copy: &'a Tree,
    check: CopyCheck,
    same: Vec<Entry>,
    /// Paires de dossiers à parcourir (pile explicite : pas de récursion, quelle que soit
    /// la profondeur).
    pending: Vec<(NodeId, NodeId, Paths, usize)>,
}

fn side(tree: &Tree, id: NodeId) -> Side {
    let node = tree.get(id);
    Side {
        size: node.logical,
        modified: node.modified_secs(),
        files: if node.is_dir() {
            u64::from(node.files)
        } else {
            1
        },
        online: !node.is_dir() && node.flags.contains(NodeFlags::CLOUD),
    }
}

impl Walk<'_> {
    fn entry(
        &self,
        path: PathBuf,
        copy_path: Option<PathBuf>,
        source: Option<NodeId>,
        copy: Option<NodeId>,
    ) -> Entry {
        let is_dir = source
            .map(|id| self.source.get(id))
            .or_else(|| copy.map(|id| self.copy.get(id)))
            .is_some_and(|node| node.is_dir());
        Entry {
            copy_path: copy_path.filter(|c| *c != path),
            path,
            is_dir,
            source: source.map(|id| side(self.source, id)),
            copy: copy.map(|id| side(self.copy, id)),
        }
    }

    /// Entrée d'un élément présent des deux côtés.
    fn pair(&self, at: &Paths, source: NodeId, copy: NodeId) -> Entry {
        self.entry(
            at.source.clone(),
            Some(at.copy.clone()),
            Some(source),
            Some(copy),
        )
    }

    fn dir(&mut self, source: NodeId, copy: NodeId, at: Paths, depth: usize) {
        if self.source.get(source).flags.contains(NodeFlags::ERROR)
            || self.copy.get(copy).flags.contains(NodeFlags::ERROR)
        {
            let entry = self.pair(&at, source, copy);
            self.check.unreadable.push(entry);
        }
        if depth >= MAX_DEPTH {
            let entry = self.pair(&at, source, copy);
            self.check.too_deep.push(entry);
            return;
        }
        let mut exact: HashMap<OsString, NodeId> = HashMap::new();
        let mut folded: HashMap<String, Vec<NodeId>> = HashMap::new();
        for id in self.copy.children(copy) {
            let name = self.copy.get(id).name();
            exact.insert(name.to_os_string(), id);
            folded.entry(name_key(name)).or_default().push(id);
        }
        // Un nom de la copie identique à celui d'un élément de la source revient à cet
        // élément : l'appariement sans la casse ne le lui prend pas.
        let source_names: HashSet<&OsStr> = self
            .source
            .children(source)
            .map(|id| self.source.get(id).name())
            .collect();
        let mut matched: HashSet<NodeId> = HashSet::new();
        let mut pairs = Vec::new();
        for id in self.source.children(source) {
            let name = self.source.get(id).name();
            let found = exact.get(name).copied().or_else(|| {
                folded.get(&name_key(name))?.iter().copied().find(|&c| {
                    !matched.contains(&c) && !source_names.contains(self.copy.get(c).name())
                })
            });
            match found {
                Some(other) if !matched.contains(&other) => {
                    matched.insert(other);
                    pairs.push((id, other));
                }
                _ => {
                    let entry = self.entry(at.source.join(name), None, Some(id), None);
                    self.check.missing.push(entry);
                }
            }
        }
        for id in self.copy.children(copy) {
            if !matched.contains(&id) {
                let path = at.copy.join(self.copy.get(id).name());
                let entry = self.entry(path, None, None, Some(id));
                self.check.extra.push(entry);
            }
        }
        for (s, c) in pairs {
            let (sn, cn) = (self.source.get(s), self.copy.get(c));
            let child = at.join(sn.name(), cn.name());
            if sn.name() != cn.name() {
                let (a, b) = (sn.name().to_string_lossy(), cn.name().to_string_lossy());
                if nfd(&a) != nfd(&b) {
                    let entry = self.pair(&child, s, c);
                    self.check.case.push(entry);
                }
                if a.to_lowercase() != b.to_lowercase() {
                    let entry = self.pair(&child, s, c);
                    self.check.unicode.push(entry);
                }
            }
            match (is_link(sn), is_link(cn)) {
                (_, true) => {
                    let faithful = is_link(sn) && self.same_target(s, c);
                    if !faithful {
                        let entry = self.pair(&child, s, c);
                        self.check.links.push(entry);
                    }
                    continue;
                }
                (true, false) if !(sn.is_dir() && cn.is_dir()) => continue,
                _ => {}
            }
            match (sn.is_dir(), cn.is_dir()) {
                (true, true) => self.pending.push((s, c, child, depth + 1)),
                (false, false) => self.file(s, c, &child),
                _ => {
                    let missing = self.entry(child.source, None, Some(s), None);
                    let extra = self.entry(child.copy, None, None, Some(c));
                    self.check.missing.push(missing);
                    self.check.extra.push(extra);
                }
            }
        }
    }

    /// Les deux liens désignent-ils la même cible (lue sans la suivre) ?
    fn same_target(&self, source: NodeId, copy: NodeId) -> bool {
        match (
            std::fs::read_link(self.source.path(source)),
            std::fs::read_link(self.copy.path(copy)),
        ) {
            (Ok(a), Ok(b)) => a == b,
            _ => false,
        }
    }

    fn file(&mut self, source: NodeId, copy: NodeId, at: &Paths) {
        self.check.compared += 1;
        let (s, c) = (side(self.source, source), side(self.copy, copy));
        let date_differs = match (s.modified, c.modified) {
            (Some(a), Some(b)) => (a - b).abs() > DATE_TOLERANCE_SECS,
            _ => false,
        };
        let entry = self.pair(at, source, copy);
        if s.size != c.size {
            self.check.size.push(entry);
        } else if date_differs {
            self.check.date.push(entry);
        } else {
            self.same.push(entry);
        }
    }
}

/// Fichiers à relire pour vérifier le contenu : ceux de même taille et de même date
/// (`same`), et ceux de même taille mais de date différente.
pub fn content_candidates(check: &CopyCheck, same: &[Entry]) -> usize {
    same.len() + check.date.len()
}

/// Relit, sous `source_root` et `copy_root`, les fichiers `same` et ceux de date
/// différente (voir [`content_candidates`]), et range dans `check` ceux dont le contenu
/// diffère (un fichier de date différente passe alors dans « contenu différent ») ou qui
/// sont illisibles. Lire un fichier en ligne uniquement le télécharge : aucun ne l'est sans
/// `agreed`, les octets acceptés, ni si le total à cet instant dépasse cet accord ou la place
/// libre. `done` compte les fichiers traités. Arrêt possible par `cancel`.
pub fn compare_contents(
    check: &mut CopyCheck,
    same: &[Entry],
    source_root: &Path,
    copy_root: &Path,
    agreed: Option<u64>,
    cancel: &CancelToken,
    done: &AtomicU64,
) {
    let reader = Reader {
        source_root,
        copy_root,
        online_now: &online_now,
    };
    reader.compare(check, same, agreed, cancel, done);
}

/// Taille du fichier s'il est en ligne uniquement à cet instant. Un lien est suivi, comme à la
/// lecture.
fn online_now(path: &Path) -> io::Result<Option<u64>> {
    let mut meta = std::fs::symlink_metadata(path)?;
    if meta.file_type().is_symlink() {
        meta = std::fs::metadata(path)?;
    }
    Ok(platform::online_only(&meta).then_some(meta.len()))
}

struct Reader<'a> {
    source_root: &'a Path,
    copy_root: &'a Path,
    online_now: &'a dyn Fn(&Path) -> io::Result<Option<u64>>,
}

impl Reader<'_> {
    fn paths(&self, entry: &Entry) -> (PathBuf, PathBuf) {
        let copy = entry.copy_path.as_ref().unwrap_or(&entry.path);
        (
            self.source_root.join(&entry.path),
            self.copy_root.join(copy),
        )
    }

    /// `entry` à cet instant : un fichier a pu passer en ligne depuis l'analyse.
    fn current(&self, entry: &Entry) -> io::Result<Entry> {
        let (source, copy) = self.paths(entry);
        let mut entry = entry.clone();
        for (side, path) in [(&mut entry.source, source), (&mut entry.copy, copy)] {
            if let (Some(side), Some(size)) = (side, (self.online_now)(&path)?) {
                side.online = true;
                side.size = size;
            }
        }
        Ok(entry)
    }

    fn too_little_space(&self, online: Online) -> Option<u64> {
        online.too_little_space(self.source_root, Some(self.copy_root))
    }

    /// Le téléchargement de tous les fichiers en ligne est-il refusé ?
    fn refusal<'a>(
        &self,
        entries: impl Iterator<Item = &'a Entry>,
        agreed: u64,
        cancel: &CancelToken,
    ) -> Option<Refusal> {
        let mut online = Online::default();
        for entry in entries.take_while(|_| !cancel.is_cancelled()) {
            // Illisible : signalé à la lecture.
            if let Ok(entry) = self.current(entry) {
                online.add(&entry);
            }
        }
        if online.bytes() > agreed {
            return Some(Refusal::Larger);
        }
        (online.files > 0)
            .then(|| self.too_little_space(online).map(Refusal::Space))
            .flatten()
    }

    fn compare(
        &self,
        check: &mut CopyCheck,
        same: &[Entry],
        agreed: Option<u64>,
        cancel: &CancelToken,
        done: &AtomicU64,
    ) {
        let dated = std::mem::take(&mut check.date);
        check.refused =
            agreed.and_then(|agreed| self.refusal(same.iter().chain(&dated), agreed, cancel));
        let mut left = agreed.filter(|_| check.refused.is_none());
        for (entry, was_dated) in same
            .iter()
            .map(|e| (e, false))
            .chain(dated.iter().map(|e| (e, true)))
        {
            if cancel.is_cancelled() {
                if was_dated {
                    check.date.push(entry.clone());
                }
                continue;
            }
            done.fetch_add(1, Ordering::Relaxed);
            // État inconnu : ni lu, ni annoncé identique.
            let Ok(mut entry) = self.current(entry) else {
                check.unreadable.push(entry.clone());
                continue;
            };
            if entry.is_online() {
                let online = Online::among([&entry]);
                left = match left.and_then(|left| left.checked_sub(online.bytes())) {
                    Some(rest) if self.too_little_space(online).is_none() => Some(rest),
                    _ => {
                        if was_dated {
                            check.date.push(entry.clone());
                        }
                        check.online.push(entry);
                        continue;
                    }
                };
            }
            let (source, copy) = self.paths(&entry);
            match same_content(&source, &copy, cancel) {
                Ok(Some(false)) => check.content.push(entry),
                Err(_) => check.unreadable.push(entry),
                Ok(_) if was_dated => {
                    for side in [&mut entry.source, &mut entry.copy].into_iter().flatten() {
                        side.online = false;
                    }
                    check.date.push(entry);
                }
                Ok(_) => {}
            }
        }
        check.content_checked = !cancel.is_cancelled();
    }
}

/// Les deux fichiers ont-ils le même contenu ? `None` si `cancel` a arrêté la lecture.
pub(crate) fn same_content(a: &Path, b: &Path, cancel: &CancelToken) -> io::Result<Option<bool>> {
    let (mut fa, mut fb) = (File::open(a)?, File::open(b)?);
    let (mut ba, mut bb) = (vec![0u8; CHUNK], vec![0u8; CHUNK]);
    loop {
        if cancel.is_cancelled() {
            return Ok(None);
        }
        let na = read_full(&mut fa, &mut ba)?;
        let nb = read_full(&mut fb, &mut bb)?;
        if na != nb || ba[..na] != bb[..nb] {
            return Ok(Some(false));
        }
        if na == 0 {
            return Ok(Some(true));
        }
    }
}

/// Remplit `buf` autant que possible (moins seulement en fin de fichier).
fn read_full(file: &mut File, buf: &mut [u8]) -> io::Result<usize> {
    let mut filled = 0;
    while filled < buf.len() {
        match file.read(&mut buf[filled..]) {
            Ok(0) => break,
            Ok(n) => filled += n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(filled)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Progress, ScanOptions, scan};
    use std::fs;

    fn tree(dir: &Path) -> Tree {
        scan(
            dir,
            &ScanOptions::default(),
            &CancelToken::default(),
            &Progress::default(),
        )
        .expect("analyse")
        .tree
    }

    fn set_time(path: &Path, secs: u64) {
        let time = std::time::UNIX_EPOCH + std::time::Duration::from_secs(secs);
        File::options()
            .write(true)
            .open(path)
            .and_then(|f| f.set_modified(time))
            .expect("date");
    }

    fn paths(entries: &[Entry]) -> Vec<String> {
        let mut out: Vec<String> = entries
            .iter()
            .map(|e| e.path.to_string_lossy().replace('\\', "/"))
            .collect();
        out.sort();
        out
    }

    /// Un lien de la source recopié en vrai dossier, ou en lien vers la même cible, est
    /// une copie fidèle.
    #[cfg(unix)]
    #[test]
    fn faithful_links_are_accepted() {
        let base = std::env::temp_dir().join(format!("scandisk-copylinks-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let (src, dst, target) = (base.join("source"), base.join("copie"), base.join("cible"));
        for dir in [&src, &dst, &target] {
            fs::create_dir_all(dir).expect("création");
        }
        fs::write(target.join("musique.mp3"), vec![1u8; 300]).expect("écriture");
        std::os::unix::fs::symlink(&target, src.join("Ma musique")).expect("lien");
        fs::create_dir_all(dst.join("Ma musique")).expect("création");
        fs::write(dst.join("Ma musique/musique.mp3"), vec![1u8; 300]).expect("écriture");
        std::os::unix::fs::symlink(&target, src.join("raccourci")).expect("lien");
        std::os::unix::fs::symlink(&target, dst.join("raccourci")).expect("lien");
        std::os::unix::fs::symlink("nulle-part", src.join("casse")).expect("lien");
        std::os::unix::fs::symlink("nulle-part", dst.join("casse")).expect("lien");

        let (result, _) = check(&tree(&src), &tree(&dst));
        assert!(result.missing.is_empty(), "{:?}", paths(&result.missing));
        assert!(result.extra.is_empty(), "{:?}", paths(&result.extra));
        assert!(result.is_identical(), "{result:?}");
        assert_eq!(result.compared, 0);
        let _ = fs::remove_dir_all(&base);
    }

    /// Aucun faux « complet » : un lien de la copie qui remplace un vrai élément, un lien
    /// cassé, un lien vers une autre cible, ou une copie qui est la source elle-même.
    #[cfg(unix)]
    #[test]
    fn links_in_place_of_data_are_reported() {
        use std::os::unix::fs::symlink;
        let base = std::env::temp_dir().join(format!("scandisk-copyfake-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let (src, dst) = (base.join("source"), base.join("copie"));
        fs::create_dir_all(src.join("docs")).expect("création");
        fs::create_dir_all(&dst).expect("création");
        fs::write(src.join("docs/contrat.pdf"), vec![1u8; 500]).expect("écriture");
        fs::write(src.join("photo.jpg"), vec![2u8; 300]).expect("écriture");
        fs::write(src.join("notes.txt"), b"notes").expect("écriture");
        symlink(src.join("docs"), dst.join("docs")).expect("lien");
        symlink(base.join("absent.jpg"), dst.join("photo.jpg")).expect("lien");
        fs::write(dst.join("notes.txt"), b"notes").expect("écriture");
        symlink(src.join("docs"), src.join("raccourci")).expect("lien");
        symlink(&base, dst.join("raccourci")).expect("lien");

        let (result, _) = check(&tree(&src), &tree(&dst));
        assert_eq!(
            paths(&result.links),
            ["docs", "photo.jpg", "raccourci"],
            "jonction vers la source, lien cassé, autre cible"
        );
        assert!(!result.is_complete());
        assert!(result.missing.is_empty() && result.extra.is_empty());

        let follow = ScanOptions {
            follow_links: true,
            ..ScanOptions::default()
        };
        let followed = |dir: &Path| {
            scan(dir, &follow, &CancelToken::default(), &Progress::default())
                .expect("analyse")
                .tree
        };
        let (result, _) = check(&followed(&src), &followed(&dst));
        assert!(
            paths(&result.links).contains(&"docs".to_string()),
            "même en suivant les liens"
        );
        assert!(!result.is_complete());

        let alias = base.join("alias");
        symlink(&src, &alias).expect("lien");
        let (result, _) = check(&tree(&src), &tree(&alias));
        assert_eq!(paths(&result.links), [""], "la copie est la source");
        assert!(!result.is_complete());
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn composed_and_decomposed_names_are_the_same_element() {
        let base = std::env::temp_dir().join(format!("scandisk-copynfd-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let (src, dst) = (base.join("source"), base.join("copie"));
        fs::create_dir_all(src.join("Été")).expect("création");
        fs::create_dir_all(dst.join("E\u{301}te\u{301}")).expect("création");
        for (root, dir) in [(&src, "Été"), (&dst, "E\u{301}te\u{301}")] {
            fs::write(root.join(dir).join("Noël.txt"), b"noel").expect("écriture");
            fs::write(root.join("a.txt"), b"a").expect("écriture");
        }
        fs::write(src.join("CAFÉ.txt"), b"cafe").expect("écriture");
        fs::write(dst.join("cafe\u{301}.txt"), b"cafe").expect("écriture");

        let (mut result, same) = check(&tree(&src), &tree(&dst));
        assert!(result.missing.is_empty(), "{:?}", paths(&result.missing));
        assert!(result.extra.is_empty(), "{:?}", paths(&result.extra));
        assert_eq!(paths(&result.unicode), ["CAFÉ.txt", "Été"]);
        assert_eq!(paths(&result.case), ["CAFÉ.txt"], "casse et forme");
        assert!(result.is_complete());
        assert_eq!(result.compared, 3);
        compare_contents(
            &mut result,
            &same,
            &src,
            &dst,
            None,
            &CancelToken::default(),
            &AtomicU64::new(0),
        );
        assert!(result.unreadable.is_empty() && result.content.is_empty());
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn folders_beyond_the_maximum_depth_are_reported() {
        let base = std::env::temp_dir().join(format!("scandisk-copydeep-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let deep: PathBuf = std::iter::repeat_n("d", MAX_DEPTH + 3).collect();
        for root in [base.join("source"), base.join("copie")] {
            fs::create_dir_all(root.join(&deep)).expect("création");
        }
        fs::write(base.join("source").join(&deep).join("perdu.txt"), b"x").expect("écriture");
        let (result, _) = check(&tree(&base.join("source")), &tree(&base.join("copie")));
        let limit: PathBuf = std::iter::repeat_n("d", MAX_DEPTH).collect();
        assert_eq!(result.too_deep.len(), 1);
        assert_eq!(result.too_deep[0].path, limit);
        assert!(
            !result.is_complete(),
            "contenu non vérifié : pas de « complète »"
        );
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn a_copy_is_checked_against_its_source() {
        let base = std::env::temp_dir().join(format!("scandisk-copycheck-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let (src, dst) = (base.join("source"), base.join("copie"));
        for root in [&src, &dst] {
            fs::create_dir_all(root.join("Compta/2026")).expect("création");
            fs::write(root.join("Compta/2026/bilan.pdf"), vec![1u8; 4000]).expect("écriture");
            fs::write(root.join("pareil.txt"), b"identique").expect("écriture");
            fs::write(root.join("abime.bin"), b"AAAA").expect("écriture");
        }
        fs::create_dir_all(src.join("Photos/2024")).expect("création");
        fs::write(src.join("Photos/2024/a.jpg"), vec![2u8; 100]).expect("écriture");
        fs::write(src.join("Photos/b.jpg"), vec![2u8; 100]).expect("écriture");
        fs::write(src.join("devis.docx"), vec![3u8; 50]).expect("écriture");
        fs::write(dst.join("devis.docx"), vec![3u8; 40]).expect("écriture");
        fs::write(src.join("Notes.TXT"), b"notes").expect("écriture");
        fs::write(dst.join("notes.txt"), b"notes").expect("écriture");
        fs::write(dst.join("Thumbs.db"), b"x").expect("écriture");
        fs::write(dst.join("abime.bin"), b"AAAB").expect("écriture");
        fs::write(src.join("vieux.txt"), b"v").expect("écriture");
        fs::write(dst.join("vieux.txt"), b"v").expect("écriture");
        for root in [&src, &dst] {
            for name in [
                "Compta/2026/bilan.pdf",
                "pareil.txt",
                "abime.bin",
                "devis.docx",
                "Notes.TXT",
                "notes.txt",
            ] {
                if root.join(name).exists() {
                    set_time(&root.join(name), 1_700_000_000);
                }
            }
        }
        set_time(&src.join("vieux.txt"), 1_700_000_000);
        set_time(&dst.join("vieux.txt"), 1_700_000_001);
        set_time(&src.join("pareil.txt"), 1_700_000_000);

        let (mut result, same) = check(&tree(&src), &tree(&dst));
        assert_eq!(paths(&result.missing), ["Photos"], "dossier listé seul");
        assert_eq!(result.missing[0].source.map(|s| s.files), Some(2));
        assert_eq!(paths(&result.extra), ["Thumbs.db"]);
        assert_eq!(paths(&result.case), ["Notes.TXT"], "casse signalée");
        assert_eq!(
            result.case[0].copy_path.as_deref(),
            Some(Path::new("notes.txt"))
        );
        assert_eq!(paths(&result.size), ["devis.docx"]);
        assert!(result.date.is_empty(), "une seconde d'écart est tolérée");
        assert_eq!(result.compared, 6);
        assert!(!result.is_complete());
        assert_eq!(
            same.len(),
            5,
            "bilan, pareil, abime, notes (casse différente), vieux (1 s d'écart)"
        );

        set_time(&dst.join("vieux.txt"), 1_700_000_100);
        let (later, _) = check(&tree(&src), &tree(&dst));
        assert_eq!(paths(&later.date), ["vieux.txt"]);

        let done = AtomicU64::new(0);
        compare_contents(
            &mut result,
            &same,
            &src,
            &dst,
            None,
            &CancelToken::default(),
            &done,
        );
        assert_eq!(paths(&result.content), ["abime.bin"]);
        assert!(
            result.unreadable.is_empty(),
            "notes.txt relu sous son nom dans la copie : {:?}",
            paths(&result.unreadable)
        );
        assert_eq!(done.load(Ordering::Relaxed), 5);
        assert!(result.content_checked);

        set_time(&dst.join("abime.bin"), 1_700_000_100);
        let (mut dated, dated_same) = check(&tree(&src), &tree(&dst));
        assert_eq!(paths(&dated.date), ["abime.bin", "vieux.txt"]);
        assert_eq!(content_candidates(&dated, &dated_same), 5);
        compare_contents(
            &mut dated,
            &dated_same,
            &src,
            &dst,
            None,
            &CancelToken::default(),
            &AtomicU64::new(0),
        );
        assert_eq!(
            paths(&dated.date),
            ["vieux.txt"],
            "même contenu : reste un écart de date"
        );
        assert_eq!(paths(&dated.content), ["abime.bin"]);
        assert_ne!(dated.hint(Mismatch::Date), Mismatch::Date.hint());
        let _ = fs::remove_dir_all(&base);
    }

    /// Un fichier en ligne uniquement n'est lu que si toute la taille à télécharger est
    /// acceptée ; sinon la copie n'est jamais annoncée complète.
    #[test]
    fn online_files_are_read_only_when_the_download_is_agreed() {
        let base = std::env::temp_dir().join(format!("scandisk-online-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let (src, dst) = (base.join("source"), base.join("copie"));
        for (root, text) in [(&src, b"AAAA"), (&dst, b"AAAB")] {
            fs::create_dir_all(root).expect("création");
            fs::write(root.join("nuage.bin"), text).expect("écriture");
            fs::write(root.join("local.bin"), b"identique").expect("écriture");
            set_time(&root.join("nuage.bin"), 1_700_000_000);
            set_time(&root.join("local.bin"), 1_700_000_000);
        }
        let online_tree = |dir: &Path| {
            let mut tree = tree(dir);
            let id = tree
                .iter()
                .find(|(_, node)| node.logical == 4 && !node.is_dir())
                .map(|(id, _)| id)
                .expect("nuage.bin");
            tree.add_flags(id, NodeFlags::CLOUD);
            tree
        };
        let (source, copy) = (online_tree(&src), online_tree(&dst));
        let run = |agreed, missing: bool| {
            let (mut result, same) = check(&source, &copy);
            assert_eq!(Online::among(&same).bytes(), 8);
            if missing {
                result.missing.push(same[0].clone());
            }
            let cancel = CancelToken::default();
            let done = AtomicU64::new(0);
            compare_contents(&mut result, &same, &src, &dst, agreed, &cancel, &done);
            result
        };
        assert_eq!(Online::in_source(&source).source, 4);
        for agreed in [None, Some(4)] {
            let result = run(agreed, false);
            assert_eq!(paths(&result.online), ["nuage.bin"], "{agreed:?}");
            assert!(result.content.is_empty(), "pas lu : {agreed:?}");
            assert_eq!(result.verdict(), Verdict::Partial);
            assert!(result.title().contains('1') && result.title().contains('2'));
            assert!(!result.is_identical() && result.online_note().is_some());
            assert!(result.kinds().any(|kind| kind == Mismatch::Online));
            assert_eq!(Online::among(&result.online).bytes(), 8);
        }
        assert_eq!(run(None, true).verdict(), Verdict::Incomplete);
        let result = run(Some(8), false);
        assert_eq!(paths(&result.content), ["nuage.bin"], "lu et comparé");
        assert!(result.online.is_empty());
        assert_eq!(result.verdict(), Verdict::Incomplete);
        let _ = fs::remove_dir_all(&base);
    }

    /// L'accord porte sur ce qui est en ligne au moment de lire, pas à l'analyse.
    #[test]
    fn a_file_moved_online_after_the_scan_is_not_read_beyond_the_agreed_size() {
        let base = std::env::temp_dir().join(format!("scandisk-bascule-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let (src, dst) = (base.join("source"), base.join("copie"));
        for (root, text, date) in [(&src, "AAAA", 1_700_000_000), (&dst, "AAAB", 1_700_000_100)] {
            fs::create_dir_all(root).expect("création");
            fs::write(root.join("accepte.bin"), text).expect("écriture");
            fs::write(root.join("bascule.bin"), format!("{text}{text}")).expect("écriture");
            set_time(&root.join("accepte.bin"), 1_700_000_000);
            set_time(&root.join("bascule.bin"), date);
        }
        let (source, copy) = (tree(&src), tree(&dst));
        let run = |agreed, online: &[(&str, u64)]| {
            let online_now = |path: &Path| {
                let found = online.iter().find(|(name, _)| path == src.join(name));
                Ok(found.map(|&(_, size)| size))
            };
            let reader = Reader {
                source_root: &src,
                copy_root: &dst,
                online_now: &online_now,
            };
            let (mut result, same) = check(&source, &copy);
            assert_eq!(paths(&result.date), ["bascule.bin"]);
            let cancel = CancelToken::default();
            reader.compare(&mut result, &same, agreed, &cancel, &AtomicU64::new(0));
            result
        };
        let both = [("accepte.bin", 4), ("bascule.bin", 8)];
        let result = run(Some(4), &both);
        assert_eq!(result.refused, Some(Refusal::Larger));
        assert!(result.content.is_empty(), "rien n'est lu");
        assert_eq!(Online::among(&result.online).source, 12, "nouvelle demande");
        assert_eq!(
            result.hint(Mismatch::Date),
            text::CHECK_DATE_ONLINE_HINT.get(),
            "contenu non lu : pas annoncé identique"
        );
        let result = run(Some(12), &both);
        assert_eq!(result.refused, None);
        assert_eq!(paths(&result.content), ["accepte.bin", "bascule.bin"]);
        let huge = [("accepte.bin", u64::MAX / 2)];
        let result = run(Some(u64::MAX), &huge);
        assert!(matches!(result.refused, Some(Refusal::Space(_))));
        assert_eq!(paths(&result.online), ["accepte.bin"]);
        assert_eq!(run(None, &both).refused, None);

        let unknown = |_: &Path| Err(io::Error::other("inconnu"));
        let reader = Reader {
            source_root: &src,
            copy_root: &dst,
            online_now: &unknown,
        };
        let (mut result, same) = check(&source, &copy);
        let cancel = CancelToken::default();
        reader.compare(&mut result, &same, Some(100), &cancel, &AtomicU64::new(0));
        assert_eq!(result.unreadable.len(), 2, "état inconnu : pas lu");
        assert_eq!(result.verdict(), Verdict::Incomplete);
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn too_little_space_is_reported() {
        let here = std::env::temp_dir();
        let huge = Online {
            files: 1,
            source: u64::MAX / 2,
            copy: 0,
        };
        assert!(huge.too_little_space(&here, None).is_some());
        assert_eq!(Online::default().too_little_space(&here, Some(&here)), None);
        // Même volume : les deux côtés s'ajoutent.
        let total = platform::space_of_path(&here).expect("place").total;
        let half = Online {
            files: 2,
            source: total / 2 + 1,
            copy: total / 2 + 1,
        };
        assert!(half.too_little_space(&here, Some(&here)).is_some());
    }

    #[test]
    fn identical_copies_are_complete() {
        let base =
            std::env::temp_dir().join(format!("scandisk-copycheck-ok-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let (src, dst) = (base.join("a"), base.join("b"));
        for root in [&src, &dst] {
            fs::create_dir_all(root.join("x/y")).expect("création");
            fs::write(root.join("x/y/f.txt"), b"contenu").expect("écriture");
            set_time(&root.join("x/y/f.txt"), 1_600_000_000);
        }
        let (result, same) = check(&tree(&src), &tree(&dst));
        assert!(result.is_identical() && result.is_complete());
        assert_eq!((result.compared, same.len()), (1, 1));
        let _ = fs::remove_dir_all(&base);
    }
}
