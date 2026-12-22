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
use crate::progress::CancelToken;
use crate::text;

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
}

impl Mismatch {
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
        }
    }
}

/// Un côté d'un élément : taille logique, date, fichiers contenus (1 pour un fichier).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Side {
    pub size: u64,
    pub modified: Option<i64>,
    pub files: u64,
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
    /// Fichiers présents des deux côtés.
    pub compared: u64,
    /// Le contenu des fichiers de même taille et de même date a été relu et comparé.
    pub content_checked: bool,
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
        Mismatch::ALL
            .into_iter()
            .all(|kind| self.items(kind).is_empty())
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
/// sont illisibles. `done` compte les fichiers relus. Arrêt possible par `cancel`.
pub fn compare_contents(
    check: &mut CopyCheck,
    same: &[Entry],
    source_root: &Path,
    copy_root: &Path,
    cancel: &CancelToken,
    done: &AtomicU64,
) {
    let dated = std::mem::take(&mut check.date);
    for (entry, was_dated) in same
        .iter()
        .map(|e| (e, false))
        .chain(dated.iter().map(|e| (e, true)))
    {
        let outcome = if cancel.is_cancelled() {
            Ok(true)
        } else {
            let copy = entry.copy_path.as_ref().unwrap_or(&entry.path);
            same_content(
                &source_root.join(&entry.path),
                &copy_root.join(copy),
                cancel,
            )
            .map(|same| same.unwrap_or(true))
        };
        match outcome {
            Ok(false) => check.content.push(entry.clone()),
            Err(_) => check.unreadable.push(entry.clone()),
            Ok(true) if was_dated => check.date.push(entry.clone()),
            Ok(true) => {}
        }
        if !cancel.is_cancelled() {
            done.fetch_add(1, Ordering::Relaxed);
        }
    }
    check.content_checked = !cancel.is_cancelled();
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
            &CancelToken::default(),
            &AtomicU64::new(0),
        );
        assert_eq!(
            paths(&dated.date),
            ["vieux.txt"],
            "même contenu : reste un écart de date"
        );
        assert_eq!(paths(&dated.content), ["abime.bin"]);
        let _ = fs::remove_dir_all(&base);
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
