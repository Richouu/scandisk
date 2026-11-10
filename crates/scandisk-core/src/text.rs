//! Toutes les chaînes affichées à l'utilisateur, regroupées pour une traduction future.
//!
//! Les identifiants techniques non traduits (clés JSON, indicateurs JSON) restent dans
//! les modules qui les produisent.

// --- Unités -----------------------------------------------------------------------

pub const UNITS_BINARY: &[&str] = &["o", "Kio", "Mio", "Gio", "Tio", "Pio", "Eio"];
pub const UNITS_DECIMAL: &[&str] = &["o", "Ko", "Mo", "Go", "To", "Po", "Eo"];

// --- Erreurs du moteur ---------------------------------------------------------------

pub const ERR_ROOT_UNREADABLE: &str = "Impossible de lire";
pub const ERR_NOT_A_DIRECTORY: &str = "n'est pas un dossier";
pub const ERR_THREAD: &str = "Impossible de démarrer le thread de scan";

// --- Types et indicateurs d'éléments -------------------------------------------------

pub const KIND_DIR: &str = "Dossier";
pub const KIND_FILE: &str = "Fichier";
pub const KIND_LINK: &str = "Lien";

pub const FLAG_LINK: &str = "lien";
pub const FLAG_ERROR: &str = "erreur d'accès";
pub const FLAG_MOUNT_POINT: &str = "point de montage";
pub const FLAG_HARDLINK_DUP: &str = "lien dur déjà compté";
pub const FLAG_CLOUD: &str = "en ligne uniquement";
pub const FLAG_SKIPPED: &str = "ignoré";

// --- Export CSV ----------------------------------------------------------------------

pub const CSV_HEADERS: [&str; 9] = [
    "Chemin",
    "Type",
    "Profondeur",
    "Taille (octets)",
    "Allouée (octets)",
    "Fichiers",
    "Dossiers",
    "Dernière modification",
    "Indicateurs",
];

// --- CLI -----------------------------------------------------------------------------

pub const CLI_ABOUT: &str = "ScanDisk — analyse de l'occupation disque (taille logique et allouée, \
liens durs comptés une fois, sans suivre les liens ni changer de système de fichiers).";
pub const CLI_ARG_PATH: &str = "Dossier à analyser";
pub const CLI_ARG_DEPTH: &str = "Profondeur de l'arborescence affichée (et exportée si précisée)";
pub const CLI_ARG_TOP: &str = "Nombre de plus gros fichiers à lister (0 = aucun)";
pub const CLI_ARG_JSON: &str = "Exporter l'arbre en JSON dans ce fichier (« - » = sortie standard)";
pub const CLI_ARG_CSV: &str = "Exporter l'arbre en CSV dans ce fichier (« - » = sortie standard)";
pub const CLI_ARG_ONE_FS: &str = "Rester sur le même système de fichiers (comportement par défaut)";
pub const CLI_ARG_CROSS: &str =
    "Traverser les points de montage (hors montages réseau et /proc, /sys, /dev, /run)";
pub const CLI_ARG_FOLLOW: &str =
    "Suivre les liens symboliques et jonctions (avec protection anti-boucle)";
pub const CLI_ARG_DECIMAL: &str =
    "Unités décimales (Ko, Mo, Go) au lieu de binaires (Kio, Mio, Gio)";
pub const CLI_ARG_ALLOCATED: &str = "Trier selon la taille allouée plutôt que la taille logique";
pub const CLI_ARG_THREADS: &str = "Nombre de threads (0 = nombre de cœurs)";
pub const CLI_ARG_ERRORS: &str = "Lister les éléments inaccessibles";
pub const CLI_ARG_QUIET: &str = "Ne pas afficher la progression";

pub const CLI_HEADER_SIZE: &str = "Taille";
pub const CLI_HEADER_ALLOCATED: &str = "Allouée";
pub const CLI_HEADER_PERCENT: &str = "% parent";
pub const CLI_HEADER_FILES: &str = "Fichiers";
pub const CLI_HEADER_DIRS: &str = "Dossiers";
pub const CLI_HEADER_NAME: &str = "Nom";

pub const CLI_SUMMARY_ROOT: &str = "Dossier";
pub const CLI_SUMMARY_SIZE: &str = "Taille";
pub const CLI_SUMMARY_ALLOCATED: &str = "Allouée";
pub const CLI_SUMMARY_CONTENT: &str = "Contenu";
pub const CLI_SUMMARY_DURATION: &str = "Durée";
pub const CLI_SUMMARY_ERRORS: &str = "Erreurs d'accès";
pub const CLI_FILES: &str = "fichiers";
pub const CLI_DIRS: &str = "dossiers";
pub const CLI_ITEMS_PER_SEC: &str = "éléments/s";
pub const CLI_CANCELLED: &str = "Scan interrompu : résultats partiels.";
pub const CLI_TOP_TITLE: &str = "Plus gros fichiers";
pub const CLI_ERRORS_TITLE: &str = "Éléments inaccessibles";
pub const CLI_ERRORS_HINT: &str = "(relancer avec --show-errors pour les lister)";
pub const CLI_EXPORT_DONE: &str = "Export écrit dans";
pub const CLI_EXPORT_FAILED: &str = "Échec de l'export vers";
pub const CLI_PROGRESS_ITEMS: &str = "éléments";
