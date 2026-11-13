//! Répartition d'un dossier pour le diagramme circulaire : ses sous-dossiers les plus
//! gros, ses fichiers directs regroupés, le reste dans « Autres » et, pour un disque
//! entier, l'espace non analysé et l'espace libre : les parts font alors la taille du
//! disque.

use crate::analysis::SizeKind;
use crate::model::{NodeId, Tree};

/// Nombre maximal de parts, « Autres » compris (espace libre en plus).
pub const MAX_SLICES: usize = 10;
/// Une part plus petite que cette fraction du total rejoint « Autres ».
pub const MIN_FRACTION: f64 = 0.01;

/// Ce que représente une part.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SliceKind {
    /// Un sous-dossier.
    Node(NodeId),
    /// Les fichiers placés directement dans le dossier.
    Files { count: u64 },
    /// Regroupement des petits éléments.
    Others { count: u64 },
    /// Espace occupé du disque que l'analyse n'a pas vu : autres points de montage ou
    /// sous-volumes, dossiers inaccessibles, fichiers système (MFT, fichier d'échange).
    Unscanned,
    /// Espace libre du disque.
    Free,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Slice {
    pub kind: SliceKind,
    pub size: u64,
}

/// Espace du disque ajouté aux parts quand le dossier détaillé en est la racine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DiskShare {
    pub unscanned: u64,
    pub free: u64,
}

/// Parts du dossier `id`, de la plus grosse à la plus petite, puis « Autres », puis
/// l'espace non analysé et l'espace libre (`disk`, à ne donner que pour la racine d'un
/// disque). Les éléments de taille nulle sont ignorés. Un seul élément restant garde sa
/// propre part.
pub fn breakdown(tree: &Tree, id: NodeId, kind: SizeKind, disk: Option<DiskShare>) -> Vec<Slice> {
    let mut candidates = Vec::new();
    let (mut files_size, mut files_count) = (0u64, 0u64);
    for child in tree.children(id) {
        let node = tree.get(child);
        let size = kind.of(node);
        if node.is_dir() {
            if size > 0 {
                candidates.push(Slice {
                    kind: SliceKind::Node(child),
                    size,
                });
            }
        } else if size > 0 {
            files_size += size;
            files_count += 1;
        }
    }
    if files_size > 0 {
        candidates.push(Slice {
            kind: SliceKind::Files { count: files_count },
            size: files_size,
        });
    }
    candidates.sort_by_key(|s| std::cmp::Reverse(s.size));

    let tail: Vec<Slice> = disk
        .map(|d| {
            [
                (SliceKind::Unscanned, d.unscanned),
                (SliceKind::Free, d.free),
            ]
        })
        .into_iter()
        .flatten()
        .filter(|&(_, size)| size > 0)
        .map(|(kind, size)| Slice { kind, size })
        .collect();
    let total: u64 = candidates.iter().chain(&tail).map(|s| s.size).sum();
    let mut kept = Vec::new();
    let mut rest = Vec::new();
    for slice in candidates {
        let big = total > 0 && slice.size as f64 / total as f64 >= MIN_FRACTION;
        if big && kept.len() < MAX_SLICES - 1 {
            kept.push(slice);
        } else {
            rest.push(slice);
        }
    }
    match rest.as_slice() {
        [] => {}
        [single] => kept.push(*single),
        _ => {
            let count = rest
                .iter()
                .map(|s| match s.kind {
                    SliceKind::Files { count } | SliceKind::Others { count } => count,
                    _ => 1,
                })
                .sum();
            kept.push(Slice {
                kind: SliceKind::Others { count },
                size: rest.iter().map(|s| s.size).sum(),
            });
        }
    }
    kept.extend(tail);
    kept
}

#[cfg(test)]
mod tests {
    use std::ffi::OsStr;
    use std::path::PathBuf;

    use super::*;
    use crate::model::{Node, NodeFlags};

    fn node(name: &str, size: u64, dir: bool) -> Node {
        let flags = if dir {
            NodeFlags::DIR
        } else {
            NodeFlags::empty()
        };
        let mut n = Node::new(OsStr::new(name).into(), flags);
        n.logical = size;
        n.allocated = size;
        n
    }

    /// Racine : dossiers de tailles `dirs`, fichiers directs de tailles `files`.
    fn tree(dirs: &[u64], files: &[u64]) -> Tree {
        let mut tree = Tree::new(PathBuf::from("/r"), None);
        let mut children: Vec<Node> = dirs
            .iter()
            .enumerate()
            .map(|(i, &s)| node(&format!("d{i}"), s, true))
            .collect();
        children.extend(
            files
                .iter()
                .enumerate()
                .map(|(i, &s)| node(&format!("f{i}"), s, false)),
        );
        tree.push_children(NodeId::ROOT, children);
        tree
    }

    fn sizes(slices: &[Slice]) -> Vec<u64> {
        slices.iter().map(|s| s.size).collect()
    }

    #[test]
    fn folders_sorted_then_files_grouped() {
        let t = tree(&[30, 50, 0], &[5, 15]);
        let slices = breakdown(&t, NodeId::ROOT, SizeKind::Logical, None);
        assert_eq!(sizes(&slices), vec![50, 30, 20]);
        assert_eq!(slices[2].kind, SliceKind::Files { count: 2 });
        assert!(matches!(slices[0].kind, SliceKind::Node(_)));
    }

    #[test]
    fn small_items_go_to_others_and_free_comes_last() {
        // 1 250 de contenu + 9 000 libres : 25 fait 0,2 % (< 1 %), donc dans « Autres ».
        let t = tree(&[900, 300, 25, 25], &[]);
        let disk = DiskShare {
            unscanned: 0,
            free: 9_000,
        };
        let slices = breakdown(&t, NodeId::ROOT, SizeKind::Allocated, Some(disk));
        assert_eq!(sizes(&slices), vec![900, 300, 50, 9_000]);
        assert_eq!(slices[2].kind, SliceKind::Others { count: 2 });
        assert_eq!(slices[3].kind, SliceKind::Free);
        let disk = DiskShare {
            unscanned: 4_000,
            free: 9_000,
        };
        let slices = breakdown(&t, NodeId::ROOT, SizeKind::Allocated, Some(disk));
        assert_eq!(slices[3].kind, SliceKind::Unscanned);
        assert_eq!(sizes(&slices)[3..], [4_000, 9_000]);
    }

    #[test]
    fn single_leftover_keeps_its_own_slice() {
        let t = tree(&[1_000, 5], &[]);
        let slices = breakdown(&t, NodeId::ROOT, SizeKind::Logical, None);
        assert_eq!(sizes(&slices), vec![1_000, 5]);
        assert!(matches!(slices[1].kind, SliceKind::Node(_)));
    }

    #[test]
    fn slice_count_is_bounded() {
        let dirs: Vec<u64> = (0..25).map(|i| 100 + i).collect();
        let t = tree(&dirs, &[]);
        let slices = breakdown(&t, NodeId::ROOT, SizeKind::Logical, None);
        assert_eq!(slices.len(), MAX_SLICES);
        assert_eq!(
            slices[MAX_SLICES - 1].kind,
            SliceKind::Others {
                count: 25 - (MAX_SLICES as u64 - 1)
            }
        );
        let total: u64 = dirs.iter().sum();
        assert_eq!(sizes(&slices).iter().sum::<u64>(), total);
    }

    #[test]
    fn empty_folder_has_only_free_space() {
        let t = tree(&[], &[]);
        assert!(breakdown(&t, NodeId::ROOT, SizeKind::Logical, None).is_empty());
        let disk = DiskShare {
            unscanned: 0,
            free: 10,
        };
        let slices = breakdown(&t, NodeId::ROOT, SizeKind::Logical, Some(disk));
        assert_eq!(
            slices,
            vec![Slice {
                kind: SliceKind::Free,
                size: 10
            }]
        );
    }
}
