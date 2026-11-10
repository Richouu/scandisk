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

/// Les `n` plus gros fichiers (hors dossiers et doublons de liens durs), du plus gros
/// au plus petit. Tas de taille `n` : O(entrées × log n), mémoire O(n).
pub fn largest_files(tree: &Tree, n: usize, kind: SizeKind) -> Vec<NodeId> {
    if n == 0 {
        return Vec::new();
    }
    let mut heap = BinaryHeap::with_capacity(n + 1);
    for id in tree.descendants(NodeId::ROOT) {
        let node = tree.get(id);
        if node.is_dir() || !node.counts_toward_totals() {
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

/// Nœuds marqués en erreur d'accès.
pub fn error_nodes(tree: &Tree) -> Vec<NodeId> {
    tree.descendants(NodeId::ROOT)
        .filter(|&id| tree.get(id).flags.contains(NodeFlags::ERROR))
        .collect()
}
