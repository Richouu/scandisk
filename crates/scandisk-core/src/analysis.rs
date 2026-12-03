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

/// Taille des fichiers « en ligne uniquement » (OneDrive…) contenus dans chaque nœud,
/// indexée par [`NodeId::index`] : leur contenu n'est pas sur le disque. Vide si l'arbre
/// n'en contient aucun.
pub fn online_sizes(tree: &Tree) -> Vec<u64> {
    let mut sizes = Vec::new();
    for (id, node) in tree.iter() {
        let cloud = counted_file(node) && node.flags.contains(NodeFlags::CLOUD);
        if !cloud || !tree.is_attached(id) {
            continue;
        }
        if sizes.is_empty() {
            sizes = vec![0; tree.len()];
        }
        let mut current = Some(id);
        while let Some(at) = current {
            sizes[at.index()] += node.logical;
            current = tree.get(at).parent();
        }
    }
    sizes
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cleanup::tests::tree;

    fn find(tree: &Tree, path: &str) -> NodeId {
        path.split('/').fold(NodeId::ROOT, |at, part| {
            tree.children(at)
                .find(|&c| tree.get(c).name() == part)
                .unwrap()
        })
    }

    #[test]
    fn online_sizes_add_up_cloud_files_per_folder() {
        let mut t = tree(
            "C:\\Users\\Jean\\OneDrive",
            &[
                ("Photos/2025/plage.jpg", 4_000),
                ("Photos/2025/local.jpg", 1_000),
                ("Factures/f.pdf", 300),
                ("notes.txt", 20),
            ],
        );
        assert!(online_sizes(&t).is_empty(), "aucun fichier en ligne");
        for path in ["Photos/2025/plage.jpg", "Factures/f.pdf"] {
            let id = find(&t, path);
            t.add_flags(id, NodeFlags::CLOUD);
        }
        let sizes = online_sizes(&t);
        let at = |path: &str| sizes[find(&t, path).index()];
        assert_eq!(sizes[NodeId::ROOT.index()], 4_300);
        assert_eq!(at("Photos"), 4_000);
        assert_eq!(at("Photos/2025"), 4_000);
        assert_eq!(at("Photos/2025/plage.jpg"), 4_000);
        assert_eq!(at("Photos/2025/local.jpg"), 0);
        assert_eq!(at("Factures"), 300);
        assert_eq!(at("notes.txt"), 0);
    }

    #[test]
    fn online_sizes_skip_detached_and_hardlink_duplicates() {
        let mut t = tree(
            "/racine",
            &[
                ("a/en-ligne.bin", 500),
                ("a/lien.bin", 500),
                ("b/parti.bin", 70),
            ],
        );
        for path in ["a/en-ligne.bin", "a/lien.bin", "b/parti.bin"] {
            let id = find(&t, path);
            t.add_flags(id, NodeFlags::CLOUD);
        }
        let dup = find(&t, "a/lien.bin");
        t.add_flags(dup, NodeFlags::HARDLINK_DUP);
        let gone = find(&t, "b");
        assert!(t.detach(gone));
        assert_eq!(online_sizes(&t)[NodeId::ROOT.index()], 500);
    }
}
