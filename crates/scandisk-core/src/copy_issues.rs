//! Problèmes de copie, à repérer avant une migration : chemins trop longs pour Windows,
//! fichiers trop gros pour une clé en FAT32, noms refusés par OneDrive et SharePoint,
//! éléments illisibles.

use std::collections::HashSet;

use crate::model::{NodeFlags, NodeId, Tree};

/// Longueur maximale d'un chemin pour l'Explorateur et la plupart des outils de copie :
/// MAX_PATH (260) moins le zéro final, en caractères UTF-16.
pub const MAX_PATH_CHARS: usize = 259;
/// Taille maximale d'un fichier sur une clé en FAT32 : 4 Gio moins un octet.
pub const FAT32_MAX_FILE: u64 = (4 << 30) - 1;

/// Problèmes trouvés sous un dossier.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct CopyIssues {
    /// Éléments dont le chemin dépasse `MAX_PATH_CHARS` alors que celui de leur dossier
    /// tient : tout leur contenu est touché aussi.
    pub long_paths: Vec<NodeId>,
    /// Fichiers de plus de `FAT32_MAX_FILE`, du plus gros au plus petit.
    pub large_files: Vec<NodeId>,
    /// Fichiers et dossiers dont le nom est refusé par OneDrive et SharePoint.
    pub bad_names: Vec<NodeId>,
    /// Éléments illisibles (accès refusé ou erreur de lecture).
    pub unreadable: Vec<NodeId>,
}

impl CopyIssues {
    pub fn is_empty(&self) -> bool {
        self.long_paths.is_empty()
            && self.large_files.is_empty()
            && self.bad_names.is_empty()
            && self.unreadable.is_empty()
    }

    /// Éléments touchés : celui qui a deux problèmes compte une fois.
    pub fn count(&self) -> usize {
        let lists = [
            &self.long_paths,
            &self.large_files,
            &self.bad_names,
            &self.unreadable,
        ];
        lists.into_iter().flatten().collect::<HashSet<_>>().len()
    }

    /// Les mêmes problèmes, sans les éléments `excluded` ni leur contenu.
    pub fn without(&self, tree: &Tree, excluded: &HashSet<NodeId>) -> CopyIssues {
        let kept = |id: NodeId| {
            let mut above = std::iter::successors(Some(id), |&id| tree.get(id).parent());
            !above.any(|id| excluded.contains(&id))
        };
        let keep = |ids: &[NodeId]| ids.iter().copied().filter(|&id| kept(id)).collect();
        CopyIssues {
            long_paths: keep(&self.long_paths),
            large_files: keep(&self.large_files),
            bad_names: keep(&self.bad_names),
            unreadable: keep(&self.unreadable),
        }
    }
}

/// Cherche les problèmes de copie sous `root` (compris).
pub fn find(tree: &Tree, root: NodeId) -> CopyIssues {
    let mut issues = CopyIssues::default();
    let root_path = tree.path(root).to_string_lossy().into_owned();
    let root_len = root_path.encode_utf16().count();
    let separator = usize::from(!root_path.ends_with(['/', '\\']));
    let mut stack = vec![(root, root_len)];
    while let Some((id, len)) = stack.pop() {
        let node = tree.get(id);
        if id != root && onedrive_rejects(&node.name().to_string_lossy()) {
            issues.bad_names.push(id);
        }
        if node.flags.contains(NodeFlags::ERROR) {
            issues.unreadable.push(id);
        }
        // Chaque chemin d'un lien dur devient un fichier entier sur la clé : tous comptent.
        if !node.is_dir() && node.logical > FAT32_MAX_FILE {
            issues.large_files.push(id);
        }
        let sep = if id == root { separator } else { 1 };
        for child in tree.children(id) {
            let child_len = len
                + sep
                + tree
                    .get(child)
                    .name()
                    .to_string_lossy()
                    .encode_utf16()
                    .count();
            if child_len > MAX_PATH_CHARS && len <= MAX_PATH_CHARS {
                issues.long_paths.push(child);
            }
            stack.push((child, child_len));
        }
    }
    issues
        .large_files
        .sort_by_key(|&id| std::cmp::Reverse(tree.get(id).logical));
    issues
}

/// Longueur du chemin complet d'un élément, en caractères UTF-16 (comme Windows la compte).
pub fn path_chars(tree: &Tree, id: NodeId) -> usize {
    tree.path(id).to_string_lossy().encode_utf16().count()
}

/// Vrai si OneDrive et SharePoint refusent ce nom : caractères `" * : < > ? / \ |`,
/// espace au début ou à la fin, point à la fin, noms réservés de Windows (CON, PRN, AUX,
/// NUL, COM0 à COM9, LPT0 à LPT9, avec ou sans extension), `.lock`, `_vti_`, et les
/// fichiers temporaires d'Office (`~$…`).
pub fn onedrive_rejects(name: &str) -> bool {
    if name
        .chars()
        .any(|c| c.is_control() || "\"*:<>?/\\|".contains(c))
        || name.starts_with(' ')
        || name.ends_with([' ', '.'])
        || name.starts_with("~$")
        || name.eq_ignore_ascii_case(".lock")
        || name.to_ascii_lowercase().contains("_vti_")
    {
        return true;
    }
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .to_ascii_uppercase();
    matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (stem.len() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.as_bytes()[3].is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Node;
    use std::ffi::OsStr;
    use std::path::PathBuf;

    fn add(tree: &mut Tree, parent: NodeId, name: &str, dir: bool, size: u64) -> NodeId {
        let flags = if dir {
            NodeFlags::DIR
        } else {
            NodeFlags::empty()
        };
        let mut node = Node::new(Box::from(OsStr::new(name)), flags);
        node.logical = size;
        let previous = tree.children(parent).last();
        tree.try_append_child(parent, previous, node).unwrap()
    }

    #[test]
    fn onedrive_names() {
        for bad in [
            "a:b.txt",
            "quoi?.doc",
            "x|y",
            " devant",
            "derrière ",
            "fin.",
            "CON",
            "nul.txt",
            "Com1.log",
            "lpt9",
            ".lock",
            "site_vti_cnf",
            "~$rapport.docx",
        ] {
            assert!(onedrive_rejects(bad), "{bad}");
        }
        for good in [
            "rapport.docx",
            "Console",
            "COM10",
            "communication.txt",
            "photo (1).jpg",
            ".lockfile",
            "été 2026",
        ] {
            assert!(!onedrive_rejects(good), "{good}");
        }
    }

    #[test]
    fn issues_under_a_folder() {
        let mut tree = Tree::new(PathBuf::from("C:\\Partage"), None);
        let long_name = "d".repeat(240);
        let deep = add(&mut tree, NodeId::ROOT, &long_name, true, 0);
        // « C:\Partage » (10) + « \ » + 240 = 251 ; puis + « \ » + 10 = 262 : trop long.
        let too_long = add(&mut tree, deep, "0123456789", true, 0);
        add(&mut tree, too_long, "dedans.txt", false, 1);
        let fits = add(&mut tree, deep, "court", false, 1);
        let iso = add(&mut tree, NodeId::ROOT, "disque.iso", false, 5 << 30);
        let video = add(&mut tree, NodeId::ROOT, "film.mkv", false, (4 << 30) + 1);
        add(&mut tree, NodeId::ROOT, "pile.bin", false, FAT32_MAX_FILE);
        let bad = add(&mut tree, NodeId::ROOT, "notes?.txt", false, 1);
        let locked = add(&mut tree, NodeId::ROOT, "Privé", true, 0);
        tree.get_mut(locked).flags.insert(NodeFlags::ERROR);
        let twin = add(&mut tree, locked, "disque-lien.iso", false, 5 << 30);
        tree.get_mut(twin).flags.insert(NodeFlags::HARDLINK_DUP);
        let issues = find(&tree, NodeId::ROOT);
        assert_eq!(issues.long_paths, [too_long]);
        assert_eq!(path_chars(&tree, too_long), 262);
        assert!(path_chars(&tree, fits) <= MAX_PATH_CHARS);
        assert_eq!(issues.large_files.len(), 3, "le lien dur aussi");
        assert!([iso, twin].iter().all(|id| issues.large_files.contains(id)));
        assert_eq!(issues.large_files[2], video);
        assert_eq!(issues.bad_names, [bad]);
        assert_eq!(issues.unreadable, [locked]);
        assert!(!issues.is_empty());
        assert!(find(&tree, fits).is_empty());
    }

    #[test]
    fn issues_follow_the_chosen_items() {
        let mut tree = Tree::new(PathBuf::from("C:\\Partage"), None);
        let videos = add(&mut tree, NodeId::ROOT, "Vidéos", true, 0);
        let year = add(&mut tree, videos, "2026", true, 0);
        // Trop gros et nom refusé : deux problèmes, un seul élément.
        let film = add(&mut tree, year, "film?.mkv", false, 5 << 30);
        let notes = add(&mut tree, NodeId::ROOT, "notes?.txt", false, 1);
        let all = find(&tree, NodeId::ROOT);
        assert_eq!(all.large_files, [film]);
        assert_eq!(all.bad_names.len(), 2);
        assert_eq!(all.count(), 2);
        let without = |id| all.without(&tree, &HashSet::from([id]));
        assert_eq!(without(videos).bad_names, [notes]);
        assert!(without(videos).large_files.is_empty());
        assert_eq!(without(notes).bad_names, [film]);
        assert_eq!(without(notes).count(), 1);
        assert_eq!(all.without(&tree, &HashSet::new()), all);
    }
}
