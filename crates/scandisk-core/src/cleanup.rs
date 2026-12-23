//! « Ce qui peut partir » (D1) : ce qu'on peut libérer, des pistes à vérifier, retrouvé dans
//! l'analyse à des emplacements connus (fichiers temporaires, caches, corbeille,
//! Windows.old…). ScanDisk ne supprime rien lui-même, à part la corbeille : il chiffre,
//! puis renvoie vers l'outil du système (Nettoyage de disque sous Windows).
//!
//! Les emplacements sont des chemins absolus à jokers (`*` vaut un élément entier, `*:`
//! une lettre de lecteur). Ils sont confrontés à la racine de l'analyse puis cherchés dans
//! l'arbre, sans tenir compte de la casse : une analyse de `C:\` ou de
//! `C:\Users\Jean` trouve chacune ce qui est sous elle, et une analyse faite à
//! l'intérieur d'un emplacement (`C:\Windows\Temp`) le compte en entier.

use std::collections::HashSet;
use std::path::Path;

use crate::model::{NodeId, Tree};
use crate::platform;
use crate::text::{self, COLON};
use crate::units::{UnitSystem, format_size};

/// Catégorie de place à libérer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Category {
    Temp,
    BrowserCache,
    TeamsCache,
    RecycleBin,
    /// Corbeilles des autres comptes (Windows) : dossiers `$Recycle.Bin\<SID>` qui ne
    /// sont pas celui du compte de ScanDisk.
    OtherRecycleBins,
    WindowsOld,
    WindowsUpdate,
    RestorePoints,
    AppCache,
    PackageCache,
    Journal,
}

/// Ce que l'utilisateur fait de cette place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Remedy {
    /// Nettoyage de disque de Windows (`cleanmgr`).
    DiskCleanup,
    /// ScanDisk vide la corbeille lui-même, après confirmation.
    EmptyRecycleBin,
    /// Protection du système de Windows (points de restauration).
    SystemProtection,
    /// Seulement une explication (réglage d'une application, commande à lancer).
    Advice,
}

const WINDOWS_USERS: [&str; 3] = ["*:", "Users", "*"];

impl Category {
    pub const ALL: [Category; 11] = [
        Category::WindowsOld,
        Category::Temp,
        Category::WindowsUpdate,
        Category::RecycleBin,
        Category::OtherRecycleBins,
        Category::BrowserCache,
        Category::TeamsCache,
        Category::RestorePoints,
        Category::AppCache,
        Category::PackageCache,
        Category::Journal,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Category::Temp => text::CLEAN_TEMP.get(),
            Category::BrowserCache => text::CLEAN_BROWSERS.get(),
            Category::TeamsCache => text::CLEAN_TEAMS.get(),
            Category::RecycleBin => text::CLEAN_RECYCLE_BIN.get(),
            Category::OtherRecycleBins => text::CLEAN_OTHER_BINS.get(),
            Category::WindowsOld => text::CLEAN_WINDOWS_OLD.get(),
            Category::WindowsUpdate => text::CLEAN_UPDATES.get(),
            Category::RestorePoints => text::CLEAN_RESTORE_POINTS.get(),
            Category::AppCache => text::CLEAN_APP_CACHE.get(),
            Category::PackageCache => text::CLEAN_PACKAGES.get(),
            Category::Journal => text::CLEAN_JOURNAL.get(),
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            Category::Temp => text::CLEAN_TEMP_HINT.get(),
            Category::BrowserCache => text::CLEAN_BROWSERS_HINT.get(),
            Category::TeamsCache => text::CLEAN_TEAMS_HINT.get(),
            Category::RecycleBin => text::CLEAN_RECYCLE_BIN_HINT.get(),
            Category::OtherRecycleBins => text::CLEAN_OTHER_BINS_HINT.get(),
            Category::WindowsOld => text::CLEAN_WINDOWS_OLD_HINT.get(),
            Category::WindowsUpdate => text::CLEAN_UPDATES_HINT.get(),
            Category::RestorePoints => text::CLEAN_RESTORE_POINTS_HINT.get(),
            Category::AppCache => text::CLEAN_APP_CACHE_HINT.get(),
            Category::PackageCache => text::CLEAN_PACKAGES_HINT.get(),
            Category::Journal => text::CLEAN_JOURNAL_HINT.get(),
        }
    }

    /// Marche à suivre, en une ligne (rapports).
    pub fn action(self) -> &'static str {
        match self {
            Category::Temp => text::CLEAN_TEMP_ACTION.get(),
            Category::BrowserCache => text::CLEAN_BROWSERS_ACTION.get(),
            Category::TeamsCache => text::CLEAN_TEAMS_ACTION.get(),
            Category::RecycleBin => text::CLEAN_RECYCLE_BIN_ACTION.get(),
            Category::OtherRecycleBins => text::CLEAN_OTHER_BINS_ACTION.get(),
            Category::WindowsOld => text::CLEAN_WINDOWS_OLD_ACTION.get(),
            Category::WindowsUpdate => text::CLEAN_UPDATES_ACTION.get(),
            Category::RestorePoints => text::CLEAN_RESTORE_POINTS_ACTION.get(),
            Category::AppCache => text::CLEAN_APP_CACHE_ACTION.get(),
            Category::PackageCache => text::CLEAN_PACKAGES_ACTION.get(),
            Category::Journal => text::CLEAN_JOURNAL_ACTION.get(),
        }
    }

    pub fn remedy(self) -> Remedy {
        match self {
            Category::Temp | Category::WindowsOld | Category::WindowsUpdate => Remedy::DiskCleanup,
            Category::RecycleBin => Remedy::EmptyRecycleBin,
            Category::RestorePoints => Remedy::SystemProtection,
            _ => Remedy::Advice,
        }
    }

    /// Emplacements de la catégorie, en chemins absolus à jokers.
    fn patterns(self) -> Vec<Vec<&'static str>> {
        let user = |rest: &[&'static str]| {
            WINDOWS_USERS
                .iter()
                .chain(rest)
                .copied()
                .collect::<Vec<_>>()
        };
        let homes = |rest: &[&'static str]| {
            vec![
                ["home", "*"]
                    .iter()
                    .chain(rest)
                    .copied()
                    .collect::<Vec<_>>(),
                ["root"].iter().chain(rest).copied().collect(),
            ]
        };
        match self {
            Category::Temp => vec![
                vec!["*:", "Windows", "Temp"],
                user(&["AppData", "Local", "Temp"]),
            ],
            Category::BrowserCache => {
                let mut list = Vec::new();
                for browser in [
                    &["Google", "Chrome"][..],
                    &["Microsoft", "Edge"],
                    &["BraveSoftware", "Brave-Browser"],
                ] {
                    for cache in ["Cache", "Code Cache", "GPUCache"] {
                        let mut path = user(&["AppData", "Local"]);
                        path.extend_from_slice(browser);
                        path.extend_from_slice(&["User Data", "*", cache]);
                        list.push(path);
                    }
                }
                list.push(user(&[
                    "AppData", "Local", "Mozilla", "Firefox", "Profiles", "*", "cache2",
                ]));
                list
            }
            Category::TeamsCache => {
                let mut list: Vec<Vec<&str>> =
                    ["Cache", "Code Cache", "GPUCache", "Service Worker"]
                        .into_iter()
                        .map(|cache| user(&["AppData", "Roaming", "Microsoft", "Teams", cache]))
                        .collect();
                list.push(user(&[
                    "AppData",
                    "Local",
                    "Packages",
                    "MSTeams_8wekyb3d8bbwe",
                    "LocalCache",
                ]));
                list
            }
            Category::RecycleBin => {
                let mut list = vec![vec!["*:", "$Recycle.Bin"]];
                list.extend(homes(&[".local", "share", "Trash"]));
                list
            }
            Category::OtherRecycleBins => vec![vec!["*:", "$Recycle.Bin", "*"]],
            Category::WindowsOld => vec![vec!["*:", "Windows.old"]],
            Category::WindowsUpdate => {
                vec![vec!["*:", "Windows", "SoftwareDistribution", "Download"]]
            }
            Category::RestorePoints => vec![vec!["*:", "System Volume Information"]],
            Category::AppCache => homes(&[".cache"]),
            Category::PackageCache => vec![
                vec!["var", "cache", "pacman", "pkg"],
                vec!["var", "cache", "apt", "archives"],
                vec!["var", "cache", "dnf"],
                vec!["var", "cache", "libdnf5"],
            ],
            Category::Journal => vec![vec!["var", "log", "journal"]],
        }
    }
}

/// Place à libérer d'une catégorie.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub category: Category,
    /// Dossiers trouvés, du plus gros au plus petit.
    pub items: Vec<NodeId>,
    /// Taille allouée (la place réellement libérée) et nombre de fichiers.
    pub allocated: u64,
    pub files: u64,
}

/// Ce qui peut partir dans `tree`, par catégorie (seulement celles qui ont quelque chose),
/// de la plus grosse à la plus petite.
/// Un élément déjà compté dans une catégorie ne l'est pas une seconde fois.
///
/// Sous Windows, la corbeille est celle du compte de ScanDisk, `$Recycle.Bin\<SID>` : ce
/// que Windows lui montre et ce que « Vider la corbeille » efface. Les dossiers des autres
/// comptes, ou laissés par un compte supprimé ou une ancienne installation, sont comptés
/// à part ([`Category::OtherRecycleBins`]).
pub fn find(tree: &Tree) -> Vec<Found> {
    find_for(tree, platform::current_user_sid().as_deref())
}

/// [`find`] pour le compte de SID `sid` (`None` : toute la corbeille, sans distinction de
/// compte, comme sous Linux).
pub fn find_for(tree: &Tree, sid: Option<&str>) -> Vec<Found> {
    let root = root_parts(tree.root_path());
    let mut taken: HashSet<NodeId> = HashSet::new();
    let mut found = Vec::new();
    for category in Category::ALL {
        let mut items: Vec<NodeId> = patterns_for(category, sid)
            .iter()
            .flat_map(|pattern| resolve(tree, &root, pattern))
            .filter(|&id| !inside_any(tree, id, &taken))
            .filter(|&id| !is_empty_bin(tree, category, id))
            .collect();
        items.sort_by_key(|&id| std::cmp::Reverse(tree.get(id).allocated));
        items.dedup();
        if items.is_empty() {
            continue;
        }
        taken.extend(&items);
        found.push(Found {
            category,
            allocated: items.iter().map(|&id| tree.get(id).allocated).sum(),
            files: items
                .iter()
                .map(|&id| {
                    let node = tree.get(id);
                    if node.is_dir() {
                        u64::from(node.files)
                    } else {
                        1
                    }
                })
                .sum(),
            items,
        });
    }
    found.sort_by_key(|f| std::cmp::Reverse(f.allocated));
    found
}

/// Phrase de tête des recommandations d'un rapport : « Vous pouvez libérer jusqu'à
/// 38 Gio, à vérifier avant de supprimer : Ancienne installation de Windows 22 Gio,
/// Fichiers temporaires 11 Gio… », suivie de la mise en garde de [`caveat`].
pub fn headline(found: &[Found], units: UnitSystem) -> String {
    let parts: Vec<String> = found
        .iter()
        .map(|f| format!("{} {}", f.category.label(), format_size(f.allocated, units)))
        .collect();
    let mut line = format!(
        "{} {}, {}{COLON}{}.",
        text::REPORT_RECO_CAN_FREE.get(),
        format_size(total(found), units),
        text::REPORT_RECO_TO_CHECK.get(),
        parts.join(", ")
    );
    if let Some(caveat) = caveat(found) {
        line.push(' ');
        line.push_str(caveat);
    }
    line
}

/// Mise en garde quand une piste retire une possibilité de retour en arrière : l'ancienne
/// installation de Windows ou les points de restauration.
pub fn caveat(found: &[Found]) -> Option<&'static str> {
    found
        .iter()
        .any(|f| matches!(f.category, Category::WindowsOld | Category::RestorePoints))
        .then_some(text::CLEAN_NO_GOING_BACK.get())
}

/// Total de ce qui peut partir.
pub fn total(found: &[Found]) -> u64 {
    found.iter().map(|f| f.allocated).sum()
}

/// Raccourci vers un outil de Windows, proposé dans le menu d'un élément (D9).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shortcut {
    /// Program Files : « Désinstaller un programme » (`appwiz.cpl`).
    Uninstall,
    /// Windows.old, dossiers temporaires, téléchargements de Windows Update : Nettoyage
    /// de disque.
    DiskCleanup,
    /// Dossier OneDrive : « Libérer de l'espace » (fichiers gardés seulement en ligne).
    FreeUpSpace,
}

impl Shortcut {
    pub fn label(self) -> &'static str {
        match self {
            Shortcut::Uninstall => text::SHORTCUT_UNINSTALL.get(),
            Shortcut::DiskCleanup => text::SHORTCUT_DISK_CLEANUP.get(),
            Shortcut::FreeUpSpace => text::SHORTCUT_FREE_UP_SPACE.get(),
        }
    }
}

/// Raccourci proposé pour `path`, quand lui ou un de ses dossiers parents est un
/// emplacement connu. Les chemins sont lus comme ceux de l'analyse (lettre de lecteur,
/// casse ignorée).
pub fn shortcut(path: &Path) -> Option<Shortcut> {
    let parts = root_parts(path);
    let under = |pattern: &[&str]| {
        pattern.len() <= parts.len()
            && pattern
                .iter()
                .zip(&parts)
                .all(|(pat, name)| matches(pat, name))
    };
    if under(&["*:", "Program Files"]) || under(&["*:", "Program Files (x86)"]) {
        return Some(Shortcut::Uninstall);
    }
    let disk_cleanup = Category::ALL
        .into_iter()
        .filter(|c| c.remedy() == Remedy::DiskCleanup)
        .flat_map(Category::patterns)
        .any(|pattern| under(&pattern));
    if disk_cleanup {
        return Some(Shortcut::DiskCleanup);
    }
    let onedrive = match parts.as_slice() {
        [drive, users, user, folder, ..] => {
            matches("*:", drive)
                && users.eq_ignore_ascii_case("Users")
                && !SHARED_PROFILES.iter().any(|p| user.eq_ignore_ascii_case(p))
                && (folder.eq_ignore_ascii_case("OneDrive") || matches("OneDrive - *", folder))
        }
        _ => false,
    };
    onedrive.then_some(Shortcut::FreeUpSpace)
}

/// Profils de Windows sans compte OneDrive à eux : un dossier « OneDrive » y est une
/// simple copie, pas un dossier synchronisé.
const SHARED_PROFILES: [&str; 4] = ["Public", "Default", "Default User", "All Users"];

/// Emplacements de `category` pour le compte de SID `sid` : sa corbeille est son seul
/// dossier de `$Recycle.Bin`, et sans SID connu les autres comptes ne sont pas distingués.
fn patterns_for(category: Category, sid: Option<&str>) -> Vec<Vec<&str>> {
    let mut patterns: Vec<Vec<&str>> = category.patterns();
    match (category, sid) {
        (Category::RecycleBin, Some(sid)) => {
            for pattern in &mut patterns {
                if pattern.last() == Some(&"$Recycle.Bin") {
                    pattern.push(sid);
                }
            }
        }
        (Category::OtherRecycleBins, None) => patterns.clear(),
        _ => {}
    }
    patterns
}

/// Corbeille de Windows vidée : il n'y reste que le `desktop.ini` qui lui donne son nom et son
/// icône, et que « Vider la corbeille » laisse en place.
fn is_empty_bin(tree: &Tree, category: Category, id: NodeId) -> bool {
    matches!(category, Category::RecycleBin | Category::OtherRecycleBins)
        && tree.get(id).is_dir()
        && tree.get(id).files == 1
        && tree.children(id).any(|child| {
            let node = tree.get(child);
            !node.is_dir() && node.name().eq_ignore_ascii_case("desktop.ini")
        })
}

/// `id` ou un de ses ancêtres est dans `taken`.
fn inside_any(tree: &Tree, id: NodeId, taken: &HashSet<NodeId>) -> bool {
    std::iter::successors(Some(id), |&n| tree.get(n).parent()).any(|n| taken.contains(&n))
}

/// Éléments du chemin de la racine (lettre de lecteur « C: », puis noms), découpés aux
/// deux séparateurs : une analyse Windows rouverte sous Linux se lit de la même façon.
pub(crate) fn root_parts(path: &Path) -> Vec<String> {
    let text = path.to_string_lossy();
    let text = text.strip_prefix(r"\\?\").unwrap_or(&text);
    text.split(['\\', '/'])
        .filter(|part| !part.is_empty())
        .map(str::to_owned)
        .collect()
}

fn matches(pattern: &str, name: &str) -> bool {
    match pattern {
        "*" => true,
        "*:" => name.len() == 2 && name.ends_with(':'),
        _ => match pattern.strip_suffix('*') {
            Some(prefix) => name
                .get(..prefix.len())
                .is_some_and(|start| start.eq_ignore_ascii_case(prefix)),
            None => pattern.eq_ignore_ascii_case(name),
        },
    }
}

/// Nœuds de `tree` désignés par `pattern`.
fn resolve(tree: &Tree, root: &[String], pattern: &[&str]) -> Vec<NodeId> {
    let common = root.len().min(pattern.len());
    if !root[..common]
        .iter()
        .zip(&pattern[..common])
        .all(|(name, pat)| matches(pat, name))
    {
        return Vec::new();
    }
    let mut frontier = vec![NodeId::ROOT];
    for pat in &pattern[common..] {
        frontier = frontier
            .iter()
            .flat_map(|&id| tree.children(id))
            .filter(|&child| {
                let node = tree.get(child);
                node.is_dir() && matches(pat, &node.name().to_string_lossy())
            })
            .collect();
        if frontier.is_empty() {
            break;
        }
    }
    frontier.retain(|&id| tree.get(id).allocated > 0);
    frontier
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::model::{Node, NodeFlags, Totals};
    use std::ffi::OsStr;
    use std::path::PathBuf;

    /// Arbre construit à la main : `(chemin relatif à la racine, taille)` des fichiers.
    pub(crate) fn tree(root: &str, files: &[(&str, u64)]) -> Tree {
        let mut tree = Tree::new(PathBuf::from(root), None);
        for (path, size) in files {
            let parts: Vec<&str> = path.split('/').collect();
            let mut parent = NodeId::ROOT;
            for (i, part) in parts.iter().enumerate() {
                let last = i + 1 == parts.len();
                let existing = tree
                    .children(parent)
                    .find(|&c| tree.get(c).name() == OsStr::new(part));
                parent = match existing {
                    Some(id) => id,
                    None => {
                        let flags = if last {
                            NodeFlags::empty()
                        } else {
                            NodeFlags::DIR
                        };
                        let mut node = Node::new(OsStr::new(part).into(), flags);
                        let mut totals = Totals {
                            dirs: 1,
                            ..Totals::default()
                        };
                        if last {
                            node.logical = *size;
                            node.allocated = *size;
                            totals = Totals {
                                logical: *size,
                                allocated: *size,
                                files: 1,
                                dirs: 0,
                            };
                        }
                        let previous = tree.children(parent).last();
                        let id = tree
                            .try_append_child(parent, previous, node)
                            .expect("ajout");
                        tree.add_to_ancestors(parent, totals);
                        id
                    }
                };
            }
        }
        tree
    }

    /// Compte de la session dans les essais (sa corbeille : `$Recycle.Bin\<SID>`).
    const SID: &str = "S-1-5-21-1-2-3-1001";

    fn summary(tree: &Tree) -> Vec<(Category, u64, usize)> {
        find_for(tree, Some(SID))
            .iter()
            .map(|f| (f.category, f.allocated, f.items.len()))
            .collect()
    }

    #[test]
    fn known_places_are_found_from_the_whole_disk() {
        let disk = tree(
            r"C:\",
            &[
                ("Windows/Temp/a.tmp", 100),
                ("Users/Jean/AppData/Local/Temp/b.tmp", 200),
                ("Users/Marie/AppData/Local/temp/c.tmp", 50),
                (
                    "Users/Jean/AppData/Local/Google/Chrome/User Data/Default/Cache/x",
                    1000,
                ),
                (
                    "Users/Jean/AppData/Local/Google/Chrome/User Data/Profile 1/Code Cache/y",
                    10,
                ),
                ("Users/Jean/AppData/Roaming/Microsoft/Teams/Cache/z", 70),
                ("$Recycle.Bin/S-1-5-21-1-2-3-1001/old.docx", 400),
                ("Windows.old/Windows/w", 5000),
                ("Windows/SoftwareDistribution/Download/u.cab", 300),
                ("Users/Jean/Documents/rapport.docx", 9999),
            ],
        );
        assert_eq!(
            summary(&disk),
            [
                (Category::WindowsOld, 5000, 1),
                (Category::BrowserCache, 1010, 2),
                (Category::RecycleBin, 400, 1),
                (Category::Temp, 350, 3),
                (Category::WindowsUpdate, 300, 1),
                (Category::TeamsCache, 70, 1),
            ]
        );
        assert_eq!(total(&find_for(&disk, Some(SID))), 7130);
        let headline = headline(&find_for(&disk, Some(SID)), UnitSystem::Decimal);
        assert!(
            headline.starts_with(&format!("{} 7,1 Ko", text::REPORT_RECO_CAN_FREE.get())),
            "{headline}"
        );
        assert!(headline.contains("Corbeille 400 o"), "{headline}");
    }

    /// Après vidage, le Nettoyage proposait encore « Corbeille : 136 o, 1 fichier ».
    #[test]
    fn an_emptied_recycle_bin_is_not_offered() {
        let ini = "$Recycle.Bin/S-1-5-21-1-2-3-1001/desktop.ini";
        let other = "$Recycle.Bin/S-1-5-21-1-2-3-1002/Desktop.ini";
        assert_eq!(summary(&tree(r"C:\", &[(ini, 136), (other, 136)])), []);
        let used = tree(
            r"C:\",
            &[
                (ini, 136),
                ("$Recycle.Bin/S-1-5-21-1-2-3-1001/$RA.docx", 400),
            ],
        );
        assert_eq!(summary(&used), [(Category::RecycleBin, 536, 1)]);
        // Un fichier jeté qui porte ce nom est renommé en « $R… » : il compte.
        let one = "$Recycle.Bin/S-1-5-21-1-2-3-1001/$RAB12.ini";
        assert_eq!(
            summary(&tree(r"C:\", &[(one, 7)])),
            [(Category::RecycleBin, 7, 1)]
        );
    }

    /// La corbeille est celle du compte, comme dans Windows (SHQueryRecycleBin, « Vider la
    /// corbeille ») : les dossiers des autres comptes, ou d'un compte supprimé, ne la
    /// gonflent plus ; ils sont comptés à part. Sans SID connu, tout reste ensemble.
    #[test]
    fn recycle_bin_is_the_account_s_own_and_other_bins_are_apart() {
        let disk = tree(
            r"C:\",
            &[
                ("$Recycle.Bin/S-1-5-21-1-2-3-1001/$RAB12.docx", 400),
                ("$Recycle.Bin/S-1-5-21-1-2-3-1001/$IAB12.docx", 1),
                ("$Recycle.Bin/s-1-5-21-1-2-3-1002/$RCD34.iso", 7000),
                ("$Recycle.Bin/S-1-5-21-9-9-9-1001/$REF56.zip", 2000),
                ("$Recycle.Bin/S-1-5-18/$RGH78.tmp", 30),
            ],
        );
        assert_eq!(
            summary(&disk),
            [
                (Category::OtherRecycleBins, 9030, 3),
                (Category::RecycleBin, 401, 1),
            ]
        );
        let own = find_for(&disk, Some("s-1-5-21-1-2-3-1002"));
        assert_eq!(
            own.iter()
                .find(|f| f.category == Category::RecycleBin)
                .map(|f| f.allocated),
            Some(7000)
        );
        assert_eq!(
            find_for(&disk, None)
                .iter()
                .map(|f| (f.category, f.allocated))
                .collect::<Vec<_>>(),
            [(Category::RecycleBin, 9431)]
        );
        let elsewhere = tree(r"D:\", &[("$Recycle.Bin/S-1-5-21-9-9-9-1001/$RX.bin", 50)]);
        assert_eq!(summary(&elsewhere), [(Category::OtherRecycleBins, 50, 1)]);
        let inside = tree(
            r"C:\$Recycle.Bin\S-1-5-21-1-2-3-1001",
            &[("$RAB12.docx", 400)],
        );
        assert_eq!(summary(&inside), [(Category::RecycleBin, 400, 1)]);
        let whole_bin = tree(
            r"C:\$Recycle.Bin",
            &[
                ("S-1-5-21-1-2-3-1001/$RA.docx", 10),
                ("S-1-5-21-1-2-3-1009/$RB.docx", 20),
            ],
        );
        assert_eq!(
            summary(&whole_bin),
            [
                (Category::OtherRecycleBins, 20, 1),
                (Category::RecycleBin, 10, 1)
            ]
        );
    }

    /// Windows.old et les points de restauration sont des pistes à vérifier, pas une
    /// place à libérer « sans risque » : leur suppression empêche de revenir en arrière.
    #[test]
    fn going_back_is_lost_with_windows_old() {
        let disk = tree(r"C:\", &[("Windows.old/Windows/w", 5000)]);
        let found = find(&disk);
        let headline = headline(&found, UnitSystem::Decimal);
        assert!(!headline.contains("sans risque"), "{headline}");
        assert!(
            headline.ends_with(text::CLEAN_NO_GOING_BACK.get()),
            "{headline}"
        );
        assert_eq!(caveat(&found), Some(text::CLEAN_NO_GOING_BACK.get()));
        assert_eq!(caveat(&[]), None);
        assert!(!text::GUI_CLEAN_TOTAL.get().contains("sans risque"));
        assert!(!text::CLI_ARG_CLEANUP.get().contains("sans risque"));
    }

    #[test]
    fn a_folder_scan_finds_what_is_below_it_or_counts_itself() {
        let home = tree(
            r"C:\Users\Jean",
            &[("AppData/Local/Temp/b.tmp", 200), ("Documents/d.docx", 5)],
        );
        assert_eq!(summary(&home), [(Category::Temp, 200, 1)]);
        let temp = tree(r"C:\Windows\Temp", &[("a.tmp", 100)]);
        assert_eq!(summary(&temp), [(Category::Temp, 100, 1)]);
        let elsewhere = tree(r"D:\Photos", &[("Temp/a.jpg", 100)]);
        assert!(find(&elsewhere).is_empty());
    }

    #[test]
    fn linux_caches_trash_and_packages_are_found() {
        let disk = tree(
            "/",
            &[
                ("home/camille/.cache/thumbnails/t.png", 30),
                ("home/camille/.local/share/Trash/files/old.txt", 20),
                ("var/cache/pacman/pkg/linux.pkg.tar.zst", 500),
                ("var/log/journal/abc/system.journal", 80),
                ("home/camille/Documents/x", 1),
            ],
        );
        assert_eq!(
            summary(&disk),
            [
                (Category::PackageCache, 500, 1),
                (Category::Journal, 80, 1),
                (Category::AppCache, 30, 1),
                (Category::RecycleBin, 20, 1),
            ]
        );
    }

    #[test]
    fn windows_shortcuts_follow_the_known_places() {
        let of = |path: &str| shortcut(Path::new(path));
        assert_eq!(of(r"C:\Program Files"), Some(Shortcut::Uninstall));
        assert_eq!(
            of(r"\\?\D:\program files (x86)\Vieux\app.exe"),
            Some(Shortcut::Uninstall)
        );
        assert_eq!(of(r"C:\Windows.old"), Some(Shortcut::DiskCleanup));
        assert_eq!(of(r"C:\Windows\Temp\x.log"), Some(Shortcut::DiskCleanup));
        assert_eq!(
            of(r"C:\Users\Jean\AppData\Local\Temp"),
            Some(Shortcut::DiskCleanup)
        );
        assert_eq!(
            of(r"C:\Windows\SoftwareDistribution\Download"),
            Some(Shortcut::DiskCleanup)
        );
        assert_eq!(of(r"C:\Users\Jean\OneDrive"), Some(Shortcut::FreeUpSpace));
        assert_eq!(
            of(r"C:\Users\Jean\OneDrive - Garage Martin\Factures"),
            Some(Shortcut::FreeUpSpace)
        );
        for none in [
            r"C:\",
            r"C:\Windows",
            r"C:\Users\Jean",
            r"C:\Users\Jean\Documents\OneDrive",
            r"C:\Users\Jean\OneDrive.bak",
            r"C:\Users\Jean\OneDriveBackup\Factures",
            r"C:\Users\Jean\OneDrive-ancien",
            r"C:\Users\Public\OneDrive",
            r"C:\Users\Default\OneDrive - Garage",
            r"C:\Users\Jean\Documents\Program Files",
            r"D:\Photos\Temp",
            r"\\nas\partage\Program Files",
            "/srv/moi/.cache",
            "/root/.cache",
        ] {
            assert_eq!(of(none), None, "{none}");
        }
    }
}
