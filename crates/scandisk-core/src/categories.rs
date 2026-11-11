//! Classement des fichiers par type : extension, puis catégorie (vidéos, archives,
//! messagerie Outlook…), avec les totaux et les plus gros fichiers de chaque type.

use std::collections::HashMap;
use std::ffi::OsStr;
use std::path::Path;

use crate::analysis::{SizeKind, counted_file, largest_files_where};
use crate::model::{Node, NodeId, Tree};
use crate::text;

/// Longueur maximale d'une extension reconnue ; au-delà (« fichier.ma_super_note »),
/// le fichier est classé « sans extension ».
const MAX_EXTENSION_LEN: usize = 12;

/// Catégorie de fichiers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Category {
    Video,
    Image,
    Audio,
    Archive,
    Mail,
    Document,
    DiskImage,
    Program,
    Database,
    Backup,
    Temporary,
    Other,
}

/// Extensions de chaque catégorie (en minuscules, sans le point).
const TABLE: &[(Category, &[&str])] = &[
    (
        Category::Video,
        &[
            "mp4", "mkv", "avi", "mov", "wmv", "flv", "webm", "m4v", "mpg", "mpeg", "ts", "m2ts",
            "mts", "3gp", "vob", "ogv", "bk2",
        ],
    ),
    (
        Category::Image,
        &[
            "jpg", "jpeg", "png", "gif", "bmp", "tif", "tiff", "webp", "heic", "heif", "avif",
            "raw", "cr2", "cr3", "nef", "arw", "dng", "orf", "rw2", "svg", "psd", "xcf", "ico",
        ],
    ),
    (
        Category::Audio,
        &[
            "mp3", "flac", "wav", "aac", "ogg", "oga", "opus", "m4a", "wma", "aiff", "aif", "alac",
            "ape", "mid", "midi",
        ],
    ),
    (
        Category::Archive,
        &[
            "zip", "rar", "7z", "tar", "gz", "tgz", "bz2", "tbz2", "xz", "txz", "zst", "lz4",
            "lzma", "cab", "arj", "lzh", "z", "cpio", "zipx",
        ],
    ),
    (
        Category::Mail,
        &[
            "pst", "ost", "msg", "eml", "mbox", "mbx", "dbx", "nsf", "olm", "emlx", "msf",
        ],
    ),
    (
        Category::Document,
        &[
            "pdf", "doc", "docx", "docm", "xls", "xlsx", "xlsm", "xlsb", "ppt", "pptx", "pptm",
            "odt", "ods", "odp", "odg", "rtf", "txt", "csv", "md", "epub", "mobi", "one", "pub",
            "vsd", "vsdx", "xps", "pages", "numbers", "key",
        ],
    ),
    (
        Category::DiskImage,
        &[
            "iso", "img", "vhd", "vhdx", "vmdk", "vdi", "qcow2", "qcow", "dmg", "wim", "esd",
            "swm", "avhdx", "vmem", "vmsn", "nvram", "ova", "ovf",
        ],
    ),
    (
        Category::Program,
        &[
            "exe",
            "dll",
            "msi",
            "msp",
            "msu",
            "sys",
            "so",
            "dylib",
            "appimage",
            "deb",
            "rpm",
            "apk",
            "jar",
            "msix",
            "msixbundle",
            "appx",
            "appxbundle",
            "pkg",
            "flatpak",
            "snap",
        ],
    ),
    (
        Category::Database,
        &[
            "db", "sqlite", "sqlite3", "mdb", "accdb", "sql", "mdf", "ndf", "ldf", "edb", "dbf",
            "frm", "ibd", "myd",
        ],
    ),
    (
        Category::Backup,
        &[
            "bak", "bkf", "tib", "tibx", "vbk", "vib", "vrb", "old", "backup", "bck", "gho", "spf",
            "mrimg", "adi",
        ],
    ),
    (
        Category::Temporary,
        &[
            "tmp",
            "temp",
            "log",
            "dmp",
            "mdmp",
            "etl",
            "evtx",
            "cache",
            "crdownload",
            "part",
            "partial",
            "chk",
            "swp",
            "trace",
        ],
    ),
];

impl Category {
    /// Toutes les catégories, dans l'ordre d'affichage par défaut.
    pub const ALL: [Category; 12] = [
        Category::Video,
        Category::Image,
        Category::Audio,
        Category::Archive,
        Category::Mail,
        Category::Document,
        Category::DiskImage,
        Category::Program,
        Category::Database,
        Category::Backup,
        Category::Temporary,
        Category::Other,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Category::Video => text::CAT_VIDEO,
            Category::Image => text::CAT_IMAGE,
            Category::Audio => text::CAT_AUDIO,
            Category::Archive => text::CAT_ARCHIVE,
            Category::Mail => text::CAT_MAIL,
            Category::Document => text::CAT_DOCUMENT,
            Category::DiskImage => text::CAT_DISK_IMAGE,
            Category::Program => text::CAT_PROGRAM,
            Category::Database => text::CAT_DATABASE,
            Category::Backup => text::CAT_BACKUP,
            Category::Temporary => text::CAT_TEMPORARY,
            Category::Other => text::CAT_OTHER,
        }
    }

    /// Couleur associée (RGB), partagée par l'interface et le rapport HTML : assez
    /// saturée pour rester lisible en thème clair comme sombre.
    pub fn rgb(self) -> [u8; 3] {
        match self {
            Category::Video => [0xf0, 0x6a, 0x2a],
            Category::Image => [0xe0, 0x4f, 0x8a],
            Category::Audio => [0xa8, 0x5c, 0xe0],
            Category::Archive => [0xf2, 0xa9, 0x1c],
            Category::Mail => [0x2f, 0x86, 0xe0],
            Category::Document => [0x3d, 0xb0, 0x5c],
            Category::DiskImage => [0x6e, 0x6a, 0xe8],
            Category::Program => [0x26, 0xa6, 0x9a],
            Category::Database => [0x8c, 0xb8, 0x2a],
            Category::Backup => [0xc2, 0x7c, 0x4e],
            Category::Temporary => [0x9a, 0xa3, 0xad],
            Category::Other => [0x7d, 0x86, 0x91],
        }
    }

    /// Catégorie d'une extension (minuscules, sans point). `None` = sans extension.
    pub fn of_extension(extension: Option<&str>) -> Category {
        let Some(ext) = extension else {
            return Category::Other;
        };
        TABLE
            .iter()
            .find(|(_, list)| list.contains(&ext))
            .map_or(Category::Other, |(category, _)| *category)
    }
}

/// Extension d'un nom de fichier, en minuscules (`None` : pas d'extension, fichier
/// caché du type « .bashrc », ou extension anormalement longue).
pub fn extension_of(name: &OsStr) -> Option<String> {
    let ext = Path::new(name).extension()?.to_string_lossy();
    if ext.is_empty() || ext.chars().count() > MAX_EXTENSION_LEN {
        return None;
    }
    Some(ext.to_lowercase())
}

/// Totaux d'un ensemble de fichiers.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TypeTotal {
    pub logical: u64,
    pub allocated: u64,
    pub files: u64,
}

impl TypeTotal {
    fn add(&mut self, node: &Node) {
        self.logical += node.logical;
        self.allocated += node.allocated;
        self.files += 1;
    }

    pub fn size(&self, kind: SizeKind) -> u64 {
        match kind {
            SizeKind::Logical => self.logical,
            SizeKind::Allocated => self.allocated,
        }
    }
}

/// Totaux d'une extension.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtensionStat {
    /// `None` : fichiers sans extension.
    pub extension: Option<String>,
    pub total: TypeTotal,
}

/// Totaux d'une catégorie et détail de ses extensions (triées par taille décroissante).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CategoryStat {
    pub category: Category,
    pub total: TypeTotal,
    pub extensions: Vec<ExtensionStat>,
}

/// Répartition des fichiers d'un sous-arbre par type.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TypeStats {
    /// Catégories non vides, triées par taille décroissante.
    pub categories: Vec<CategoryStat>,
    /// Total de tous les fichiers comptés.
    pub total: TypeTotal,
}

/// Répartition par type des fichiers sous `root`, triée selon `kind`.
pub fn type_stats(tree: &Tree, root: NodeId, kind: SizeKind) -> TypeStats {
    let mut by_ext: HashMap<Option<String>, TypeTotal> = HashMap::new();
    let mut total = TypeTotal::default();
    for id in tree.descendants(root) {
        let node = tree.get(id);
        if !counted_file(node) {
            continue;
        }
        total.add(node);
        by_ext
            .entry(extension_of(node.name()))
            .or_default()
            .add(node);
    }

    let mut by_cat: HashMap<Category, CategoryStat> = HashMap::new();
    for (extension, ext_total) in by_ext {
        let category = Category::of_extension(extension.as_deref());
        let stat = by_cat.entry(category).or_insert_with(|| CategoryStat {
            category,
            total: TypeTotal::default(),
            extensions: Vec::new(),
        });
        stat.total.logical += ext_total.logical;
        stat.total.allocated += ext_total.allocated;
        stat.total.files += ext_total.files;
        stat.extensions.push(ExtensionStat {
            extension,
            total: ext_total,
        });
    }

    let mut categories: Vec<CategoryStat> = by_cat.into_values().collect();
    for cat in &mut categories {
        cat.extensions.sort_by(|a, b| {
            b.total
                .size(kind)
                .cmp(&a.total.size(kind))
                .then_with(|| a.extension.cmp(&b.extension))
        });
    }
    categories.sort_by(|a, b| {
        b.total
            .size(kind)
            .cmp(&a.total.size(kind))
            .then_with(|| a.category.cmp(&b.category))
    });
    TypeStats { categories, total }
}

/// Sélection d'un type de fichiers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypeFilter {
    Category(Category),
    /// Extension précise (`None` : sans extension).
    Extension(Option<String>),
}

impl TypeFilter {
    pub fn matches(&self, name: &OsStr) -> bool {
        let ext = extension_of(name);
        match self {
            TypeFilter::Category(category) => Category::of_extension(ext.as_deref()) == *category,
            TypeFilter::Extension(wanted) => ext == *wanted,
        }
    }
}

/// Les `n` plus gros fichiers d'un type sous `root`, du plus gros au plus petit.
pub fn largest_files_of_type(
    tree: &Tree,
    root: NodeId,
    filter: &TypeFilter,
    n: usize,
    kind: SizeKind,
) -> Vec<NodeId> {
    largest_files_where(tree, root, n, kind, |node| filter.matches(node.name()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extensions() {
        assert_eq!(extension_of(OsStr::new("Boîte.PST")), Some("pst".into()));
        assert_eq!(
            extension_of(OsStr::new("archive.tar.gz")),
            Some("gz".into())
        );
        assert_eq!(extension_of(OsStr::new(".bashrc")), None);
        assert_eq!(extension_of(OsStr::new("LISEZMOI")), None);
        assert_eq!(
            extension_of(OsStr::new("note.une_extension_tres_longue")),
            None
        );
    }

    #[test]
    fn categories() {
        assert_eq!(Category::of_extension(Some("pst")), Category::Mail);
        assert_eq!(Category::of_extension(Some("ost")), Category::Mail);
        assert_eq!(Category::of_extension(Some("7z")), Category::Archive);
        assert_eq!(Category::of_extension(Some("vhdx")), Category::DiskImage);
        assert_eq!(Category::of_extension(Some("mkv")), Category::Video);
        assert_eq!(Category::of_extension(Some("inconnue")), Category::Other);
        assert_eq!(Category::of_extension(None), Category::Other);
    }

    #[test]
    fn every_extension_belongs_to_one_category() {
        let mut seen = std::collections::HashSet::new();
        for (_, list) in TABLE {
            for ext in *list {
                assert!(seen.insert(*ext), "extension en double : {ext}");
                assert_eq!(ext.to_lowercase(), *ext);
            }
        }
    }
}
