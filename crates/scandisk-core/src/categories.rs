//! Classement des fichiers par type : extension, puis catégorie (vidéos, archives,
//! messagerie Outlook…), avec les totaux et les plus gros fichiers de chaque type.
//!
//! La catégorie d'un fichier se décide dans cet ordre (voir [`Classifier`]) :
//! 1. son **nom** : mémoire virtuelle (`pagefile.sys`, `swapfile`…), bibliothèque
//!    versionnée (`libfoo.so.6`), journal tourné (`syslog.1`, `app.log.2`) ;
//! 2. le **dossier** qui le contient, à n'importe quel niveau sous le dossier détaillé :
//!    bibliothèque de jeux (Steam, Epic, GOG…), dépendances de développement
//!    (`node_modules`, `.git`…), caches et temporaires, corbeille, dossier `Windows` ; le
//!    premier trouvé en descendant s'applique à tout son contenu. Les dossiers *au-dessus*
//!    du dossier détaillé ne comptent pas : les types de `C:\Windows` ou d'une
//!    bibliothèque Steam se répartissent par extension au lieu d'un seul bloc ;
//! 3. son **extension** ;
//! 4. sans extension, dans un dossier `bin`, `sbin` ou `libexec` : programme.
//!
//! Le reste est « Autres ».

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
    Games,
    Development,
    Font,
    AppData,
    System,
    Trash,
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
    (
        Category::Games,
        &[
            "upk", "ucas", "utoc", "uasset", "umap", "ubulk", "uexp", "bnk", "wem", "vpk", "bsa",
            "ba2", "esm", "esp", "xnb", "rgss3a", "rgss2a", "unity3d", "pck", "wad", "xvag", "at9",
            "fdata", "sav",
        ],
    ),
    (
        Category::Development,
        &[
            "c", "h", "cc", "cpp", "cxx", "hpp", "hh", "hxx", "rs", "go", "py", "pyc", "pyo",
            "pyd", "java", "class", "kt", "kts", "scala", "js", "mjs", "cjs", "jsx", "tsx", "vue",
            "php", "rb", "ri", "pl", "pm", "lua", "swift", "cs", "vb", "fs", "o", "obj", "a",
            "lib", "rlib", "rmeta", "gch", "pch", "pdb", "ilk", "idb", "exp", "d", "whl", "gem",
            "crate", "inc", "s", "asm", "cmake", "mk", "ninja", "sln", "csproj", "vcxproj",
            "ipynb",
        ],
    ),
    (
        Category::Font,
        &[
            "ttf", "otf", "ttc", "woff", "woff2", "pfb", "pfm", "afm", "fon", "fnt", "pcf", "bdf",
        ],
    ),
    (
        Category::AppData,
        &[
            "json",
            "xml",
            "html",
            "htm",
            "css",
            "yaml",
            "yml",
            "toml",
            "ini",
            "cfg",
            "conf",
            "plist",
            "mo",
            "qm",
            "nls",
            "dic",
            "aff",
            "hyb",
            "traineddata",
            "gir",
            "typelib",
            "asar",
            "pak",
            "dat",
            "bin",
            "res",
            "resources",
            "mui",
            "manifest",
            "cat",
            "pri",
            "lnk",
            "desktop",
            "policy",
            "rules",
            "hwdb",
            "gresource",
            "mof",
            "admx",
            "adml",
            "msstyles",
        ],
    ),
];

/// Noms de dossiers (en minuscules) qui fixent la catégorie de tout leur contenu.
const GAME_DIRS: &[&str] = &[
    "steamapps",
    "steamlibrary",
    "epic games",
    "gog galaxy",
    "gog games",
    "riot games",
    "battle.net",
    "xboxgames",
    "ubisoft game launcher",
    "ea games",
    "origin games",
    "rockstar games",
    "games",
    ".minecraft",
    ".xlcore",
    "heroic",
    "lutris",
];
const DEV_DIRS: &[&str] = &[
    "node_modules",
    ".git",
    "__pycache__",
    ".venv",
    "venv",
    "site-packages",
    ".rustup",
    ".cargo",
    ".gradle",
    ".m2",
    ".npm",
    ".nuget",
    ".pnpm-store",
    ".tox",
];
const CACHE_DIRS: &[&str] = &[
    ".cache",
    "cache",
    "caches",
    "cache2",
    "code cache",
    "gpucache",
    "shadercache",
    "inetcache",
    "temp",
    "tmp",
    "crashdumps",
    "crash reports",
    "logs",
];
const TRASH_DIRS: &[&str] = &["$recycle.bin", ".trash", "recycler"];
/// Dossiers système, reconnus seulement à la racine d'un disque.
const SYSTEM_ROOT_DIRS: &[&str] = &[
    "windows",
    "system volume information",
    "$winreagent",
    "$windows.~bt",
    "$windows.~ws",
    "$sysreset",
    "recovery",
    "boot",
];
/// Fichiers de mémoire virtuelle et d'hibernation.
const SYSTEM_FILES: &[&str] = &[
    "pagefile.sys",
    "hiberfil.sys",
    "swapfile.sys",
    "swapfile",
    "swap.img",
];
/// Dossiers dont les fichiers sans extension sont des programmes.
const PROGRAM_DIRS: &[&str] = &["bin", "sbin", "libexec"];

impl Category {
    /// Toutes les catégories, dans l'ordre d'affichage par défaut.
    pub const ALL: [Category; 18] = [
        Category::Video,
        Category::Image,
        Category::Audio,
        Category::Archive,
        Category::Mail,
        Category::Document,
        Category::DiskImage,
        Category::Program,
        Category::Games,
        Category::Development,
        Category::Font,
        Category::AppData,
        Category::Database,
        Category::Backup,
        Category::System,
        Category::Temporary,
        Category::Trash,
        Category::Other,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Category::Video => text::CAT_VIDEO.get(),
            Category::Image => text::CAT_IMAGE.get(),
            Category::Audio => text::CAT_AUDIO.get(),
            Category::Archive => text::CAT_ARCHIVE.get(),
            Category::Mail => text::CAT_MAIL.get(),
            Category::Document => text::CAT_DOCUMENT.get(),
            Category::DiskImage => text::CAT_DISK_IMAGE.get(),
            Category::Program => text::CAT_PROGRAM.get(),
            Category::Database => text::CAT_DATABASE.get(),
            Category::Backup => text::CAT_BACKUP.get(),
            Category::Temporary => text::CAT_TEMPORARY.get(),
            Category::Games => text::CAT_GAMES.get(),
            Category::Development => text::CAT_DEVELOPMENT.get(),
            Category::Font => text::CAT_FONT.get(),
            Category::AppData => text::CAT_APP_DATA.get(),
            Category::System => text::CAT_SYSTEM.get(),
            Category::Trash => text::CAT_TRASH.get(),
            Category::Other => text::CAT_OTHER.get(),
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
            Category::Games => [0xe5, 0x48, 0x48],
            Category::Development => [0x00, 0x83, 0x8f],
            Category::Font => [0xc9, 0x8b, 0xd8],
            Category::AppData => [0xb0, 0x9a, 0x3e],
            Category::System => [0x4b, 0x6a, 0x88],
            Category::Trash => [0x9b, 0x6b, 0x5b],
            Category::Other => [0x7d, 0x86, 0x91],
        }
    }

    /// Catégorie d'une extension (minuscules, sans point). `None` = sans extension.
    pub fn of_extension(extension: Option<&str>) -> Category {
        let Some(ext) = extension else {
            return Category::Other;
        };
        if let Some(category) = TABLE
            .iter()
            .find(|(_, list)| list.contains(&ext))
            .map(|(category, _)| *category)
        {
            return category;
        }
        // « .dat0 », « .dat12 » : archives de données de jeux (Final Fantasy XIV…).
        match ext.strip_prefix("dat") {
            Some(n) if !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()) => Category::Games,
            _ => Category::Other,
        }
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

/// Catégorie imposée par un dossier nommé `name` (minuscules), dont le parent s'appelle
/// `parent` ; `at_root` : le dossier est à la racine d'un disque.
pub(crate) fn dir_category(name: &str, parent: Option<&str>, at_root: bool) -> Option<Category> {
    if TRASH_DIRS.contains(&name)
        || name.starts_with(".trash-")
        || (name == "trash" && parent == Some("share"))
    {
        Some(Category::Trash)
    } else if at_root && SYSTEM_ROOT_DIRS.contains(&name) {
        Some(Category::System)
    } else if at_root && name == "windows.old" {
        Some(Category::Backup)
    } else if GAME_DIRS.contains(&name) {
        Some(Category::Games)
    } else if DEV_DIRS.contains(&name)
        || (parent == Some("target") && matches!(name, "debug" | "release"))
    {
        Some(Category::Development)
    } else if CACHE_DIRS.contains(&name) {
        Some(Category::Temporary)
    } else {
        None
    }
}

/// Catégorie donnée par le seul nom de fichier (minuscules), avant l'extension.
pub(crate) fn name_category(name: &str) -> Option<Category> {
    if SYSTEM_FILES.contains(&name) {
        return Some(Category::System);
    }
    // « libfoo.so.6 », « libLLVM.so.20.1 » : bibliothèque partagée versionnée.
    if let Some(at) = name.find(".so.") {
        let version = &name[at + 4..];
        if !version.is_empty()
            && version
                .split('.')
                .all(|p| p.chars().all(|c| c.is_ascii_digit()))
        {
            return Some(Category::Program);
        }
    }
    // « syslog.1 », « app.log.2 », « messages.3.gz » exclu (archive).
    if name.contains(".log.") && !name.ends_with(".gz") && !name.ends_with(".xz") {
        return Some(Category::Temporary);
    }
    None
}

/// Contexte d'un dossier : catégorie imposée (héritée des ancêtres) et dossier de
/// programmes (`bin`…).
#[derive(Debug, Clone, Copy, Default)]
struct DirContext {
    forced: Option<Category>,
    programs: bool,
}

/// Classement des fichiers d'un sous-arbre, avec le contexte de chaque dossier mémorisé :
/// classer tous les fichiers reste linéaire.
#[derive(Debug)]
pub struct Classifier {
    /// Dossier détaillé : seuls les dossiers en dessous imposent une catégorie.
    scope: NodeId,
    dirs: HashMap<NodeId, DirContext>,
}

impl Default for Classifier {
    fn default() -> Classifier {
        Classifier::new(NodeId::ROOT)
    }
}

impl Classifier {
    /// Classement des fichiers sous `scope`.
    pub fn new(scope: NodeId) -> Classifier {
        Classifier {
            scope,
            dirs: HashMap::new(),
        }
    }

    /// Catégorie du fichier `id`.
    pub fn category(&mut self, tree: &Tree, id: NodeId) -> Category {
        let node = tree.get(id);
        let name = node.name().to_string_lossy().to_lowercase();
        if let Some(category) = name_category(&name) {
            return category;
        }
        let context = node
            .parent()
            .map(|p| self.context(tree, p))
            .unwrap_or_default();
        if let Some(category) = context.forced {
            return category;
        }
        let extension = extension_of(node.name());
        match Category::of_extension(extension.as_deref()) {
            Category::Other if extension.is_none() && context.programs => Category::Program,
            category => category,
        }
    }

    /// Contexte du dossier `dir` (calculé une fois, en remontant jusqu'à un dossier connu
    /// ou jusqu'au dossier détaillé).
    fn context(&mut self, tree: &Tree, dir: NodeId) -> DirContext {
        if let Some(known) = self.dirs.get(&dir) {
            return *known;
        }
        // Dossiers à calculer, du plus profond au plus haut.
        let mut chain = vec![dir];
        let mut current = dir;
        let base = loop {
            if current == self.scope {
                break None;
            }
            match tree.get(current).parent() {
                Some(parent) => {
                    if let Some(known) = self.dirs.get(&parent) {
                        break Some((parent, *known));
                    }
                    chain.push(parent);
                    current = parent;
                }
                None => break None,
            }
        };
        let (mut context, mut parent) = match base {
            Some((parent, known)) => (known, parent),
            None => {
                // Le dossier détaillé (ou la racine) : aucune catégorie imposée.
                let top = chain.pop().unwrap_or(dir);
                let context = DirContext {
                    forced: None,
                    programs: PROGRAM_DIRS.contains(&dir_name(tree, top).as_str()),
                };
                self.dirs.insert(top, context);
                (context, top)
            }
        };
        for &id in chain.iter().rev() {
            let name = dir_name(tree, id);
            let at_root = parent == NodeId::ROOT && is_drive_root(tree.root_path());
            let parent_name = dir_name(tree, parent);
            context = DirContext {
                forced: context
                    .forced
                    .or_else(|| dir_category(&name, Some(&parent_name), at_root)),
                programs: PROGRAM_DIRS.contains(&name.as_str()),
            };
            self.dirs.insert(id, context);
            parent = id;
        }
        context
    }
}

/// Nom d'un dossier en minuscules (pour la racine, dont le nom est le chemin complet :
/// son dernier élément).
fn dir_name(tree: &Tree, id: NodeId) -> String {
    if id == NodeId::ROOT {
        tree.root_path()
            .file_name()
            .map(|n| n.to_string_lossy().to_lowercase())
            .unwrap_or_default()
    } else {
        tree.get(id).name().to_string_lossy().to_lowercase()
    }
}

/// Racine d'un disque : `/`, `C:\\`.
fn is_drive_root(path: &Path) -> bool {
    path.parent().is_none()
}

/// Catégorie d'un seul fichier (sans mémoire : pour quelques fichiers affichés).
pub fn category_of(tree: &Tree, id: NodeId) -> Category {
    Classifier::default().category(tree, id)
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
    let mut classifier = Classifier::new(root);
    let mut by_ext: HashMap<(Category, Option<String>), TypeTotal> = HashMap::new();
    let mut total = TypeTotal::default();
    for id in tree.descendants(root) {
        let node = tree.get(id);
        if !counted_file(node) {
            continue;
        }
        total.add(node);
        let category = classifier.category(tree, id);
        by_ext
            .entry((category, extension_of(node.name())))
            .or_default()
            .add(node);
    }

    let mut by_cat: HashMap<Category, CategoryStat> = HashMap::new();
    for ((category, extension), ext_total) in by_ext {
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

/// Les `n` plus gros fichiers d'un type sous `root`, du plus gros au plus petit.
pub fn largest_files_of_type(
    tree: &Tree,
    root: NodeId,
    filter: &TypeFilter,
    n: usize,
    kind: SizeKind,
) -> Vec<NodeId> {
    let mut classifier = Classifier::new(root);
    largest_files_where(tree, root, n, kind, |id, node| match filter {
        TypeFilter::Category(category) => classifier.category(tree, id) == *category,
        TypeFilter::Extension(wanted) => extension_of(node.name()) == *wanted,
    })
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
    fn names_and_folders_refine_the_category() {
        assert_eq!(name_category("pagefile.sys"), Some(Category::System));
        assert_eq!(name_category("libllvm.so.20.1"), Some(Category::Program));
        assert_eq!(name_category("libfoo.so.6"), Some(Category::Program));
        assert_eq!(name_category("libfoo.so.old"), None);
        assert_eq!(name_category("syslog.log.1"), Some(Category::Temporary));
        assert_eq!(name_category("rapport.pdf"), None);
        assert_eq!(Category::of_extension(Some("dat0")), Category::Games);
        assert_eq!(Category::of_extension(Some("data")), Category::Other);

        assert_eq!(
            dir_category("steamapps", None, false),
            Some(Category::Games)
        );
        assert_eq!(
            dir_category("node_modules", None, false),
            Some(Category::Development)
        );
        assert_eq!(
            dir_category("debug", Some("target"), false),
            Some(Category::Development)
        );
        assert_eq!(dir_category("debug", Some("logs"), false), None);
        assert_eq!(
            dir_category(".cache", None, false),
            Some(Category::Temporary)
        );
        assert_eq!(
            dir_category("$recycle.bin", None, true),
            Some(Category::Trash)
        );
        assert_eq!(
            dir_category("trash", Some("share"), false),
            Some(Category::Trash)
        );
        // « Windows » n'est le dossier système qu'à la racine d'un disque.
        assert_eq!(dir_category("windows", None, true), Some(Category::System));
        assert_eq!(dir_category("windows", Some("docs"), false), None);
        assert_eq!(
            dir_category("windows.old", None, true),
            Some(Category::Backup)
        );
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
