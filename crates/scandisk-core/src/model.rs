//! Modèle de l'arbre scanné : une arène `Vec<Node>` indexée par `u32`.
//!
//! Chaque nœud ne stocke que son propre nom ; le chemin complet est reconstruit à la
//! demande en remontant les parents. Les enfants d'un dossier sont chaînés par
//! `first_child` / `next_sibling` et insérés en une seule fois (un lot par dossier lu).

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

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
}

impl Tree {
    /// Crée un arbre ne contenant que la racine. Le nom de la racine est son chemin complet.
    pub fn new(root_path: PathBuf, modified: Option<i64>) -> Tree {
        let mut root = Node::new(root_path.as_os_str().into(), NodeFlags::DIR);
        root.modified = modified.unwrap_or(Node::UNKNOWN_TIME);
        Tree {
            root_path,
            nodes: vec![root],
        }
    }

    pub fn root_path(&self) -> &Path {
        &self.root_path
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

    /// Itère sur tous les nœuds avec leur identifiant.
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

    /// Marque un nœud déjà inséré.
    pub(crate) fn add_flags(&mut self, id: NodeId, flags: NodeFlags) {
        self.get_mut(id).flags.insert(flags);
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
