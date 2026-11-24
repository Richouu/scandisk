//! Requêtes sur un arbre scanné : enfants triés, plus gros fichiers, erreurs.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use crate::model::{Node, NodeFlags, NodeId, Tree};

/// Taille utilisée pour trier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SizeKind {
    #[default]
    Logical,
    Allocated,
}

impl SizeKind {
    pub fn of(self, node: &Node) -> u64 {
        match self {
            SizeKind::Logical => node.logical,
            SizeKind::Allocated => node.allocated,
        }
    }
}

/// Enfants directs triés par taille décroissante (puis par nom pour la stabilité).
pub fn sorted_children(tree: &Tree, id: NodeId, kind: SizeKind) -> Vec<NodeId> {
    let mut children: Vec<NodeId> = tree.children(id).collect();
    children.sort_by(|&a, &b| {
        let (na, nb) = (tree.get(a), tree.get(b));
        kind.of(nb)
            .cmp(&kind.of(na))
            .then_with(|| na.name().cmp(nb.name()))
    });
    children
}

/// Fichier pris en compte dans les totaux : pas un dossier, pas un doublon de lien dur.
pub fn counted_file(node: &Node) -> bool {
    !node.is_dir() && node.counts_toward_totals()
}

/// Les `n` plus gros fichiers comptés sous `root` qui vérifient `pred`, du plus gros au
/// plus petit. Tas de taille `n` : O(entrées × log n), mémoire O(n).
pub fn largest_files_where(
    tree: &Tree,
    root: NodeId,
    n: usize,
    kind: SizeKind,
    mut pred: impl FnMut(NodeId, &Node) -> bool,
) -> Vec<NodeId> {
    if n == 0 {
        return Vec::new();
    }
    let mut heap = BinaryHeap::with_capacity(n + 1);
    for id in tree.descendants(root) {
        let node = tree.get(id);
        if !counted_file(node) || !pred(id, node) {
            continue;
        }
        heap.push(Reverse((kind.of(node), id)));
        if heap.len() > n {
            heap.pop();
        }
    }
    let mut result: Vec<(u64, NodeId)> = heap.into_iter().map(|Reverse(item)| item).collect();
    result.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    result.into_iter().map(|(_, id)| id).collect()
}

/// Les `n` plus gros fichiers de tout l'arbre (hors dossiers et doublons de liens durs).
pub fn largest_files(tree: &Tree, n: usize, kind: SizeKind) -> Vec<NodeId> {
    largest_files_where(tree, NodeId::ROOT, n, kind, |_, _| true)
}

/// Nœuds marqués en erreur d'accès.
pub fn error_nodes(tree: &Tree) -> Vec<NodeId> {
    tree.descendants(NodeId::ROOT)
        .filter(|&id| tree.get(id).flags.contains(NodeFlags::ERROR))
        .collect()
}
