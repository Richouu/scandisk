//! Modèle de l'arbre scanné : une arène `Vec<Node>` indexée par `u32`.
//!
//! Chaque nœud ne stocke que son propre nom ; le chemin complet est reconstruit à la
//! demande en remontant les parents. Les enfants d'un dossier sont chaînés par
//! `first_child` / `next_sibling` et insérés en une seule fois (un lot par dossier lu).

use std::collections::HashMap;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use crate::platform::FileId;

/// Valeur sentinelle « pas de nœud » pour les liens de l'arène.
const NONE: u32 = u32::MAX;

/// Identifiant d'un nœud dans l'arène.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NodeId(u32);

impl NodeId {
    /// Racine de l'arbre (toujours le premier nœud de l'arène).
    pub const ROOT: NodeId = NodeId(0);

    pub fn index(self) -> usize {
        self.0 as usize
    }

    /// Identifiant situé `offset` places après celui-ci (enfants d'un même lot).
    pub(crate) fn offset(self, offset: usize) -> NodeId {
        // Les lots sont insérés par `push_children`, qui garantit que tous les indices
        // du lot tiennent dans un u32 : la conversion ne tronque jamais.
        NodeId(self.0 + offset as u32)
    }

    fn from_raw(raw: u32) -> Option<NodeId> {
        (raw != NONE).then_some(NodeId(raw))
    }
}

/// Indicateurs d'un nœud (champ de bits sur un octet).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct NodeFlags(u8);

impl NodeFlags {
    /// L'élément est un dossier (éventuellement atteint via un lien suivi).
    pub const DIR: NodeFlags = NodeFlags(1);
    /// Lien symbolique, jonction NTFS ou autre point d'analyse « substitut de nom ».
    pub const LINK: NodeFlags = NodeFlags(1 << 1);
    /// Erreur d'accès : contenu ou métadonnées illisibles.
    pub const ERROR: NodeFlags = NodeFlags(1 << 2);
    /// Point de montage (autre système de fichiers) : non parcouru par défaut.
    pub const MOUNT_POINT: NodeFlags = NodeFlags(1 << 3);
    /// Lien dur déjà compté ailleurs : affiché, mais exclu des totaux.
    pub const HARDLINK_DUP: NodeFlags = NodeFlags(1 << 4);
    /// Fichier « à la demande » (OneDrive…) dont le contenu n'est pas local.
    pub const CLOUD: NodeFlags = NodeFlags(1 << 5);
    /// Dossier volontairement ignoré (`/proc`, montage réseau, boucle de liens…).
    pub const SKIPPED: NodeFlags = NodeFlags(1 << 6);
    /// Contenu remplacé par une réanalyse ([`Tree::graft`]) : hors de l'arbre, même si son
    /// chemin se lit encore. Jamais enregistré.
    const REPLACED: NodeFlags = NodeFlags(1 << 7);

    pub const fn empty() -> NodeFlags {
        NodeFlags(0)
    }

    pub const fn contains(self, other: NodeFlags) -> bool {
        self.0 & other.0 == other.0
    }

    pub fn insert(&mut self, other: NodeFlags) {
        self.0 |= other.0;
    }

    pub const fn bits(self) -> u8 {
        self.0
    }

    /// Reconstruit des indicateurs lus dans un fichier (les bits inconnus sont ignorés).
    pub const fn from_bits(bits: u8) -> NodeFlags {
        NodeFlags(bits & 0x7f)
    }
}

impl std::ops::BitOr for NodeFlags {
    type Output = NodeFlags;
    fn bitor(self, rhs: NodeFlags) -> NodeFlags {
        NodeFlags(self.0 | rhs.0)
    }
}

/// Un élément de l'arborescence (fichier, dossier ou lien).
///
/// Pour un fichier, `logical`/`allocated` sont ses propres tailles. Pour un dossier, ce
/// sont les sommes de tout son contenu (hors doublons de liens durs) ; `files` et
/// `dirs` comptent les éléments de tout le sous-arbre.
#[derive(Debug, Clone)]
pub struct Node {
    name: Box<OsStr>,
    pub logical: u64,
    pub allocated: u64,
    /// Date de dernière modification, en secondes depuis l'époque Unix
    /// ([`Node::UNKNOWN_TIME`] si inconnue ; pas d'`Option` pour garder le nœud à 64 octets).
    pub modified: i64,
    parent: u32,
    first_child: u32,
    next_sibling: u32,
    pub files: u32,
    pub dirs: u32,
    pub flags: NodeFlags,
}

impl Node {
    /// Valeur de `modified` quand la date est inconnue.
    pub const UNKNOWN_TIME: i64 = i64::MIN;

    /// Date de modification, si connue.
    pub fn modified_secs(&self) -> Option<i64> {
        (self.modified != Node::UNKNOWN_TIME).then_some(self.modified)
    }

    /// Crée un nœud isolé (pas encore rattaché à l'arène).
    pub fn new(name: Box<OsStr>, flags: NodeFlags) -> Node {
        Node {
            name,
            logical: 0,
            allocated: 0,
            modified: Node::UNKNOWN_TIME,
            parent: NONE,
            first_child: NONE,
            next_sibling: NONE,
            files: 0,
            dirs: 0,
            flags,
        }
    }

    pub fn name(&self) -> &OsStr {
        &self.name
    }

    pub fn is_dir(&self) -> bool {
        self.flags.contains(NodeFlags::DIR)
    }

    pub fn parent(&self) -> Option<NodeId> {
        NodeId::from_raw(self.parent)
    }

    /// Vrai si les tailles de ce nœud entrent dans les totaux de ses parents.
    pub fn counts_toward_totals(&self) -> bool {
        !self.flags.contains(NodeFlags::HARDLINK_DUP)
    }
}

/// Contributions d'un lot d'enfants aux totaux de leurs ancêtres.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Totals {
    pub logical: u64,
    pub allocated: u64,
    pub files: u32,
    pub dirs: u32,
}

/// Arbre scanné, stocké en arène.
#[derive(Debug, Clone)]
pub struct Tree {
    root_path: PathBuf,
    nodes: Vec<Node>,
    /// Identité du dossier racine (lien résolu) au moment de l'analyse, pour vérifier
    /// avant d'agir que le chemin mène toujours au même dossier. Inconnue pour une
    /// analyse rouverte.
    root_id: Option<FileId>,
    /// Chemin réel de la racine (jonctions, liens symboliques et lecteurs substitués
    /// résolus) au moment de l'analyse : un élément système atteint par un détour est
    /// ainsi reconnu. Inconnu pour une analyse rouverte, ou si le système ne l'a pas donné.
    root_real: Option<PathBuf>,
}

impl Tree {
    /// Crée un arbre ne contenant que la racine. Le nom de la racine est son chemin complet.
    pub fn new(root_path: PathBuf, modified: Option<i64>) -> Tree {
        let mut root = Node::new(root_path.as_os_str().into(), NodeFlags::DIR);
        root.modified = modified.unwrap_or(Node::UNKNOWN_TIME);
        Tree {
            root_path,
            nodes: vec![root],
            root_id: None,
            root_real: None,
        }
    }

    /// Copie les données (tailles, compteurs, date, indicateurs) d'un nœud sur la racine
    /// (rechargement d'une analyse enregistrée).
    pub(crate) fn set_root_data(&mut self, data: &Node) {
        let root = &mut self.nodes[0];
        root.logical = data.logical;
        root.allocated = data.allocated;
        root.modified = data.modified;
        root.files = data.files;
        root.dirs = data.dirs;
        root.flags = data.flags;
    }

    /// Fixe la date de modification de la racine (scan rapide NTFS).
    pub(crate) fn set_root_modified(&mut self, modified: Option<i64>) {
        self.nodes[0].modified = modified.unwrap_or(Node::UNKNOWN_TIME);
    }

    pub fn root_path(&self) -> &Path {
        &self.root_path
    }

    /// Identité du dossier racine relevée à l'analyse (lien résolu), si connue.
    pub fn root_id(&self) -> Option<FileId> {
        self.root_id
    }

    pub(crate) fn set_root_id(&mut self, id: Option<FileId>) {
        self.root_id = id;
    }

    /// Chemin réel de la racine relevé à l'analyse, si connu.
    pub fn root_real(&self) -> Option<&Path> {
        self.root_real.as_deref()
    }

    pub fn set_root_real(&mut self, path: Option<PathBuf>) {
        self.root_real = path;
    }

    /// Chemin réel d'un nœud : celui de la racine, suivi des noms depuis la racine. Les
    /// dossiers sous la racine ne sont pas des liens, sauf ceux suivis, que
    /// [`Tree::under_link`] signale. `None` si le chemin réel de la racine est inconnu.
    pub fn real_path(&self, id: NodeId) -> Option<PathBuf> {
        let real = self.root_real.as_ref()?;
        let path = self.path(id);
        let relative = path.strip_prefix(&self.root_path).ok()?;
        Some(if relative.as_os_str().is_empty() {
            real.clone()
        } else {
            real.join(relative)
        })
    }

    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    /// Toujours faux : la racine existe dès la création.
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    pub fn root(&self) -> &Node {
        &self.nodes[0]
    }

    /// Accès à un nœud. Un `NodeId` ne provient que de cette arène et les nœuds ne sont
    /// jamais supprimés : l'indexation ne peut pas sortir des bornes.
    pub fn get(&self, id: NodeId) -> &Node {
        &self.nodes[id.index()]
    }

    pub(crate) fn get_mut(&mut self, id: NodeId) -> &mut Node {
        &mut self.nodes[id.index()]
    }

    /// Itère sur tous les nœuds de l'arène avec leur identifiant, **y compris les nœuds
    /// détachés** (voir [`Tree::detach`]) : utiliser [`Tree::descendants`] pour l'arbre vivant.
    pub fn iter(&self) -> impl Iterator<Item = (NodeId, &Node)> {
        // Le nombre de nœuds tient dans un u32 (garanti par `push_children`).
        self.nodes
            .iter()
            .enumerate()
            .map(|(i, n)| (NodeId(i as u32), n))
    }

    /// Itère sur les enfants directs d'un nœud (ordre d'insertion).
    pub fn children(&self, id: NodeId) -> Children<'_> {
        Children {
            tree: self,
            next: NodeId::from_raw(self.get(id).first_child),
        }
    }

    /// Reconstruit le chemin complet d'un nœud.
    pub fn path(&self, id: NodeId) -> PathBuf {
        let mut names = Vec::new();
        let mut current = id;
        while let Some(parent) = self.get(current).parent() {
            names.push(self.get(current).name());
            current = parent;
        }
        let mut path = self.root_path.clone();
        for name in names.iter().rev() {
            path.push(name);
        }
        path
    }

    /// Vrai si un dossier parent de `id` (sous la racine) est un lien suivi : son chemin
    /// passe par ce lien et désigne en réalité un élément situé hors de l'arbre analysé.
    pub fn under_link(&self, id: NodeId) -> bool {
        let mut current = self.get(id).parent();
        while let Some(parent) = current.filter(|&p| p != NodeId::ROOT) {
            if self.get(parent).flags.contains(NodeFlags::LINK) {
                return true;
            }
            current = self.get(parent).parent();
        }
        false
    }

    /// Profondeur d'un nœud (0 pour la racine).
    pub fn depth(&self, id: NodeId) -> usize {
        let mut depth = 0;
        let mut current = id;
        while let Some(parent) = self.get(current).parent() {
            depth += 1;
            current = parent;
        }
        depth
    }

    /// Copie de la branche `id` en arbre autonome : sa racine est `id` (chemin complet,
    /// tailles et compteurs inchangés), avec tout son contenu à toutes les profondeurs.
    /// Sert à exporter un seul dossier (par exemple `C:\Users`) avec les mêmes
    /// fonctions que l'analyse entière.
    pub fn subtree(&self, id: NodeId) -> Tree {
        let mut sub = Tree::new(self.path(id), None);
        sub.set_root_data(self.get(id));
        let mut queue = std::collections::VecDeque::from([(id, NodeId::ROOT)]);
        while let Some((old, new)) = queue.pop_front() {
            let old_children: Vec<NodeId> = self.children(old).collect();
            let copies: Vec<Node> = old_children
                .iter()
                .map(|&c| {
                    let mut node = self.get(c).clone();
                    node.first_child = NONE;
                    node
                })
                .collect();
            let Some(first) = sub.push_children(new, copies) else {
                continue;
            };
            for (offset, &child) in (0u32..).zip(&old_children) {
                if self.get(child).first_child != NONE {
                    queue.push_back((child, NodeId(first.0 + offset)));
                }
            }
        }
        sub
    }

    /// Rattache un lot d'enfants à `parent` (qui ne doit pas encore en avoir) et
    /// renvoie l'identifiant du premier. Retourne `None` si l'arène est pleine.
    pub(crate) fn push_children(&mut self, parent: NodeId, children: Vec<Node>) -> Option<NodeId> {
        let first = u32::try_from(self.nodes.len()).ok()?;
        let count = u32::try_from(children.len()).ok()?;
        let end = first.checked_add(count)?;
        if end == NONE || count == 0 {
            return None;
        }
        self.nodes.reserve(children.len());
        for (offset, mut child) in (0..count).zip(children) {
            let index = first + offset;
            child.parent = parent.0;
            child.next_sibling = if index + 1 < end { index + 1 } else { NONE };
            self.nodes.push(child);
        }
        self.get_mut(parent).first_child = first;
        Some(NodeId(first))
    }

    pub(crate) fn try_append_child(
        &mut self,
        parent: NodeId,
        previous: Option<NodeId>,
        mut child: Node,
    ) -> Result<NodeId, std::collections::TryReserveError> {
        self.nodes.try_reserve(1)?;
        let id = NodeId(self.nodes.len() as u32);
        child.parent = parent.0;
        self.nodes.push(child);
        if let Some(previous) = previous {
            self.get_mut(previous).next_sibling = id.0;
        } else {
            self.get_mut(parent).first_child = id.0;
        }
        Ok(id)
    }

    /// Ajoute `totals` au nœud `from` et à tous ses ancêtres (agrégation au fil de l'eau).
    pub(crate) fn add_to_ancestors(&mut self, from: NodeId, totals: Totals) {
        let mut current = Some(from);
        while let Some(id) = current {
            let node = self.get_mut(id);
            node.logical += totals.logical;
            node.allocated += totals.allocated;
            node.files += totals.files;
            node.dirs += totals.dirs;
            current = node.parent();
        }
    }

    /// Retire `totals` du nœud `from` et de tous ses ancêtres.
    fn sub_from_ancestors(&mut self, from: NodeId, totals: Totals) {
        let mut current = Some(from);
        while let Some(id) = current {
            let node = self.get_mut(id);
            node.logical = node.logical.saturating_sub(totals.logical);
            node.allocated = node.allocated.saturating_sub(totals.allocated);
            node.files = node.files.saturating_sub(totals.files);
            node.dirs = node.dirs.saturating_sub(totals.dirs);
            current = node.parent();
        }
    }

    /// Marque un nœud déjà inséré.
    /// Marque `id` comme illisible (sa dernière lecture a échoué), sans toucher à son
    /// contenu déjà connu.
    pub fn mark_unreadable(&mut self, id: NodeId) {
        self.add_flags(id, NodeFlags::ERROR);
    }

    pub(crate) fn add_flags(&mut self, id: NodeId, flags: NodeFlags) {
        self.get_mut(id).flags.insert(flags);
    }

    /// Ce qu'un nœud (et son contenu) apporte aux totaux de ses ancêtres.
    fn contribution(&self, id: NodeId) -> Totals {
        let node = self.get(id);
        if node.is_dir() {
            Totals {
                logical: node.logical,
                allocated: node.allocated,
                files: node.files,
                dirs: node.dirs + 1,
            }
        } else if node.counts_toward_totals() {
            Totals {
                logical: node.logical,
                allocated: node.allocated,
                files: 1,
                dirs: 0,
            }
        } else {
            Totals {
                files: 1,
                ..Totals::default()
            }
        }
    }

    /// Détache un nœud (et son sous-arbre) de l'arbre, par exemple après l'avoir envoyé
    /// à la corbeille, et retire sa contribution aux totaux de ses ancêtres.
    ///
    /// Les nœuds détachés restent dans l'arène (les `NodeId` déjà distribués restent
    /// valides) mais ne sont plus atteignables depuis la racine : les parcours doivent
    /// passer par [`Tree::descendants`] plutôt que [`Tree::iter`].
    /// Renvoie `false` pour la racine ou un nœud déjà détaché.
    pub fn detach(&mut self, id: NodeId) -> bool {
        let Some(parent) = self.get(id).parent() else {
            return false;
        };
        let next = self.get(id).next_sibling;
        if self.get(parent).first_child == id.0 {
            self.get_mut(parent).first_child = next;
        } else {
            let Some(prev) = self
                .children(parent)
                .find(|&c| self.get(c).next_sibling == id.0)
            else {
                return false;
            };
            self.get_mut(prev).next_sibling = next;
        }
        let totals = self.contribution(id);
        self.sub_from_ancestors(parent, totals);
        let node = self.get_mut(id);
        node.parent = NONE;
        node.next_sibling = NONE;
        true
    }

    /// Remplace le contenu du dossier `id` par celui de `sub` (résultat d'un nouveau
    /// scan de ce dossier) et corrige les totaux de tous ses ancêtres.
    ///
    /// L'ancien contenu est détaché (il reste dans l'arène, inaccessible). Renvoie
    /// `false` si `id` n'est pas un dossier ou si l'arène déborderait.
    pub fn graft(&mut self, id: NodeId, sub: Tree) -> bool {
        if !self.get(id).is_dir() {
            return false;
        }
        let Ok(base) = u32::try_from(self.nodes.len()) else {
            return false;
        };
        let added = sub.nodes.len().saturating_sub(1);
        let fits = u32::try_from(added)
            .ok()
            .and_then(|a| base.checked_add(a))
            .is_some_and(|end| end < NONE);
        if !fits {
            return false;
        }

        let old = {
            let n = self.get(id);
            Totals {
                logical: n.logical,
                allocated: n.allocated,
                files: n.files,
                dirs: n.dirs,
            }
        };
        let mut nodes = sub.nodes.into_iter();
        let Some(sub_root) = nodes.next() else {
            return false;
        };
        let new = Totals {
            logical: sub_root.logical,
            allocated: sub_root.allocated,
            files: sub_root.files,
            dirs: sub_root.dirs,
        };
        // Index dans `sub` (≥ 1) → index dans cette arène ; la racine de `sub` devient `id`.
        let remap = |raw: u32| -> u32 {
            match raw {
                NONE => NONE,
                0 => id.0,
                i => base + (i - 1),
            }
        };
        for mut node in nodes {
            node.parent = remap(node.parent);
            node.first_child = remap(node.first_child);
            node.next_sibling = remap(node.next_sibling);
            self.nodes.push(node);
        }

        let replaced: Vec<NodeId> = self.children(id).collect();
        for child in replaced {
            self.add_flags(child, NodeFlags::REPLACED);
        }
        self.sub_from_ancestors(id, old);
        self.add_to_ancestors(id, new);
        let node = self.get_mut(id);
        node.first_child = remap(sub_root.first_child);
        node.modified = sub_root.modified;
        node.flags = NodeFlags(
            (node.flags.0 & !NodeFlags::ERROR.0) | (sub_root.flags.0 & NodeFlags::ERROR.0),
        );
        true
    }

    /// Vrai si le nœud est encore atteignable depuis la racine (pas détaché par
    /// [`Tree::detach`] ou remplacé par [`Tree::graft`], lui ou un de ses ancêtres).
    pub fn is_attached(&self, id: NodeId) -> bool {
        let mut current = id;
        while let Some(parent) = self.get(current).parent() {
            if self.get(current).flags.contains(NodeFlags::REPLACED) {
                return false;
            }
            current = parent;
        }
        current == NodeId::ROOT
    }

    /// Identifiants actuels d'éléments relevés plus tôt : le même s'il est toujours dans
    /// l'arbre, celui qui a le même chemin si une réanalyse l'a remplacé, `None` s'il a
    /// disparu ou s'il a été retiré ([`Tree::detach`]).
    pub fn current_ids(&self, ids: &[NodeId]) -> Vec<Option<NodeId>> {
        let mut by_name: HashMap<NodeId, HashMap<&OsStr, NodeId>> = HashMap::new();
        let mut current_id = |id: NodeId| {
            if self.is_attached(id) {
                return Some(id);
            }
            let mut names = Vec::new();
            let mut current = id;
            while let Some(parent) = self.get(current).parent() {
                names.push(self.get(current).name());
                current = parent;
            }
            if current != NodeId::ROOT {
                return None;
            }
            names.iter().rev().try_fold(NodeId::ROOT, |dir, name| {
                by_name
                    .entry(dir)
                    .or_insert_with(|| {
                        self.children(dir)
                            .map(|child| (self.get(child).name(), child))
                            .collect()
                    })
                    .get(name)
                    .copied()
            })
        };
        ids.iter().map(|&id| current_id(id)).collect()
    }

    /// Parcours en profondeur de `id` et de tous ses descendants atteignables
    /// (ignore les nœuds détachés, contrairement à [`Tree::iter`]).
    pub fn descendants(&self, id: NodeId) -> Descendants<'_> {
        Descendants {
            tree: self,
            stack: vec![id],
        }
    }
}

/// Itérateur en profondeur sur un sous-arbre.
pub struct Descendants<'a> {
    tree: &'a Tree,
    stack: Vec<NodeId>,
}

impl Iterator for Descendants<'_> {
    type Item = NodeId;

    fn next(&mut self) -> Option<NodeId> {
        let id = self.stack.pop()?;
        self.stack.extend(self.tree.children(id));
        Some(id)
    }
}

/// Itérateur sur les enfants directs d'un nœud.
pub struct Children<'a> {
    tree: &'a Tree,
    next: Option<NodeId>,
}

impl Iterator for Children<'_> {
    type Item = NodeId;

    fn next(&mut self) -> Option<NodeId> {
        let id = self.next?;
        self.next = NodeId::from_raw(self.tree.get(id).next_sibling);
        Some(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(name: &str, size: u64) -> Node {
        let mut n = Node::new(OsStr::new(name).into(), NodeFlags::empty());
        n.logical = size;
        n.allocated = size;
        n
    }

    #[test]
    fn node_stays_small() {
        // Cible : < 150 octets par entrée, nom compris. La structure seule doit rester à 64.
        assert!(
            std::mem::size_of::<Node>() <= 64,
            "{}",
            std::mem::size_of::<Node>()
        );
    }

    #[test]
    fn children_and_paths() {
        let mut tree = Tree::new(PathBuf::from("/racine"), None);
        let first = tree
            .push_children(NodeId::ROOT, vec![file("a", 1), file("b", 2)])
            .unwrap();
        let kids: Vec<_> = tree.children(NodeId::ROOT).collect();
        assert_eq!(kids.len(), 2);
        assert_eq!(kids[0], first);
        assert_eq!(tree.path(kids[1]), PathBuf::from("/racine/b"));
        assert_eq!(tree.depth(kids[1]), 1);
        assert_eq!(tree.path(NodeId::ROOT), PathBuf::from("/racine"));
    }

    #[test]
    fn subtree_is_a_standalone_copy() {
        let (tree, d, _) = sample();
        let sub = tree.subtree(d);
        assert_eq!(sub.root_path(), Path::new("/r/d"));
        assert_eq!(sub.root().logical, 30);
        assert_eq!(sub.root().files, 2);
        let names: Vec<_> = sub
            .children(NodeId::ROOT)
            .map(|c| sub.get(c).name().to_owned())
            .collect();
        assert_eq!(names, ["x", "y"]);
        let y = sub.children(NodeId::ROOT).nth(1).expect("y");
        assert_eq!(sub.path(y), PathBuf::from("/r/d/y"));
        assert_eq!(sub.descendants(NodeId::ROOT).count(), 3);
        // La racine entière redonne le même arbre.
        let whole = tree.subtree(NodeId::ROOT);
        assert_eq!(
            whole.descendants(NodeId::ROOT).count(),
            tree.descendants(NodeId::ROOT).count()
        );
    }

    /// Arbre : /r { d { x(10), y(20) }, z(5) }, totaux agrégés comme le ferait un scan.
    fn sample() -> (Tree, NodeId, NodeId) {
        let mut tree = Tree::new(PathBuf::from("/r"), None);
        let dir = Node::new(OsStr::new("d").into(), NodeFlags::DIR);
        let d = tree
            .push_children(NodeId::ROOT, vec![dir, file("z", 5)])
            .unwrap();
        tree.add_to_ancestors(
            NodeId::ROOT,
            Totals {
                logical: 5,
                allocated: 5,
                files: 1,
                dirs: 1,
            },
        );
        let x = tree
            .push_children(d, vec![file("x", 10), file("y", 20)])
            .unwrap();
        tree.add_to_ancestors(
            d,
            Totals {
                logical: 30,
                allocated: 30,
                files: 2,
                dirs: 0,
            },
        );
        (tree, d, x)
    }

    #[test]
    fn detach_updates_totals() {
        let (mut tree, d, x) = sample();
        assert_eq!(tree.root().logical, 35);
        assert!(tree.detach(x));
        assert_eq!(tree.get(d).logical, 20);
        assert_eq!(tree.root().logical, 25);
        assert_eq!(tree.root().files, 2);
        assert_eq!(tree.children(d).count(), 1);
        assert!(tree.detach(d));
        assert_eq!(tree.root().logical, 5);
        assert_eq!((tree.root().files, tree.root().dirs), (1, 0));
        assert_eq!(tree.descendants(NodeId::ROOT).count(), 2);
        assert!(!tree.detach(NodeId::ROOT));
        assert!(tree.is_attached(NodeId::ROOT));
        assert!(!tree.is_attached(x), "fichier détaché");
        assert!(!tree.detach(d), "déjà détaché");
    }

    #[test]
    fn graft_replaces_content() {
        let (mut tree, d, _) = sample();
        let mut sub = Tree::new(PathBuf::from("/r/d"), Some(42));
        let inner = Node::new(OsStr::new("inner").into(), NodeFlags::DIR);
        let i = sub
            .push_children(NodeId::ROOT, vec![file("new", 100), inner])
            .unwrap();
        sub.add_to_ancestors(
            NodeId::ROOT,
            Totals {
                logical: 100,
                allocated: 100,
                files: 1,
                dirs: 1,
            },
        );
        let deep = i.offset(1);
        sub.push_children(deep, vec![file("deep", 7)]).unwrap();
        sub.add_to_ancestors(
            deep,
            Totals {
                logical: 7,
                allocated: 7,
                files: 1,
                dirs: 0,
            },
        );

        assert!(tree.graft(d, sub));
        assert_eq!(tree.get(d).logical, 107);
        assert_eq!((tree.get(d).files, tree.get(d).dirs), (2, 1));
        assert_eq!(tree.get(d).modified_secs(), Some(42));
        assert_eq!(tree.root().logical, 112);
        assert_eq!((tree.root().files, tree.root().dirs), (3, 2));
        let names: Vec<_> = tree.descendants(d).map(|id| tree.path(id)).collect();
        assert!(names.contains(&PathBuf::from("/r/d/inner/deep")));
        assert!(names.contains(&PathBuf::from("/r/d/new")));
        assert!(!names.contains(&PathBuf::from("/r/d/x")));
        assert_eq!(tree.descendants(NodeId::ROOT).count(), 6);
    }

    #[test]
    fn replaced_nodes_leave_the_tree() {
        let (mut tree, d, x) = sample();
        let y = x.offset(1);
        let z = d.offset(1);
        let mut sub = Tree::new(PathBuf::from("/r/d"), None);
        sub.push_children(NodeId::ROOT, vec![file("neuf", 1), file("y", 20)])
            .unwrap();
        assert!(tree.graft(d, sub));
        assert!(!tree.is_attached(x), "remplacé par la réanalyse");
        assert!(!tree.is_attached(y), "remplacé par la réanalyse");
        assert_eq!(tree.path(x), PathBuf::from("/r/d/x"), "chemin lisible");
        assert!(tree.is_attached(z) && tree.is_attached(d));
        assert!(tree.children(d).all(|child| tree.is_attached(child)));

        let new_y = tree
            .children(d)
            .find(|&c| tree.get(c).name() == OsStr::new("y"))
            .expect("y");
        assert_eq!(
            tree.current_ids(&[x, y, z, d]),
            [None, Some(new_y), Some(z), Some(d)]
        );
        assert!(tree.detach(new_y));
        assert_eq!(tree.current_ids(&[y, new_y]), [None, None]);
    }

    #[test]
    fn totals_propagate_to_ancestors() {
        let mut tree = Tree::new(PathBuf::from("/r"), None);
        let dir = Node::new(OsStr::new("d").into(), NodeFlags::DIR);
        let d = tree.push_children(NodeId::ROOT, vec![dir]).unwrap();
        let totals = Totals {
            logical: 10,
            allocated: 4096,
            files: 3,
            dirs: 1,
        };
        tree.add_to_ancestors(d, totals);
        assert_eq!(tree.get(d).logical, 10);
        assert_eq!(tree.root().allocated, 4096);
        assert_eq!(tree.root().files, 3);
    }
}
