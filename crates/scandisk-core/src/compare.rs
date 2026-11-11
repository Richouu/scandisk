//! Comparaison de deux analyses du même dossier : ce qui a grossi, diminué, été ajouté
//! ou supprimé entre-temps.
//!
//! Les deux arbres sont parcourus ensemble, les enfants étant appariés par nom. Seuls les
//! éléments dont la taille a changé d'au moins `min_delta` sont gardés (avec au plus
//! `max_children` enfants par dossier, les plus forts écarts d'abord) : le résultat reste
//! petit même entre deux analyses de millions de fichiers.

use std::collections::HashMap;
use std::ffi::OsStr;

use crate::analysis::SizeKind;
use crate::model::{NodeId, Tree};

/// Profondeur maximale explorée (garde-fou contre des arbres anormalement profonds).
const MAX_DEPTH: usize = 512;

/// Nature d'un changement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangeKind {
    /// Absent de l'ancienne analyse.
    Added,
    /// Absent de la nouvelle analyse.
    Removed,
    /// Présent dans les deux, de taille différente.
    Changed,
}

/// Élément modifié entre deux analyses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffNode {
    pub name: Box<OsStr>,
    pub is_dir: bool,
    pub old: u64,
    pub new: u64,
    pub kind: ChangeKind,
    /// Enfants modifiés, triés par écart absolu décroissant.
    pub children: Vec<DiffNode>,
}

impl DiffNode {
    /// Écart (positif : a grossi).
    pub fn delta(&self) -> i128 {
        i128::from(self.new) - i128::from(self.old)
    }

    fn abs_delta(&self) -> u64 {
        self.new.abs_diff(self.old)
    }
}

/// Réglages de la comparaison.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CompareOptions {
    /// Écart minimal pour qu'un élément soit retenu.
    pub min_delta: u64,
    /// Nombre maximal d'enfants retenus par dossier.
    pub max_children: usize,
}

impl Default for CompareOptions {
    fn default() -> CompareOptions {
        CompareOptions {
            min_delta: 1 << 20,
            max_children: 300,
        }
    }
}

/// Compare `old` et `new` (racines appariées d'office). La racine du résultat est
/// toujours présente, même sans écart.
pub fn compare(old: &Tree, new: &Tree, kind: SizeKind, options: CompareOptions) -> DiffNode {
    let ctx = Ctx {
        old,
        new,
        kind,
        options,
    };
    let mut root = ctx.diff(Some(NodeId::ROOT), Some(NodeId::ROOT), 0);
    root.name = new.root_path().as_os_str().into();
    root.kind = ChangeKind::Changed;
    root
}

struct Ctx<'a> {
    old: &'a Tree,
    new: &'a Tree,
    kind: SizeKind,
    options: CompareOptions,
}

impl Ctx<'_> {
    fn size(&self, tree: &Tree, id: Option<NodeId>) -> u64 {
        id.map_or(0, |id| self.kind.of(tree.get(id)))
    }

    fn diff(&self, old: Option<NodeId>, new: Option<NodeId>, depth: usize) -> DiffNode {
        let (old_size, new_size) = (self.size(self.old, old), self.size(self.new, new));
        let (name, is_dir) = match (new, old) {
            (Some(id), _) => (self.new.get(id).name().into(), self.new.get(id).is_dir()),
            (None, Some(id)) => (self.old.get(id).name().into(), self.old.get(id).is_dir()),
            (None, None) => (OsStr::new("").into(), false),
        };
        let kind = match (old, new) {
            (None, _) => ChangeKind::Added,
            (_, None) => ChangeKind::Removed,
            _ => ChangeKind::Changed,
        };
        let mut node = DiffNode {
            name,
            is_dir,
            old: old_size,
            new: new_size,
            kind,
            children: Vec::new(),
        };
        if is_dir && depth < MAX_DEPTH && node.abs_delta() >= self.options.min_delta.max(1) {
            node.children = self.children(old, new, depth);
        }
        node
    }

    /// Enfants appariés par nom, gardés s'ils ont assez changé.
    fn children(&self, old: Option<NodeId>, new: Option<NodeId>, depth: usize) -> Vec<DiffNode> {
        let old_children: HashMap<&OsStr, NodeId> = old
            .map(|id| {
                self.old
                    .children(id)
                    .map(|c| (self.old.get(c).name(), c))
                    .collect()
            })
            .unwrap_or_default();
        let mut matched: Vec<(Option<NodeId>, Option<NodeId>)> = Vec::new();
        let mut seen = std::collections::HashSet::new();
        if let Some(new) = new {
            for c in self.new.children(new) {
                let partner = old_children.get(self.new.get(c).name()).copied();
                if let Some(p) = partner {
                    seen.insert(p);
                }
                matched.push((partner, Some(c)));
            }
        }
        if let Some(old) = old {
            for c in self.old.children(old) {
                if !seen.contains(&c) {
                    matched.push((Some(c), None));
                }
            }
        }
        let min = self.options.min_delta.max(1);
        let mut kept: Vec<(u64, Option<NodeId>, Option<NodeId>)> = matched
            .into_iter()
            .map(|(o, n)| {
                (
                    self.size(self.old, o).abs_diff(self.size(self.new, n)),
                    o,
                    n,
                )
            })
            .filter(|&(delta, _, _)| delta >= min)
            .collect();
        kept.sort_by_key(|&(delta, _, _)| std::cmp::Reverse(delta));
        kept.truncate(self.options.max_children);
        kept.into_iter()
            .map(|(_, o, n)| self.diff(o, n, depth + 1))
            .collect()
    }
}
