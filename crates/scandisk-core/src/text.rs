//! Toutes les chaînes affichées à l'utilisateur, en français et en anglais. Le test
//! `tests/text_keys.rs` vérifie que chaque texte a ses deux versions.
//!
//! Les identifiants techniques non traduits (clés JSON, indicateurs JSON) restent dans
//! les modules qui les produisent.

pub use crate::lang::{Tr, TrList};

// --- Unités -----------------------------------------------------------------------

pub static UNITS_BINARY: TrList = TrList::new(
    &["o", "Kio", "Mio", "Gio", "Tio", "Pio", "Eio"],
    &["B", "KiB", "MiB", "GiB", "TiB", "PiB", "EiB"],
);
pub static UNITS_DECIMAL: TrList = TrList::new(
    &["o", "Ko", "Mo", "Go", "To", "Po", "Eo"],
    &["B", "kB", "MB", "GB", "TB", "PB", "EB"],
);

// --- Ponctuation et nombres ------------------------------------------------------------

/// Entre un libellé et sa valeur : espace avant le deux-points en français seulement.
pub static COLON: Tr = Tr::new(" : ", ": ");
pub static SEMICOLON: Tr = Tr::new(" ; ", "; ");
pub static QUESTION_MARK: Tr = Tr::new(" ?", "?");
pub static PERCENT_SIGN: Tr = Tr::new(" %", "%");
pub static DECIMAL_POINT: Tr = Tr::new(",", ".");
pub static THOUSANDS_SEPARATOR: Tr = Tr::new(" ", ",");
/// Séparateur des colonnes CSV : celui qu'Excel attend dans chaque langue.
pub static CSV_SEPARATOR: Tr = Tr::new(";", ",");

// --- Erreurs du moteur ---------------------------------------------------------------

pub static ERR_ROOT_UNREADABLE: Tr = Tr::new("Impossible de lire", "Cannot read");
pub static ERR_NOT_A_DIRECTORY: Tr = Tr::new("n'est pas un dossier", "is not a folder");
pub static ERR_THREAD: Tr = Tr::new(
    "Impossible de démarrer l'analyse",
    "Could not start the scan",
);
pub static SMB_INCOMPLETE: Tr = Tr::new(
    "adresse incomplète ou invalide : il faut smb://serveur/partage[/dossier], sans « .. »",
    "incomplete or invalid address: smb://server/share[/folder] is required, without “..”",
);
pub static SMB_NOT_OPEN: Tr = Tr::new(
    "partage non ouvert. Ouvrez-le d'abord dans le gestionnaire de fichiers (Dolphin, Fichiers, Nemo…), puis relancez ScanDisk.",
    "share not open. Open it first in the file manager (Dolphin, Files, Nemo…), then start ScanDisk again.",
);

// --- Types et indicateurs d'éléments -------------------------------------------------

pub static KIND_DIR: Tr = Tr::new("Dossier", "Folder");
pub static KIND_FILE: Tr = Tr::new("Fichier", "File");
pub static KIND_LINK: Tr = Tr::new("Lien", "Link");

pub static FLAG_LINK: Tr = Tr::new("lien", "link");
pub static FLAG_ERROR: Tr = Tr::new("erreur d'accès", "access error");
pub static FLAG_MOUNT_POINT: Tr = Tr::new("point de montage", "mount point");
pub static FLAG_HARDLINK_DUP: Tr = Tr::new("lien dur déjà compté", "hard link already counted");
pub static FLAG_CLOUD: Tr = Tr::new("en ligne uniquement", "online-only");
pub static FLAG_SKIPPED: Tr = Tr::new("ignoré", "skipped");

// --- Fichiers et dossiers système expliqués --------------------------------------------

pub static EXPLAIN_PAGEFILE: Tr = Tr::new(
    "Fichier d'échange de Windows (mémoire virtuelle). Ne pas le supprimer : sa taille se règle dans Paramètres système avancés › Performances › Mémoire virtuelle.",
    "Windows paging file (virtual memory). Do not delete it: its size is set in Advanced system settings › Performance › Virtual memory.",
);
pub static EXPLAIN_SWAPFILE: Tr = Tr::new(
    "Fichier d'échange des applications du Microsoft Store, géré par Windows avec pagefile.sys. Ne pas le supprimer.",
    "Paging file for Microsoft Store apps, managed by Windows together with pagefile.sys. Do not delete it.",
);
pub static EXPLAIN_HIBERFIL: Tr = Tr::new(
    "Mise en veille prolongée et démarrage rapide : copie de la mémoire vive. Pour le retirer, « powercfg /hibernate off » dans une invite de commandes en administrateur (le démarrage rapide disparaît aussi).",
    "Hibernation and fast startup: a copy of the memory. To remove it, run “powercfg /hibernate off” in an administrator command prompt (fast startup goes away too).",
);
pub static EXPLAIN_WINSXS: Tr = Tr::new(
    "Magasin des composants de Windows (mises à jour, réparations). Sa taille est surestimée : beaucoup de fichiers sont des liens durs vers Windows. Ne rien y supprimer à la main ; pour le réduire, Nettoyage de disque › Nettoyer les fichiers système.",
    "Windows component store (updates, repairs). Its size is overstated: many files are hard links into Windows. Do not delete anything in it by hand; to shrink it, use Disk Cleanup › Clean up system files.",
);
pub static EXPLAIN_WINDOWS_OLD: Tr = Tr::new(
    "Ancienne installation de Windows, gardée après une mise à niveau pour pouvoir revenir en arrière. Se supprime par Nettoyage de disque › Nettoyer les fichiers système › Installations précédentes de Windows.",
    "Previous Windows installation, kept after an upgrade so that you can go back. Remove it with Disk Cleanup › Clean up system files › Previous Windows installation(s).",
);
pub static EXPLAIN_RECYCLE_BIN: Tr = Tr::new(
    "Corbeille de tous les comptes du PC. Se vide depuis la Corbeille de chaque compte, ou par Nettoyage de disque.",
    "Recycle Bin of every account on the PC. Empty it from each account's Recycle Bin, or with Disk Cleanup.",
);
pub static EXPLAIN_SYSTEM_VOLUME: Tr = Tr::new(
    "Points de restauration et index de Windows. L'accès est refusé même en administrateur, c'est normal. Pour réduire en gardant le point le plus récent : Nettoyage de disque › Nettoyer les fichiers système › Autres options › Restauration du système et clichés instantanés. Protection du système › Configurer › Supprimer efface, lui, tous les points du lecteur.",
    "Windows restore points and index. Access is denied even to administrators; this is normal. To reduce it while keeping the most recent point: Disk Cleanup › Clean up system files › More Options › System Restore and Shadow Copies. System Protection › Configure › Delete removes every restore point on the drive.",
);

// --- Export CSV ----------------------------------------------------------------------

pub static CSV_HEADERS: TrList = TrList::new(
    &[
        "Chemin",
        "Type",
        "Profondeur",
        "Taille (octets)",
        "Allouée (octets)",
        "Fichiers",
        "Dossiers",
        "Dernière modification",
        "Indicateurs",
        "Ordinateur",
        "Session",
    ],
    &[
        "Path",
        "Type",
        "Depth",
        "Size (bytes)",
        "Allocated (bytes)",
        "Files",
        "Folders",
        "Last modified",
        "Flags",
        "Computer",
        "Session",
    ],
);

// --- Poste et session de l'analyse ---------------------------------------------------

pub static MACHINE_COMPUTER: Tr = Tr::new("Ordinateur", "Computer");
pub static MACHINE_SESSION: Tr = Tr::new("Session", "Session");
/// Client à qui le rapport est remis (en tête des rapports HTML et PDF).
pub static REPORT_CLIENT: Tr = Tr::new("Client", "Client");
pub static MACHINE_UNKNOWN_COMPUTER: Tr = Tr::new("inconnu", "unknown");
pub static MACHINE_UNKNOWN_SESSION: Tr = Tr::new("inconnue", "unknown");
pub static MACHINE_RUN_AS: Tr = Tr::new("analyse lancée en tant que", "scan run as");

// --- CLI -----------------------------------------------------------------------------

pub static CLI_ABOUT: Tr = Tr::new(
    "ScanDisk — analyse de l'occupation disque (taille logique et allouée, \
liens durs comptés une fois, sans suivre les liens ni changer de système de fichiers).",
    "ScanDisk — disk usage analyzer (logical and allocated size, hard links counted once, without following links or crossing file systems).",
);
pub static CLI_ARG_PATH: Tr = Tr::new(
    "Dossier à analyser, ou partage smb://serveur/partage",
    "Folder to scan, or smb://server/share",
);
pub static CLI_ARG_DEPTH: Tr = Tr::new(
    "Profondeur de l'arborescence affichée (et exportée si précisée)",
    "Depth of the tree shown (and exported, if given)",
);
pub static CLI_ARG_TOP: Tr = Tr::new(
    "Nombre de plus gros fichiers à lister (0 = aucun)",
    "Number of largest files to list (0 = none)",
);
pub static CLI_ARG_JSON: Tr = Tr::new(
    "Exporter l'arbre en JSON dans ce fichier (« - » = sortie standard)",
    "Export the tree as JSON to this file (“-” = standard output)",
);
pub static CLI_ARG_CSV: Tr = Tr::new(
    "Exporter l'arbre en CSV dans ce fichier (« - » = sortie standard)",
    "Export the tree as CSV to this file (“-” = standard output)",
);
pub static CLI_ARG_ONE_FS: Tr = Tr::new(
    "Rester sur le même système de fichiers (comportement par défaut)",
    "Stay on the same file system (default behavior)",
);
pub static CLI_ARG_CROSS: Tr = Tr::new(
    "Traverser les points de montage (hors montages réseau et /proc, /sys, /dev, /run)",
    "Cross mount points (except network mounts and /proc, /sys, /dev, /run)",
);
pub static CLI_ARG_FOLLOW: Tr = Tr::new(
    "Suivre les liens symboliques et jonctions (avec protection anti-boucle)",
    "Follow symbolic links and junctions (with loop protection)",
);
pub static CLI_ARG_DECIMAL: Tr = Tr::new(
    "Unités décimales (Ko, Mo, Go) au lieu de binaires (Kio, Mio, Gio)",
    "Decimal units (kB, MB, GB) instead of binary units (KiB, MiB, GiB)",
);
pub static CLI_ARG_ALLOCATED: Tr = Tr::new(
    "Trier selon la taille allouée plutôt que la taille logique",
    "Sort by allocated size rather than logical size",
);
pub static CLI_ARG_THREADS: Tr = Tr::new(
    "Nombre de threads (0 = nombre de cœurs)",
    "Number of threads (0 = number of cores)",
);
pub static CLI_ARG_ERRORS: Tr = Tr::new(
    "Lister les éléments inaccessibles",
    "List items that could not be accessed",
);
pub static CLI_ARG_QUIET: Tr = Tr::new("Ne pas afficher la progression", "Do not show progress");
pub static CLI_ARG_LANG: Tr = Tr::new(
    "Langue de l'affichage, fr ou en (par défaut, celle du système). Les codes de sortie et le JSON sont les mêmes dans les deux langues",
    "Display language, fr or en (default: the system language). Exit codes and JSON are the same in both languages",
);

pub static CLI_HEADER_SIZE: Tr = Tr::new("Taille", "Size");
pub static CLI_HEADER_ALLOCATED: Tr = Tr::new("Allouée", "Allocated");
pub static CLI_HEADER_ONLINE: Tr = Tr::new("En ligne", "Online");
pub static CLI_HEADER_PERCENT: Tr = Tr::new("% parent", "% parent");
pub static CLI_HEADER_FILES: Tr = Tr::new("Fichiers", "Files");
pub static CLI_HEADER_DIRS: Tr = Tr::new("Dossiers", "Folders");
pub static CLI_HEADER_NAME: Tr = Tr::new("Nom", "Name");

pub static CLI_ERROR: Tr = Tr::new("Erreur :", "Error:");
pub static CLI_IO_NOT_FOUND: Tr = Tr::new("introuvable", "not found");
pub static CLI_IO_DENIED: Tr = Tr::new("accès refusé", "access denied");
pub static CLI_IO_EXISTS: Tr = Tr::new("existe déjà", "already exists");
pub static CLI_IO_READ_ONLY: Tr = Tr::new("support en lecture seule", "read-only media");
pub static CLI_IO_FULL: Tr = Tr::new("plus de place sur le support", "no space left on the media");
pub static CLI_SUMMARY_ROOT: Tr = Tr::new("Dossier", "Folder");
pub static CLI_SUMMARY_SIZE: Tr = Tr::new("Taille", "Size");
pub static CLI_SUMMARY_ALLOCATED: Tr = Tr::new("Allouée", "Allocated");
pub static CLI_SUMMARY_ONLINE: Tr = Tr::new("En ligne", "Online");
pub static CLI_ONLINE_HINT: Tr = Tr::new(
    "(fichiers en ligne uniquement, OneDrive… : comptés dans la taille, mais pas sur le disque)",
    "(online-only files, OneDrive…: counted in the size, but not on the disk)",
);
pub static CLI_SUMMARY_CONTENT: Tr = Tr::new("Contenu", "Content");
pub static CLI_SUMMARY_DURATION: Tr = Tr::new("Durée", "Duration");
pub static CLI_SUMMARY_ERRORS: Tr = Tr::new("Erreurs d'accès", "Access errors");
pub static CLI_FILES: Tr = Tr::new("fichiers", "files");
pub static CLI_DIRS: Tr = Tr::new("dossiers", "folders");
/// Singuliers des compteurs (voir [`plural`]).
pub static FILE_ONE: Tr = Tr::new("fichier", "file");
pub static DIR_ONE: Tr = Tr::new("dossier", "folder");
pub static ITEM_ONE: Tr = Tr::new("élément", "item");
pub static TYPE_ONE: Tr = Tr::new("type", "type");
pub static GUI_SEARCH_RESULT_ONE: Tr = Tr::new("fichier correspond", "file matches");
pub static GUI_CHECK_COMPARED_ONE: Tr = Tr::new("fichier comparé", "file compared");
pub static CLI_ITEMS_PER_SEC: Tr = Tr::new("éléments/s", "items/s");
pub static CLI_CANCELLED: Tr = Tr::new(
    "Analyse interrompue : résultats partiels.",
    "Scan interrupted: partial results.",
);
pub static CLI_TOP_TITLE: Tr = Tr::new("Plus gros fichiers", "Largest files");
pub static CLI_ERRORS_TITLE: Tr =
    Tr::new("Éléments inaccessibles", "Items that could not be accessed");
pub static CLI_ERRORS_HINT: Tr = Tr::new(
    "(relancer avec --show-errors pour les lister)",
    "(run again with --show-errors to list them)",
);
pub static CLI_EXPORT_DONE: Tr = Tr::new("Export écrit dans", "Export written to");
pub static CLI_EXPORT_FAILED: Tr = Tr::new("Échec de l'export vers", "Could not export to");
pub static CLI_PROGRESS_ITEMS: Tr = Tr::new("éléments", "items");

// --- Interface graphique ------------------------------------------------------------

pub static GUI_APP_TITLE: Tr = Tr::new("ScanDisk", "ScanDisk");
pub static GUI_PICK_FOLDER: Tr = Tr::new("Analyser un dossier…", "Scan a folder…");
pub static GUI_PICK_TITLE: Tr =
    Tr::new("Choisir le dossier à analyser", "Choose the folder to scan");
pub static GUI_DRIVES: Tr = Tr::new("Lecteurs", "Drives");
pub static GUI_RESCAN_ALL: Tr = Tr::new("Réanalyser", "Rescan");
pub static GUI_CANCEL: Tr = Tr::new("Annuler", "Cancel");
pub static GUI_MENU_OPTIONS: Tr = Tr::new("Options", "Options");
pub static GUI_OPT_FOLLOW: Tr = Tr::new(
    "Suivre les liens symboliques et jonctions",
    "Follow symbolic links and junctions",
);
pub static GUI_OPT_CROSS: Tr = Tr::new("Traverser les points de montage", "Cross mount points");
pub static GUI_OPT_BINARY: Tr = Tr::new(
    "Unités binaires (Kio, Mio, Gio)",
    "Binary units (KiB, MiB, GiB)",
);
pub static GUI_OPT_DECIMAL: Tr = Tr::new(
    "Unités décimales (Ko, Mo, Go)",
    "Decimal units (kB, MB, GB)",
);
pub static GUI_OPT_BASIS_LOGICAL: Tr =
    Tr::new("Pourcentages selon la taille", "Percentages by size");
pub static GUI_OPT_BASIS_ALLOCATED: Tr = Tr::new(
    "Pourcentages selon la taille allouée",
    "Percentages by allocated size",
);

pub static GUI_HOME_TITLE: Tr = Tr::new(
    "Analyser un lecteur ou un dossier",
    "Scan a drive or a folder",
);
pub static GUI_HOME_CHOOSE: Tr = Tr::new("Choisir un dossier…", "Choose a folder…");
pub static GUI_HOME_PERSONAL: Tr = Tr::new("Dossier personnel", "Home folder");
pub static GUI_HOME_PERSONAL_DETAIL: Tr = Tr::new(
    "vos documents, images et téléchargements",
    "your documents, pictures and downloads",
);
pub static GUI_HOME_SCAN: Tr = Tr::new("Analyser", "Scan");
pub static GUI_WHOLE_SYSTEM: Tr = Tr::new("Tout le système", "Whole system");
pub static GUI_WHOLE_SYSTEM_HINT: Tr = Tr::new(
    "Cette analyse n'inclut pas les autres disques, les autres partitions ni les emplacements réseau.",
    "This scan does not include other disks, other partitions, or network locations.",
);
/// La même, quand l'analyse traverse les points de montage.
pub static GUI_WHOLE_SYSTEM_CROSS_HINT: Tr = Tr::new(
    "Cette analyse inclut les autres disques et partitions montés, sauf dans /run (clés USB, par exemple). Elle n'inclut pas les emplacements réseau.",
    "This scan includes other mounted disks and partitions, except under /run (USB drives, for example). It does not include network locations.",
);
pub static GUI_HOME_REFRESH: Tr = Tr::new("Actualiser", "Refresh");
pub static GUI_HOME_LOADING: Tr = Tr::new("Recherche des lecteurs…", "Looking for drives…");
pub static GUI_HOME_NONE: Tr = Tr::new(
    "Aucun lecteur trouvé. Choisissez un dossier.",
    "No drive found. Choose a folder.",
);
pub static GUI_VOLUME_FREE: Tr = Tr::new("libres", "free");
pub static GUI_VOLUME_FREE_OF: Tr = Tr::new("libres sur", "free of");
pub static GUI_VOLUME_UNKNOWN: Tr = Tr::new("espace inconnu", "unknown space");
pub static GUI_KIND_FIXED: Tr = Tr::new("Disque", "Disk");
pub static GUI_KIND_REMOVABLE: Tr = Tr::new("Amovible", "Removable");
pub static GUI_KIND_NETWORK: Tr = Tr::new("Réseau", "Network");
pub static GUI_KIND_OPTICAL: Tr = Tr::new("Optique", "Optical");
pub static GUI_KIND_OTHER: Tr = Tr::new("Autre", "Other");

pub static GUI_COL_NAME: Tr = Tr::new("Nom", "Name");
pub static GUI_COL_SIZE: Tr = Tr::new("Taille", "Size");
pub static GUI_COL_ALLOCATED: Tr = Tr::new("Allouée", "Allocated");
pub static GUI_COL_ONLINE: Tr = Tr::new("En ligne", "Online");
pub static GUI_COL_PERCENT: Tr = Tr::new("% du parent", "% of parent");
pub static GUI_COL_FILES: Tr = Tr::new("Fichiers", "Files");
pub static GUI_COL_DIRS: Tr = Tr::new("Dossiers", "Folders");
pub static GUI_COL_MODIFIED: Tr = Tr::new("Dernière modif.", "Last modified");

pub static GUI_STATUS_SCANNING: Tr = Tr::new("Analyse en cours", "Scanning");
pub static GUI_STATUS_RESCANNING: Tr = Tr::new("Réanalyse de", "Rescanning");
pub static GUI_STATUS_DONE: Tr = Tr::new("Analyse terminée en", "Scan finished in");
pub static GUI_STATUS_CANCELLED: Tr =
    Tr::new("Analyse interrompue après", "Scan interrupted after");
pub static GUI_STATUS_CHOSEN: Tr = Tr::new("Sélection", "Selection");
pub static GUI_STATUS_ITEMS: Tr = Tr::new("éléments", "items");
pub static GUI_STATUS_PER_SEC: Tr = Tr::new("él./s", "items/s");
pub static GUI_STATUS_ERRORS: Tr = Tr::new("erreurs d'accès", "access errors");
pub static GUI_STATUS_ERROR_ONE: Tr = Tr::new("erreur d'accès", "access error");

pub static GUI_MENU_REVEAL: Tr = Tr::new(
    "Afficher dans le gestionnaire de fichiers",
    "Show in file manager",
);
pub static GUI_MENU_COPY: Tr = Tr::new("Copier le chemin", "Copy path");
pub static GUI_MENU_RESCAN: Tr = Tr::new("Réanalyser ce dossier", "Rescan this folder");
pub static GUI_MENU_TRASH: Tr = Tr::new(
    "Envoyer à la corbeille…",
    if cfg!(windows) {
        "Move to Recycle Bin…"
    } else {
        "Move to Trash…"
    },
);

pub static GUI_TRASH_TITLE: Tr = Tr::new(
    "Envoyer à la corbeille ?",
    if cfg!(windows) {
        "Move to Recycle Bin?"
    } else {
        "Move to Trash?"
    },
);
pub static GUI_TRASH_DIR_NOTE: Tr = Tr::new(
    "Le dossier et tout son contenu seront déplacés dans la corbeille (rien n'est supprimé définitivement).",
    if cfg!(windows) {
        "The folder and everything in it will be moved to the Recycle Bin (nothing is deleted permanently)."
    } else {
        "The folder and everything in it will be moved to the trash (nothing is deleted permanently)."
    },
);
pub static GUI_TRASH_FILE_NOTE: Tr = Tr::new(
    "Le fichier sera déplacé dans la corbeille (rien n'est supprimé définitivement).",
    if cfg!(windows) {
        "The file will be moved to the Recycle Bin (nothing is deleted permanently)."
    } else {
        "The file will be moved to the trash (nothing is deleted permanently)."
    },
);
pub static GUI_TRASH_PROGRAM_WARNING: Tr = Tr::new(
    "Mettre cet élément à la corbeille peut empêcher un programme installé de fonctionner. Pour retirer un programme, mieux vaut le désinstaller depuis Windows : Paramètres › Applications.",
    "Moving this item to the Recycle Bin may stop an installed program from working. To remove a program, use Windows Settings › Apps instead.",
);
/// Même conseil quand l'élément ne passe pas par la corbeille.
pub static GUI_DELETE_PROGRAM_WARNING: Tr = Tr::new(
    "Supprimer cet élément peut empêcher un programme installé de fonctionner. Pour retirer un programme, mieux vaut le désinstaller depuis Windows : Paramètres › Applications.",
    "Deleting this item may stop an installed program from working. To remove a program, use Windows Settings › Apps instead.",
);
pub static GUI_TRASH_CONFIRM: Tr = Tr::new(
    "Envoyer à la corbeille",
    if cfg!(windows) {
        "Move to Recycle Bin"
    } else {
        "Move to Trash"
    },
);
pub static GUI_TRASH_CANCEL: Tr = Tr::new("Annuler", "Cancel");
pub static GUI_TRASH_DONE: Tr = Tr::new(
    "Envoyé à la corbeille :",
    if cfg!(windows) {
        "Moved to the Recycle Bin:"
    } else {
        "Moved to the trash:"
    },
);
pub static NO_BIN_NETWORK: Tr = Tr::new(
    "La mise à la corbeille n'est pas disponible pour cet emplacement réseau. Si la suppression est confirmée, elle sera définitive.",
    "The Recycle Bin isn't available for this network location. If confirmed, the item will be permanently deleted.",
);
pub static NO_BIN_REMOVABLE: Tr = Tr::new(
    "La mise à la corbeille n'est pas disponible pour ce lecteur amovible. Si la suppression est confirmée, elle sera définitive.",
    "The Recycle Bin isn't available for this removable drive. If confirmed, the item will be permanently deleted.",
);
pub static NO_BIN_DISABLED: Tr = Tr::new(
    "La corbeille est désactivée pour ce lecteur. Si la suppression est confirmée, elle sera définitive.",
    "The Recycle Bin is turned off for this drive. If confirmed, the item will be permanently deleted.",
);
pub static NO_BIN_TOO_LARGE: Tr = Tr::new(
    "Cet élément est trop volumineux pour la corbeille. Si la suppression est confirmée, elle sera définitive.",
    "This item is too large for the Recycle Bin. If confirmed, the item will be permanently deleted.",
);
pub static NO_BIN_REFUSED: Tr = Tr::new(
    "Windows ne peut pas mettre cet élément à la corbeille. Si la suppression est confirmée, elle sera définitive.",
    "Windows can't move this item to the Recycle Bin. If confirmed, the item will be permanently deleted.",
);
pub static GUI_DELETE_TITLE: Tr = Tr::new("Supprimer définitivement ?", "Delete permanently?");
pub static GUI_DELETE_CONFIRM: Tr = Tr::new("Supprimer définitivement", "Delete permanently");
pub static GUI_DELETE_DONE: Tr = Tr::new("Supprimé définitivement :", "Deleted permanently:");
pub static GUI_DELETE_FAILED: Tr = Tr::new(
    "Impossible de supprimer définitivement",
    "Could not delete permanently",
);
pub static GUI_DELETE_PARTIAL: Tr = Tr::new(
    "Une partie du contenu a pu être supprimée.",
    "Part of the contents may have been deleted.",
);
pub static GUI_TRASH_ABORTED: Tr = Tr::new("opération interrompue", "operation interrupted");
pub static TRASH_OTHER_VOLUME: Tr = Tr::new(
    "aucune corbeille n'est disponible sur le même volume que cet élément",
    "no trash is available on the same volume as this item",
);
pub static GUI_TRASH_UNKNOWN: Tr = Tr::new(
    "ScanDisk n'a pas pu confirmer ce qu'il est advenu de « {} ». Vérifiez son emplacement d'origine et la Corbeille. ScanDisk relance l'analyse de l'emplacement d'origine.",
    "ScanDisk couldn't confirm what happened to '{}'. Check its original location and the Recycle Bin. ScanDisk will scan the original location again.",
);
/// Erreur de Windows sans message, donnée par son seul code.
pub static WINDOWS_ERROR_CODE: Tr =
    Tr::new("Erreur Windows (code {}).", "Windows error (code {}).");
pub static GUI_TRASH_PARTIAL_RECYCLED: Tr = Tr::new(
    "Déjà envoyés à la corbeille avant l'arrêt : {}.",
    "Already moved to the Recycle Bin before it stopped: {}.",
);
pub static GUI_TRASH_PARTIAL_DELETED: Tr = Tr::new(
    "Supprimés définitivement par Windows : {}.",
    "Permanently deleted by Windows: {}.",
);
pub static GUI_TRASH_STILL_THERE: Tr = Tr::new(
    "L'élément est toujours à son emplacement d'origine.",
    "The item is still in its original location.",
);
pub static GUI_TRASH_FAILED: Tr = Tr::new(
    "Impossible d'envoyer à la corbeille",
    if cfg!(windows) {
        "Could not move to the Recycle Bin"
    } else {
        "Could not move to the trash"
    },
);
pub static GUI_TRASH_UNDER_LINK: Tr = Tr::new(
    "affiché à travers un lien suivi, il se trouve ailleurs sur le disque : le mettre à la corbeille depuis son vrai dossier",
    if cfg!(windows) {
        "shown through a followed link, it is somewhere else on the disk: move it to the Recycle Bin from its real folder"
    } else {
        "shown through a followed link, it is somewhere else on the disk: move it to the trash from its real folder"
    },
);
pub static GUI_TRASH_MOUNT: Tr = Tr::new(
    "c'est un point de montage, que ScanDisk ne peut pas mettre à la corbeille",
    if cfg!(windows) {
        "ScanDisk can't move a mount point to the Recycle Bin"
    } else {
        "ScanDisk can't move a mount point to the trash"
    },
);
pub static GUI_TRASH_MOUNTS: Tr = Tr::new(
    "Ce dossier contient un ou plusieurs points de montage : un disque, un partage réseau ou un autre dossier y est rattaché. Si vous mettez ce dossier à la corbeille, les montages resteront rattachés à ce dossier. Vider ensuite la corbeille peut effacer définitivement les fichiers accessibles par ces montages. Pour les conserver, cliquez sur « Annuler », puis démontez les points de montage indiqués ci-dessous avant de réessayer. La taille affichée peut ne pas compter ces fichiers.",
    "This folder contains one or more mount points: a drive, network share or another folder is mounted inside it. If you move this folder to the trash, its mount points will remain active. Emptying the trash later can permanently delete files on those mounts. To keep those files, click “Cancel”, then unmount the locations listed below before trying again. The size shown may not include those files.",
);
/// À la place de [`GUI_TRASH_DIR_NOTE`], dont la fin passerait pour une garantie.
pub static GUI_TRASH_MOUNTS_NOTE: Tr = Tr::new(
    "Cette étape déplace le dossier dans la corbeille sans la vider.",
    "This step moves the folder to the trash without emptying it.",
);
pub static GUI_TRASH_SHARED: Tr = Tr::new(
    "Le même contenu est accessible par deux chemins. Si vous le mettez à la corbeille, il disparaîtra des deux. La taille et les nombres ci-dessus ont été recalculés pour ce dossier.",
    if cfg!(windows) {
        "The same contents are accessible through two paths. Moving them to the Recycle Bin removes them from both. The size and counts above were recalculated for this folder."
    } else {
        "The same contents are accessible through two paths. Moving them to the trash removes them from both. The size and counts above were recalculated for this folder."
    },
);
pub static GUI_TRASH_SHARED_UNREAD: Tr = Tr::new(
    "ScanDisk n'a pas pu lire tout le dossier. Si vous confirmez, le dossier entier sera mis à la corbeille, y compris les éléments non comptés ci-dessus.",
    if cfg!(windows) {
        "ScanDisk couldn't read the entire folder. If you confirm, the whole folder will be moved to the Recycle Bin, including items not counted above."
    } else {
        "ScanDisk couldn't read the entire folder. If you confirm, the whole folder will be moved to the trash, including items not counted above."
    },
);
pub static GUI_TRASH_SHARED_DONE: Tr = Tr::new(
    "L'analyse comptait ce contenu sous un autre chemin. Relancez-la pour mettre les totaux à jour.",
    "The scan counted these contents under a different path. Run the scan again to update the totals.",
);
pub static GUI_TRASH_CHANGED: Tr = Tr::new(
    "il a changé depuis l'analyse (dossier remplacé par un lien, élément modifié, déplacé ou supprimé) : relancer l'analyse avant de le mettre à la corbeille",
    if cfg!(windows) {
        "it has changed since the scan (folder replaced by a link, item modified, moved or deleted): scan again before moving it to the Recycle Bin"
    } else {
        "it has changed since the scan (folder replaced by a link, item modified, moved or deleted): scan again before moving it to the trash"
    },
);
pub static GUI_REVEAL_FAILED: Tr = Tr::new(
    "Impossible d'ouvrir le gestionnaire de fichiers",
    "Could not open the file manager",
);
pub static GUI_COPIED: Tr = Tr::new("Chemin copié :", "Path copied:");
pub static GUI_SCAN_FAILED: Tr = Tr::new("Impossible d'analyser", "Cannot scan");
pub static GUI_FAIL_NOT_FOUND: Tr = Tr::new("Dossier introuvable.", "Folder not found.");
pub static GUI_FAIL_DENIED: Tr = Tr::new(
    "Accès refusé à ce dossier.",
    "Access to this folder is denied.",
);
pub static GUI_FAIL_DRIVE: Tr = Tr::new(
    "Lecteur indisponible. Vérifiez qu'il est bien branché.",
    "Drive not available. Check that it is connected.",
);
pub static GUI_FAIL_NOT_A_FOLDER: Tr = Tr::new("Ce n'est pas un dossier.", "This is not a folder.");
pub static GUI_FAIL_OTHER: Tr = Tr::new(
    "Impossible d'analyser ce dossier.",
    "This folder can't be scanned.",
);
pub static GUI_FAIL_COPY: Tr = Tr::new("Copier le détail de l'erreur", "Copy error details");
pub static GUI_FAIL_PICK: Tr = Tr::new("Choisir un autre dossier…", "Choose another folder…");
pub static GUI_RESCAN_DONE: Tr = Tr::new("Dossier réanalysé :", "Folder rescanned:");
pub static GUI_RESCAN_FAILED: Tr = Tr::new(
    "Réanalyse impossible (arbre trop grand)",
    "Cannot rescan (tree too large)",
);
pub static GUI_DISMISS: Tr = Tr::new("Fermer", "Close");

// --- Types de fichiers ----------------------------------------------------------------

pub static CAT_VIDEO: Tr = Tr::new("Vidéos", "Videos");
pub static CAT_IMAGE: Tr = Tr::new("Images et photos", "Images and photos");
pub static CAT_AUDIO: Tr = Tr::new("Musique et audio", "Music and audio");
pub static CAT_ARCHIVE: Tr = Tr::new(
    "Archives et fichiers compressés",
    "Archives and compressed files",
);
pub static CAT_MAIL: Tr = Tr::new(
    "Messagerie (Outlook, Thunderbird…)",
    "Email (Outlook, Thunderbird…)",
);
pub static CAT_DOCUMENT: Tr = Tr::new("Documents", "Documents");
pub static CAT_DISK_IMAGE: Tr = Tr::new(
    "Images disque et machines virtuelles",
    "Disk images and virtual machines",
);
pub static CAT_PROGRAM: Tr = Tr::new("Programmes et installateurs", "Programs and installers");
pub static CAT_DATABASE: Tr = Tr::new("Bases de données", "Databases");
pub static CAT_BACKUP: Tr = Tr::new("Sauvegardes", "Backups");
pub static CAT_TEMPORARY: Tr = Tr::new(
    "Temporaires, caches et journaux",
    "Temporary files, caches and logs",
);
pub static CAT_GAMES: Tr = Tr::new("Jeux", "Games");
pub static CAT_DEVELOPMENT: Tr = Tr::new(
    "Développement (code, compilation)",
    "Development (code, builds)",
);
pub static CAT_FONT: Tr = Tr::new("Polices de caractères", "Fonts");
pub static CAT_APP_DATA: Tr = Tr::new("Données d'applications", "Application data");
pub static CAT_SYSTEM: Tr = Tr::new(
    "Système (Windows, mémoire virtuelle)",
    "System (Windows, virtual memory)",
);
pub static CAT_TRASH: Tr = Tr::new(
    "Corbeille",
    if cfg!(windows) {
        "Recycle Bin"
    } else {
        "Trash"
    },
);
pub static CAT_OTHER: Tr = Tr::new("Autres", "Other");
pub static NO_EXTENSION: Tr = Tr::new("(sans extension)", "(no extension)");
pub static CLI_ARG_TYPES: Tr = Tr::new(
    "Afficher la répartition par type de fichiers (catégories et extensions)",
    "Show the breakdown by file type (categories and extensions)",
);
pub static CLI_TYPES_TITLE: Tr =
    Tr::new("Répartition par type de fichiers", "Breakdown by file type");
pub static GUI_TYPES_SCOPE: Tr = Tr::new("Dans :", "In:");
pub static GUI_TYPES_WHOLE: Tr = Tr::new("Toute l'analyse", "Whole scan");
pub static GUI_TYPES_WAIT: Tr = Tr::new(
    "La répartition par type sera calculée à la fin de l'analyse.",
    "The breakdown by type will be computed when the scan finishes.",
);
pub static GUI_TYPES_PICK: Tr = Tr::new(
    "Sélectionnez une catégorie ou une extension pour voir ses plus gros fichiers.",
    "Select a category or an extension to see its largest files.",
);
pub static GUI_TYPES_FILES_TITLE: Tr = Tr::new("Plus gros fichiers", "Largest files");
pub static GUI_TYPES_SEARCH: Tr = Tr::new(
    "Rechercher un type ou une extension",
    "Search for a type or an extension",
);
pub static GUI_TYPES_SPREAD: Tr = Tr::new("répartis en", "spread over");
pub static GUI_TYPES_COUNT: Tr = Tr::new("types", "types");
pub static GUI_TYPES_EMPTY: Tr = Tr::new("Aucun fichier", "No files");
pub static GUI_TYPES_NONE: Tr = Tr::new(
    "Aucun fichier à classer par type",
    "No files to sort by type",
);
pub static GUI_COL_TYPE: Tr = Tr::new("Type", "Type");
pub static GUI_COL_PATH: Tr = Tr::new("Emplacement", "Location");
pub static GUI_MENU_SHOW_IN_TREE: Tr = Tr::new("Afficher dans l'arborescence", "Show in tree");
pub static GUI_MENU_TYPES_OF: Tr = Tr::new(
    "Types de fichiers de ce dossier",
    "File types in this folder",
);
pub static GUI_COL_SHARE: Tr = Tr::new("% du total", "% of total");
pub static GUI_OPT_THEME_SYSTEM: Tr = Tr::new("Thème du système", "System theme");
pub static GUI_OPT_THEME_LIGHT: Tr = Tr::new("Thème clair", "Light theme");
pub static GUI_OPT_THEME_DARK: Tr = Tr::new("Thème sombre", "Dark theme");
pub static GUI_VOLUME_USED: Tr = Tr::new("utilisés", "used");
pub static GUI_SUM_SIZE: Tr = Tr::new("Taille", "Size");
pub static GUI_SUM_ALLOCATED: Tr = Tr::new("Allouée sur le disque", "Allocated on disk");
pub static GUI_SUM_FILES: Tr = Tr::new("Fichiers", "Files");
pub static GUI_SUM_DIRS: Tr = Tr::new("Dossiers", "Folders");
pub static GUI_SUM_ERRORS: Tr = Tr::new("Erreurs d'accès", "Access errors");
pub static GUI_SUM_SCANNING: Tr = Tr::new("analyse en cours…", "scanning…");
pub static GUI_ERRORS_FOLDER: Tr = Tr::new(
    "Lecture impossible. Ce dossier n'est pas compté dans le total.",
    "Could not be read. This folder is not included in the total.",
);
pub static GUI_ERRORS_ITEM: Tr = Tr::new(
    "Lecture impossible. Cet élément n'est pas compté dans le total.",
    "Could not be read. This item is not included in the total.",
);
pub static GUI_ERRORS_PARTIAL: Tr = Tr::new(
    "Lecture incomplète. Une partie n'est pas comptée dans le total.",
    "This folder was only partly read. The total excludes what could not be read.",
);
pub static GUI_ERRORS_MORE: Tr = Tr::new("autres", "more");
pub static GUI_ERRORS_MORE_ONE: Tr = Tr::new("autre", "more");
pub static GUI_ERRORS_SHOW: Tr = Tr::new("Montrer dans la liste", "Show in the list");
pub static GUI_ERRORS_COPY: Tr = Tr::new("Copier la liste", "Copy the list");
pub static GUI_ERRORS_COPIED: Tr = Tr::new(
    "Liste des éléments inaccessibles copiée.",
    "List of inaccessible items copied.",
);
pub static GUI_TYPES_SHARE_TOOLTIP: Tr = Tr::new("du total", "of the total");
pub static GUI_VOLUME_ALSO: Tr = Tr::new("Aussi :", "Also:");
pub static GUI_ZOOM_IN: Tr = Tr::new(
    "Agrandir le texte (Ctrl + molette vers le haut, ou Ctrl +)",
    "Larger text (Ctrl + mouse wheel up, or Ctrl +)",
);
pub static GUI_ZOOM_OUT: Tr = Tr::new(
    "Réduire le texte (Ctrl + molette vers le bas, ou Ctrl −)",
    "Smaller text (Ctrl + mouse wheel down, or Ctrl −)",
);
pub static GUI_ZOOM_RESET: Tr = Tr::new("Taille normale (Ctrl 0)", "Normal size (Ctrl 0)");

// --- Carte des tailles (treemap) ------------------------------------------------------

pub static GUI_TREEMAP_TOGGLE: Tr = Tr::new("Carte des tailles", "Treemap");
pub static GUI_TREEMAP_HINT: Tr = Tr::new(
    "Clic : sélectionner · Double-clic : entrer dans le dossier · Clic droit : actions",
    "Click: select · Double-click: open the folder · Right-click: actions",
);
pub static GUI_TREEMAP_ZOOM: Tr = Tr::new("Entrer dans ce dossier", "Open this folder");
pub static GUI_TREEMAP_LEGEND: Tr = Tr::new("Couleur selon le type :", "Color by type:");
pub static GUI_TREEMAP_HIGHLIGHT_HINT: Tr = Tr::new(
    "Clic : mettre ce type en évidence dans la carte (nouveau clic : tout afficher)",
    "Click: highlight this type in the map (click again: show everything)",
);
pub static GUI_MODIFIED_ON: Tr = Tr::new("Modifié le", "Modified on");
pub static GUI_BADGE_OLD_WINDOWS: Tr = Tr::new("ancienne installation", "previous installation");
pub static GUI_DATE_TODAY: Tr = Tr::new("aujourd'hui", "today");
pub static GUI_DATE_YESTERDAY: Tr = Tr::new("hier", "yesterday");
pub static GUI_DATE_DAYS_AGO: Tr = Tr::new("il y a {} j", "{} d ago");
pub static GUI_DATE_WEEKS_AGO: Tr = Tr::new("il y a {} sem.", "{} wk ago");
pub static GUI_DATE_MONTHS_AGO: Tr = Tr::new("il y a {} mois", "{} mo ago");
pub static GUI_MONTHS_SHORT: TrList = TrList::new(
    &[
        "janv.", "févr.", "mars", "avr.", "mai", "juin", "juil.", "août", "sept.", "oct.", "nov.",
        "déc.",
    ],
    &[
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ],
);
pub static GUI_TREEMAP_OF_VIEW: Tr = Tr::new("de la vue", "of the view");
pub static GUI_TREEMAP_WAIT: Tr = Tr::new(
    "La carte s'affichera à la fin de l'analyse.",
    "The map will appear when the scan finishes.",
);

// --- Diagramme circulaire et disque ---------------------------------------------------

pub static GUI_CHART_TOGGLE: Tr = Tr::new("Diagramme", "Chart");
pub static GUI_CHART_LOGICAL: Tr = Tr::new("(taille)", "(size)");
pub static GUI_CHART_ALLOCATED: Tr = Tr::new("(taille allouée)", "(allocated size)");
pub static GUI_CHART_SHOW_FREE: Tr = Tr::new("Tout le lecteur", "Whole drive");
pub static GUI_CHART_UNSCANNED: Tr = Tr::new("Non analysé", "Not scanned");
pub static GUI_CHART_UNSCANNED_HINT: Tr = Tr::new(
    "Espace occupé que l'analyse n'a pas parcouru : autres points de montage\nou sous-volumes, dossiers inaccessibles, fichiers système du disque.",
    "Used space that the scan did not cover: other mount points\nor subvolumes, folders that could not be accessed, disk system files.",
);
pub static GUI_CHART_FREE: Tr = Tr::new("Espace libre", "Free space");
pub static GUI_CHART_OTHERS: Tr = Tr::new("Autres", "Others");
pub static GUI_CHART_ITEMS: Tr = Tr::new("éléments", "items");
pub static GUI_CHART_FILES: Tr = Tr::new("fichiers", "files");
pub static GUI_CHART_PARENT: Tr = Tr::new("Dossier parent", "Parent folder");
pub static GUI_CHART_PARENT_HINT: Tr =
    Tr::new("Remonter au dossier parent", "Go up to the parent folder");
pub static GUI_CHART_HINT: Tr = Tr::new(
    "Clic : détailler ce dossier · Clic droit : actions",
    "Click: show this folder in detail · Right-click: actions",
);
/// États vides communs à plusieurs écrans.
pub static GUI_EMPTY_NOTHING: Tr = Tr::new("Rien à afficher", "Nothing to show");
pub static GUI_EMPTY_NOTHING_DETAIL: Tr = Tr::new(
    "Ce dossier ne contient aucun fichier de taille non nulle.",
    "This folder contains no file with a non-zero size.",
);
pub static GUI_EMPTY_UNREAD: Tr = Tr::new("Dossier non lu", "Folder not read");
pub static GUI_EMPTY_LEFT_OUT: Tr = Tr::new(
    "Ce dossier est en dehors de l'analyse. Il n'est pas compté dans le total.",
    "This folder is outside the scan. It is not included in the total.",
);
pub static GUI_EMPTY_SCANNING: Tr = Tr::new("Analyse en cours", "Scanning");
pub static GUI_CHART_MODE_FOLDERS: Tr = Tr::new("Dossiers", "Folders");
pub static GUI_CHART_MODE_TYPES: Tr = Tr::new("Types", "Types");
pub static GUI_CHART_OTHER_TYPES: Tr = Tr::new("Autres types", "Other types");
pub static GUI_CHART_TYPES_WORD: Tr = Tr::new("types", "types");
pub static GUI_CHART_TYPES_WAIT: Tr = Tr::new(
    "La répartition par type s'affichera à la fin de l'analyse.",
    "The breakdown by type will appear when the scan finishes.",
);
pub static GUI_CHART_TYPE_HINT: Tr = Tr::new(
    "Clic : détail par extension dans l'onglet Types",
    "Click: details by extension in the Types tab",
);
pub static GUI_DISK_USED: Tr = Tr::new("utilisés", "used");
pub static GUI_DISK_FREE: Tr = Tr::new("libres", "free");
pub static GUI_DISK_TOTAL: Tr = Tr::new("au total", "in total");
pub static GUI_DISK_CONTAINING: Tr = Tr::new(
    "(disque contenant le dossier analysé)",
    "(disk containing the scanned folder)",
);

// --- Âge des fichiers et recherche -----------------------------------------------------

pub static AGE_LESS_MONTH: Tr = Tr::new("Moins d'un mois", "Less than a month");
pub static AGE_1_6_MONTHS: Tr = Tr::new("1 à 6 mois", "1 to 6 months");
pub static AGE_6_12_MONTHS: Tr = Tr::new("6 à 12 mois", "6 to 12 months");
pub static AGE_1_3_YEARS: Tr = Tr::new("1 à 3 ans", "1 to 3 years");
pub static AGE_MORE_3_YEARS: Tr = Tr::new("Plus de 3 ans", "More than 3 years");
pub static AGE_UNKNOWN: Tr = Tr::new("Date inconnue", "Unknown date");
pub static CLI_ARG_AGES: Tr = Tr::new(
    "Afficher la répartition par âge de dernière modification",
    "Show the breakdown by age of last modification",
);
pub static CLI_ARG_COPY_ISSUES: Tr = Tr::new(
    "Lister les problèmes de copie avant une migration : chemins de plus de 259 caractères, fichiers de 4 Gio ou plus (FAT32), noms refusés par OneDrive, éléments illisibles",
    "List copy problems before a migration: paths longer than 259 characters, files of 4 GiB or more (FAT32), names refused by OneDrive, unreadable items",
);
pub static CLI_COPY_TITLE: Tr = Tr::new("Problèmes de copie", "Copy problems");
pub static CLI_ARG_COPY_TIME: Tr = Tr::new(
    "Estimer la durée de copie du dossier analysé : clé USB 3 et réseau 1 Gbit/s (100 Mo/s, plus un temps fixe par fichier)",
    "Estimate how long copying the scanned folder takes: USB 3 drive and 1 Gbit/s network (100 MB/s, plus a fixed time per file)",
);
pub static CLI_COPY_TIME_TITLE: Tr = Tr::new("Durée de copie estimée", "Estimated copy time");
pub static CLI_ARG_CLEANUP: Tr = Tr::new(
    "Chiffrer ce qui peut libérer de la place, des pistes à vérifier : fichiers temporaires, caches, corbeille, Windows.old, fichiers de Windows Update…",
    if cfg!(windows) {
        "Measure what could free up space, as leads to check: temporary files, caches, Recycle Bin, Windows.old, Windows Update files…"
    } else {
        "Measure what could free up space, as leads to check: temporary files, caches, trash, Windows.old, Windows Update files…"
    },
);
pub static CLI_CLEANUP_TITLE: Tr = Tr::new("Ce qui peut partir", "What could go");
pub static CLI_ARG_VERIFY_COPY: Tr = Tr::new(
    "Vérifier une copie du dossier analysé : éléments absents, en plus, de taille ou de date différente. Code de sortie 2 si la copie est incomplète",
    "Check a copy of the scanned folder: missing or extra items, items with a different size or date. Exit code 2 if the copy is incomplete",
);
pub static CLI_ARG_VERIFY_CONTENT: Tr = Tr::new(
    "Avec --verify-copy : relire aussi le contenu des fichiers de même taille (plus lent). Sans --download-online, le contenu des fichiers en ligne uniquement n'est pas comparé. Si la copie n'est pas incomplète mais qu'au moins un de ces fichiers n'a pas été comparé, code de sortie 3",
    "With --verify-copy: also read back the content of files with the same size (slower). Without --download-online, online-only files are skipped during content comparison. If the copy is not incomplete but at least one file's contents were skipped, the exit code is 3",
);
pub static CLI_ARG_DOWNLOAD_ONLINE: Tr = Tr::new(
    "Avec --verify-content : télécharger les fichiers en ligne uniquement (OneDrive…) pour comparer aussi leur contenu",
    "With --verify-content: download online-only files (OneDrive…) to compare their content too",
);
/// « {} » : taille à télécharger.
pub static CLI_VERIFY_DOWNLOAD: Tr = Tr::new(
    "Pour comparer aussi ce contenu, ajouter --download-online ({} à télécharger).",
    "To compare the contents too, add --download-online ({} to download).",
);
pub static CLI_VERIFY_TITLE: Tr = Tr::new("Vérification de la copie", "Copy check");
pub static CLI_VERIFY_FAILED: Tr =
    Tr::new("Impossible d'analyser la copie", "Cannot scan the copy");
pub static CLI_COPY_NONE: Tr = Tr::new("aucun", "none");
pub static CLI_COPY_MORE: Tr = Tr::new("autres", "more");
pub static CLI_COPY_MORE_ONE: Tr = Tr::new("autre", "more");
pub static CLI_ARG_PATTERN: Tr = Tr::new(
    "Ne lister (--top) que les fichiers dont le nom correspond : *.log, IMG_????.jpg, *.pst;*.ost…",
    "Only list (--top) files whose name matches: *.log, IMG_????.jpg, *.pst;*.ost…",
);
pub static CLI_ARG_MIN_SIZE: Tr = Tr::new(
    "Ne lister (--top) que les fichiers d'au moins cette taille : 100M, 2G, 500Ko…",
    "Only list (--top) files of at least this size: 100M, 2G, 500kB…",
);
pub static CLI_ARG_OLDER: Tr = Tr::new(
    "Ne lister (--top) que les fichiers non modifiés depuis au moins N jours",
    "Only list (--top) files not modified for at least N days",
);
pub static CLI_ARG_NEWER: Tr = Tr::new(
    "Ne lister (--top) que les fichiers modifiés depuis moins de N jours",
    "Only list (--top) files modified less than N days ago",
);
pub static CLI_AGES_TITLE: Tr = Tr::new(
    "Répartition par âge de dernière modification",
    "Breakdown by age of last modification",
);
pub static CLI_FILTER_MATCHES: Tr = Tr::new(
    "fichiers correspondent au filtre, pour",
    "files match the filter, for",
);
pub static CLI_FILTER_MATCHES_ONE: Tr = Tr::new(
    "fichier correspond au filtre, pour",
    "file matches the filter, for",
);
pub static CLI_ERR_SIZE: Tr = Tr::new(
    "taille invalide (exemples : 100M, 2G, 500Ko)",
    "invalid size (examples: 100M, 2G, 500kB)",
);
pub static GUI_COL_AGE: Tr = Tr::new("Dernière modification", "Last modified");
pub static GUI_AGES_WAIT: Tr = Tr::new(
    "La répartition par âge sera calculée à la fin de l'analyse.",
    "The breakdown by age will be computed when the scan finishes.",
);
pub static GUI_SEARCH_WAIT: Tr = Tr::new(
    "La recherche sera disponible à la fin de l'analyse.",
    "Search will be available when the scan finishes.",
);
pub static GUI_SEARCH_NONE: Tr = Tr::new("Aucun fichier ne correspond", "No file matches");
pub static GUI_SEARCH_NONE_DETAIL: Tr = Tr::new(
    "Élargissez les critères, ou effacez les filtres.",
    "Broaden the criteria, or clear the filters.",
);
pub static GUI_AGES_NONE: Tr = Tr::new(
    "Aucun fichier à classer par date de modification",
    "No files to group by modification date",
);
pub static GUI_SEARCH_NAME: Tr = Tr::new("Nom :", "Name:");
pub static GUI_SEARCH_NAME_HINT: Tr =
    Tr::new("*.log ; *.pst ; rapport…", "*.log ; *.pst ; report…");
pub static GUI_SEARCH_NAME_TIP: Tr = Tr::new(
    "* = n'importe quelle suite, ? = un caractère, plusieurs motifs séparés par ; — sans joker, le texte est cherché n'importe où dans le nom. Majuscules ignorées.",
    "* = any sequence, ? = one character, several patterns separated by ; — without a wildcard, the text is searched anywhere in the name. Case is ignored.",
);
pub static GUI_SEARCH_MIN_SIZE: Tr = Tr::new("Taille min. :", "Min. size:");
pub static GUI_SEARCH_MIN_HINT: Tr = Tr::new("ex. 100 Mio", "e.g. 100 MiB");
pub static GUI_SEARCH_SIZE_INVALID: Tr = Tr::new(
    "Taille invalide (exemples : 100 Mio, 2G, 500 Ko)",
    "Invalid size (examples: 100 MiB, 2G, 500 kB)",
);
pub static GUI_SEARCH_DATE: Tr = Tr::new("Modifié :", "Modified:");
pub static GUI_SEARCH_TYPE: Tr = Tr::new("Type :", "Type:");
pub static GUI_SEARCH_ALL_TYPES: Tr = Tr::new("Tous les types", "All types");
pub static GUI_SEARCH_CLEAR: Tr = Tr::new("Effacer les filtres", "Clear filters");
pub static GUI_SEARCH_RESULT: Tr = Tr::new("fichiers correspondent", "files match");
pub static GUI_SEARCH_OF_TOTAL: Tr = Tr::new("de l'analyse", "of the scan");
pub static GUI_SEARCH_SHOWN: Tr = Tr::new("plus gros affichés", "largest shown");
pub static GUI_SEARCH_SHOWN_ONE: Tr = Tr::new("plus gros affiché", "largest shown");
pub static GUI_DATE_ANY: Tr = Tr::new("N'importe quand", "Any time");
pub static GUI_DATE_NEWER_MONTH: Tr = Tr::new("Il y a moins d'un mois", "Less than a month ago");
pub static GUI_DATE_NEWER_6M: Tr = Tr::new("Il y a moins de 6 mois", "Less than 6 months ago");
pub static GUI_DATE_OLDER_6M: Tr = Tr::new("Il y a plus de 6 mois", "More than 6 months ago");
pub static GUI_DATE_OLDER_1Y: Tr = Tr::new("Il y a plus d'un an", "More than a year ago");
pub static GUI_DATE_OLDER_3Y: Tr = Tr::new("Il y a plus de 3 ans", "More than 3 years ago");

// --- Doublons --------------------------------------------------------------------------

pub static DUP_STAGE_PARTIAL: Tr = Tr::new(
    "Lecture du début des fichiers de même taille",
    "Reading the start of files of the same size",
);
pub static DUP_STAGE_FULL: Tr = Tr::new(
    "Comparaison complète des candidats",
    "Full comparison of candidates",
);
pub static DUP_STAGE_DONE: Tr = Tr::new("Terminé", "Done");
pub static CLI_ARG_DUPLICATES: Tr = Tr::new(
    "Chercher les fichiers en double (taille minimale : --min-size, 1 Mio par défaut)",
    "Look for duplicate files (minimum size: --min-size, 1 MiB by default)",
);
pub static CLI_DUP_TITLE: Tr = Tr::new("Fichiers en double", "Duplicate files");
pub static CLI_DUP_GROUP: Tr = Tr::new("groupe", "group");
/// Longueur d'un chemin trop long dans --copy-issues (« 263 car. »).
pub static CLI_PATH_CHARS: Tr = Tr::new("car.", "chars");
pub static CLI_DUP_GROUPS: Tr = Tr::new("groupes", "groups");
pub static CLI_DUP_READ: Tr = Tr::new(
    "fichiers comparés sur leurs 64 premiers Kio",
    "files checked by reading the first 64 KiB",
);
pub static CLI_DUP_READ_ONE: Tr = Tr::new(
    "fichier comparé sur ses 64 premiers Kio",
    "file checked by reading the first 64 KiB",
);
pub static CLI_DUP_READ_FULL: Tr = Tr::new("en entier", "in full");
pub static CLI_DUP_SKIPPED: Tr = Tr::new(
    "ignorés (illisibles ou modifiés depuis l'analyse)",
    "skipped (unreadable or modified since the scan)",
);
pub static CLI_DUP_SKIPPED_ONE: Tr = Tr::new(
    "ignoré (illisible ou modifié depuis l'analyse)",
    "skipped (unreadable or modified since the scan)",
);
pub static CLI_DUP_COPIES: Tr = Tr::new("exemplaires de", "copies of");
pub static CLI_DUP_MORE: Tr = Tr::new(
    "autres groupes (augmenter --top pour les voir)",
    "more groups (increase --top to see them)",
);
pub static CLI_DUP_MORE_ONE: Tr = Tr::new(
    "autre groupe (augmenter --top pour le voir)",
    "more group (increase --top to see it)",
);
pub static GUI_DUP_INTRO: Tr = Tr::new(
    "Les fichiers de même taille sont comparés sur leurs 64 premiers Kio, puis en entier s'ils coïncident encore (empreinte BLAKE3). Lecture seule : rien n'est modifié.",
    "Files of the same size are compared on their first 64 KiB, then in full if they still match (BLAKE3 hash). Read-only: nothing is changed.",
);
pub static GUI_DUP_NOTE: Tr = Tr::new(
    "Ignorés : fichiers vides, liens durs (déjà un seul fichier), liens symboliques et fichiers « en ligne uniquement » (OneDrive…), pour ne pas les télécharger.",
    "Skipped: empty files, hard links (already a single file), symbolic links and “online-only” files (OneDrive…), so that they are not downloaded.",
);
pub static GUI_DUP_MIN: Tr = Tr::new("Taille minimale :", "Minimum size:");
pub static GUI_DUP_START: Tr = Tr::new("Chercher les doublons", "Find duplicates");
pub static GUI_DUP_RESTART: Tr = Tr::new("Relancer la recherche", "Search again");
pub static GUI_DUP_STOP: Tr = Tr::new("Arrêter", "Stop");
pub static GUI_DUP_WAIT: Tr = Tr::new(
    "La recherche de doublons sera disponible à la fin de l'analyse.",
    "The duplicate search will be available when the scan finishes.",
);
pub static GUI_DUP_GROUP: Tr = Tr::new("groupe de doublons", "group of duplicates");
pub static GUI_DUP_GROUPS: Tr = Tr::new("groupes de doublons", "groups of duplicates");
pub static GUI_DUP_RECOVERABLE: Tr = Tr::new("récupérables", "recoverable");
pub static GUI_DUP_NONE: Tr = Tr::new("Aucun doublon trouvé", "No duplicates found");
pub static GUI_DUP_NONE_DETAIL: Tr = Tr::new(
    "Aucun fichier d'au moins la taille minimale n'existe en plusieurs exemplaires.",
    "No file of at least the minimum size exists in several copies.",
);
pub static GUI_DUP_READY: Tr = Tr::new("Trouvez les copies en trop", "Find extra copies");
pub static GUI_DUP_CANCELLED: Tr = Tr::new(
    "Recherche interrompue : résultats incomplets.",
    "Search interrupted: incomplete results.",
);
pub static DUP_OUTDATED: Tr = Tr::new(
    "Certains fichiers ont été réanalysés depuis la recherche de doublons. Relancez la recherche pour comparer à nouveau leur contenu.",
    "Some files have been rescanned since the last duplicate search. Run the search again to compare their contents.",
);
pub static DUP_UP_TO: Tr = Tr::new("jusqu'à", "up to");
pub static DUP_OTHER_COPY: Tr = Tr::new("Autre exemplaire :", "Other copy:");
pub static DUP_CHECKED_COPY: Tr = Tr::new("Autre exemplaire vérifié :", "Verified identical copy:");
pub static DUP_RECHECK_RUNNING: Tr = Tr::new(
    "Comparaison avec l'autre exemplaire…",
    "Comparing with the other copy…",
);
pub static DUP_RECHECK_DIFFERENT: Tr = Tr::new(
    "Attention : ce fichier n'est plus identique à l'autre exemplaire.",
    "Warning: this file is no longer identical to the other copy.",
);
pub static DUP_RECHECK_MISSING: Tr = Tr::new(
    "Attention : l'autre exemplaire est introuvable.",
    "Warning: the other copy can't be found.",
);
pub static DUP_RECHECK_UNREADABLE: Tr = Tr::new(
    "Attention : impossible de lire l'un des deux fichiers pour les comparer.",
    "Warning: one of the files couldn't be read for comparison.",
);
/// Dossiers personnels sous leur nom sur le disque, en minuscules : Windows garde les noms
/// anglais. Sous Linux, ils ne servent que si le compte n'a pas déclaré les siens.
pub(crate) const PERSONAL_FOLDERS: &[&str] = &[
    "desktop",
    "documents",
    "downloads",
    "music",
    "pictures",
    "videos",
    "bureau",
    "images",
    "musique",
    "téléchargements",
    "vidéos",
];
pub static DUP_PERSONAL: Tr = Tr::new("Fichiers personnels", "Personal files");
pub static DUP_PROGRAMS: Tr = Tr::new("Programmes et autres", "Programs and other files");
/// Après une taille : « 4,7 Gio de copies en trop ».
pub static DUP_EXTRA: Tr = Tr::new("de copies en trop", "in extra copies");
/// Du côté des programmes, une copie n'est pas « en trop » : « 2,1 Gio de copies ».
pub static DUP_EXTRA_PROGRAMS: Tr = Tr::new("de copies", "in copies");
pub static GUI_DUP_PROGRAMS_NOTE: Tr = Tr::new(
    "Ces copies sont souvent utiles : chaque programme garde les siennes. En retirer une peut l'empêcher de fonctionner. ScanDisk range aussi ici les fichiers dont il n'est pas sûr.",
    "A program may need its own copy in a specific location. Removing that copy can stop the program from working. ScanDisk also lists files here when it can't confidently classify them.",
);
pub static GUI_DUP_NEEDED: Tr = Tr::new(
    "Un programme peut avoir besoin de ce fichier à cet endroit. Sans lui, il peut ne plus fonctionner.",
    "A program may need this file in this location. Without it, the program may stop working.",
);
/// À la suite du chemin, dans la liste des programmes.
pub static GUI_DUP_ONLY: Tr = Tr::new(
    "Seule copie personnelle trouvée",
    "Only personal copy found",
);
pub static GUI_DUP_ONLY_WARNING: Tr = Tr::new(
    "C'est la seule copie trouvée parmi vos fichiers personnels.",
    "This is the only copy found among your personal files.",
);
pub static GUI_DUP_OTHER_IN_PROGRAMS: Tr = Tr::new(
    "L'exemplaire comparé figure dans la liste « Programmes et autres ». Ne comptez pas sur lui comme sauvegarde.",
    "The copy used for comparison is listed under “Programs and other files”. Don't rely on it as a backup.",
);
pub static GUI_DUP_OTHER_IN_TRASH: Tr = Tr::new(
    "L'exemplaire comparé est déjà dans la corbeille. Si vous y mettez aussi ce fichier, les deux exemplaires risquent d'être supprimés définitivement lors d'un vidage.",
    if cfg!(windows) {
        "The copy used for comparison is already in the Recycle Bin. If you move this file to the Recycle Bin too, both copies could be permanently deleted when the Recycle Bin is emptied."
    } else {
        "The copy used for comparison is already in the trash. If you move this file to the trash too, both copies could be permanently deleted when the trash is emptied."
    },
);
/// À la place de [`GUI_TRASH_FILE_NOTE`], qui passerait alors pour une garantie.
pub static GUI_DUP_RESTORE_NOTE: Tr = Tr::new(
    "Vous pourrez restaurer ce fichier tant qu'il sera dans la corbeille.",
    if cfg!(windows) {
        "You can restore this file as long as it's still in the Recycle Bin."
    } else {
        "You can restore this file as long as it's still in the trash."
    },
);
/// Avant une suppression définitive, qui ne passe pas par la corbeille.
pub static GUI_DUP_OTHER_IN_TRASH_DELETE: Tr = Tr::new(
    "L'exemplaire comparé est déjà dans la corbeille. Le vidage de la corbeille le supprimera définitivement.",
    if cfg!(windows) {
        "The copy used for comparison is already in the Recycle Bin. Emptying the Recycle Bin will permanently delete it."
    } else {
        "The copy used for comparison is already in the trash. Emptying the trash will permanently delete it."
    },
);
pub static GUI_DUP_NONE_PERSONAL: Tr = Tr::new(
    "Aucun doublon parmi vos fichiers personnels",
    "No duplicates among your personal files",
);
pub static GUI_DUP_NONE_PROGRAMS: Tr = Tr::new(
    "Aucun doublon parmi les programmes et autres fichiers",
    "No duplicates among programs and other files",
);
pub static GUI_DUP_OTHER_SIDE: Tr = Tr::new(
    "Les doublons trouvés sont tous dans « {} ».",
    "All the duplicates found are in “{}”.",
);
pub static GUI_DUP_RESTART_SHORT: Tr = Tr::new("Relancer", "Search again");
pub static GUI_DUP_METHOD: Tr = Tr::new(
    "Comment se fait la recherche ?",
    "How does the search work?",
);
pub static GUI_DUP_READY_DETAIL: Tr = Tr::new(
    "ScanDisk compare le contenu des fichiers, pas seulement leur nom. Il ne supprime rien : c'est vous qui choisissez.",
    if cfg!(windows) {
        "ScanDisk compares file contents, not just names. Searching doesn't delete any files. You then choose which copies to move to the Recycle Bin."
    } else {
        "ScanDisk compares file contents, not just names. Searching doesn't delete any files. You then choose which copies to move to the trash."
    },
);
pub static GUI_DUP_MORE_ACTIONS: Tr = Tr::new("Autres actions", "More actions");
pub static WHY_TRASH: Tr = Tr::new(
    "Dans la corbeille",
    if cfg!(windows) {
        "In the Recycle Bin"
    } else {
        "In the trash"
    },
);
pub static WHY_STEAM: Tr = Tr::new("Dossier Steam", "Steam folder");
pub static WHY_GAMES: Tr = Tr::new("Dossier de jeux", "Games folder");
pub static WHY_SYSTEM: Tr = Tr::new("Dossier du système", "System folder");
pub static WHY_PROGRAMS: Tr = Tr::new("Dossier d'un programme", "Program folder");
pub static WHY_DEVELOPMENT: Tr = Tr::new("Dossier de développement", "Development folder");
pub static WHY_CACHE: Tr = Tr::new("Fichiers temporaires", "Temporary files");
pub static WHY_WINE: Tr = Tr::new("Dossier Wine", "Wine folder");
pub static WHY_APP_DATA: Tr = Tr::new("Données d'un programme", "Program data");
pub static WHY_HIDDEN: Tr = Tr::new("Dossier caché", "Hidden folder");
pub static WHY_LIBRARY: Tr = Tr::new("Bibliothèque ou pilote", "Library or driver");
pub static WHY_UNSURE: Tr = Tr::new("Catégorie incertaine", "Uncertain category");
pub static GUI_DUP_COPIES: Tr = Tr::new("exemplaires de", "copies of");
pub static GUI_DUP_READ: Tr = Tr::new(
    "fichiers comparés sur leurs 64 premiers Kio",
    "files checked by reading the first 64 KiB",
);
pub static GUI_DUP_READ_ONE: Tr = Tr::new(
    "fichier comparé sur ses 64 premiers Kio",
    "file checked by reading the first 64 KiB",
);
pub static GUI_DUP_READ_FULL: Tr = Tr::new("en entier", "in full");
pub static GUI_DUP_SKIPPED: Tr = Tr::new(
    "ignorés (illisibles ou modifiés depuis l'analyse)",
    "skipped (unreadable or modified since the scan)",
);
pub static GUI_DUP_SKIPPED_ONE: Tr = Tr::new(
    "ignoré (illisible ou modifié depuis l'analyse)",
    "skipped (unreadable or modified since the scan)",
);
pub static GUI_DUP_KEEP: Tr = Tr::new("À garder", "Keep");
pub static GUI_DUP_KEEP_HINT: Tr = Tr::new(
    "Exemplaire le plus ancien d'après la date de modification. Vérifier son emplacement avant de choisir l'exemplaire à garder.",
    "Oldest copy by modification date. Check its location before deciding which copy to keep.",
);
pub static GUI_DUP_TRASH: Tr = Tr::new(
    "Corbeille",
    if cfg!(windows) {
        "Recycle Bin"
    } else {
        "Trash"
    },
);
pub static GUI_DUP_TRASH_HINT: Tr = Tr::new(
    "Envoyer cet exemplaire à la corbeille (avec confirmation)",
    if cfg!(windows) {
        "Move this copy to the Recycle Bin (with confirmation)"
    } else {
        "Move this copy to the trash (with confirmation)"
    },
);

// --- Analyses enregistrées et comparaison ------------------------------------------------

pub static SNAP_ERR_IO: Tr = Tr::new("Lecture impossible", "Cannot read");
pub static SNAP_ERR_NOT_SCANDISK: Tr = Tr::new(
    "Ce fichier n'est pas une analyse ScanDisk.",
    "This file is not a ScanDisk scan.",
);
pub static SNAP_ERR_VERSION: Tr = Tr::new(
    "Analyse enregistrée par une version incompatible de ScanDisk",
    "Scan saved by an incompatible version of ScanDisk",
);
pub static SNAP_ERR_CORRUPT: Tr = Tr::new("Fichier d'analyse endommagé", "Damaged scan file");
pub static SNAP_ERR_VARINT: Tr = Tr::new("nombre mal codé", "badly encoded number");
pub static SNAP_ERR_COUNTER: Tr = Tr::new("compteur invalide", "invalid counter");
pub static SNAP_ERR_NAME: Tr = Tr::new("nom trop long", "name too long");
pub static SNAP_ERR_END: Tr = Tr::new("fin de fichier absente", "end of file missing");
pub static SNAP_ERR_LIMIT: Tr = Tr::new(
    "L’analyse dépasse la limite de chargement.",
    "The scan exceeds the loading limit.",
);
pub static SNAP_ERR_MEMORY: Tr = Tr::new(
    "Mémoire insuffisante pour charger l’analyse.",
    "Not enough memory to load the scan.",
);

// --- Rapport HTML ----------------------------------------------------------------------

pub static REPORT_TITLE: Tr = Tr::new("Rapport d'occupation disque", "Disk usage report");
pub static REPORT_SCANNED_ON: Tr = Tr::new("Analyse du", "Scan of");
pub static REPORT_VOLUME: Tr = Tr::new("Occupation du disque", "Disk usage");
pub static REPORT_USED_OF: Tr = Tr::new("utilisés sur", "used of");
pub static REPORT_FREE: Tr = Tr::new("libres", "free");
pub static REPORT_FOLDERS: Tr = Tr::new(
    "Dossiers et fichiers les plus volumineux",
    "Largest folders and files",
);
pub static REPORT_TREE: Tr = Tr::new("Arborescence complète", "Full tree");
pub static REPORT_TREE_WHAT_DIRS: Tr = Tr::new("Sous-dossiers", "Subfolders");
pub static REPORT_TREE_WHAT_FILES: Tr =
    Tr::new("Sous-dossiers et fichiers", "Subfolders and files");
pub static REPORT_TREE_ALL_LEVELS: Tr = Tr::new("à toutes les profondeurs", "at every depth");
pub static REPORT_TREE_ONE_LEVEL: Tr = Tr::new(
    "directs (un seul niveau)",
    "directly inside (one level only)",
);
pub static REPORT_TREE_ON: Tr = Tr::new("sur", "over");
pub static REPORT_TREE_LEVELS: Tr = Tr::new("niveaux", "levels");
pub static REPORT_TREE_SORTED: Tr = Tr::new(
    "triés par taille ; pourcentages du dossier parent.",
    "sorted by size; percentages of the parent folder.",
);
pub static REPORT_PAGE: Tr = Tr::new("Page", "Page");
pub static REPORT_TYPES: Tr = Tr::new("Répartition par type de fichiers", "Breakdown by file type");
pub static REPORT_MAIN_EXTENSIONS: Tr = Tr::new("Principales extensions", "Main extensions");
pub static REPORT_AGES: Tr = Tr::new(
    "Âge des fichiers (dernière modification)",
    "File age (last modification)",
);
pub static REPORT_LARGEST: Tr = Tr::new("Plus gros fichiers", "Largest files");
pub static REPORT_DUPLICATES: Tr = Tr::new("Fichiers en double", "Duplicate files");
/// Chiffre du haut du rapport : les seules copies à trier avec l'utilisateur.
pub static REPORT_DUP_PERSONAL: Tr = Tr::new("Doublons personnels", "Personal duplicates");
pub static REPORT_DUP_EXTRA: Tr = Tr::new(
    "Taille des copies supplémentaires",
    "Size of additional copies",
);
pub static REPORT_DUP_COPIES: Tr = Tr::new("Exemplaires", "Copies");
pub static REPORT_ERRORS: Tr =
    Tr::new("Éléments inaccessibles", "Items that could not be accessed");
pub static REPORT_ERRORS_NOTE: Tr = Tr::new(
    "Ces dossiers n'ont pas pu être lus (droits insuffisants) : leur taille n'est pas comptée.",
    "These folders could not be read (insufficient permissions): their size is not counted.",
);
pub static REPORT_FOOTER: Tr = Tr::new(
    "Rapport généré par ScanDisk",
    "Report generated by ScanDisk",
);
pub static REPORT_GENERATED_ON: Tr = Tr::new("le", "on");
pub static CLI_ARG_SAVE: Tr = Tr::new(
    "Enregistrer l'analyse dans ce fichier (.scandisk) pour la rouvrir ou la comparer plus tard",
    "Save the scan to this file (.scandisk) to reopen or compare it later",
);
pub static CLI_ARG_COMPARE: Tr = Tr::new(
    "Comparer avec une analyse enregistrée (.scandisk) : ce qui a grossi ou diminué",
    "Compare with a saved scan (.scandisk): what grew or shrank",
);
pub static CLI_ARG_HTML: Tr = Tr::new(
    "Écrire un rapport HTML autonome dans ce fichier (doublons inclus avec --duplicates)",
    "Write a self-contained HTML report to this file (duplicates included with --duplicates)",
);
pub static CLI_ARG_PDF: Tr = Tr::new(
    "Écrire un rapport PDF (A4) dans ce fichier (doublons inclus avec --duplicates)",
    "Write a PDF report (A4) to this file (duplicates included with --duplicates)",
);
pub static CLI_ARG_FULL_TREE: Tr = Tr::new(
    "Rapports HTML et PDF : arborescence complète (tous les sous-dossiers) au lieu des plus gros",
    "HTML and PDF reports: full tree (every subfolder) instead of the largest ones",
);
pub static CLI_ARG_WITH_FILES: Tr = Tr::new(
    "Avec --full-tree : lister aussi les fichiers",
    "With --full-tree: list files too",
);
pub static CLI_COMPARE_TITLE: Tr =
    Tr::new("Évolution depuis l'analyse du", "Changes since the scan of");
pub static CLI_COMPARE_FAILED: Tr = Tr::new(
    "Impossible de lire l'analyse à comparer",
    "Cannot read the scan to compare with",
);
pub static DIFF_ADDED: Tr = Tr::new("nouveau", "new");
pub static DIFF_REMOVED: Tr = Tr::new("supprimé", "deleted");

// --- Interface : exports, analyses enregistrées, évolution -------------------------------

pub static GUI_MENU_EXPORT: Tr = Tr::new("Exporter", "Export");
pub static GUI_EXPORT_HTML: Tr = Tr::new(
    "Rapport HTML (à remettre au client)…",
    "HTML report (to give to the client)…",
);
pub static GUI_EXPORT_CSV: Tr = Tr::new("Tableau CSV (Excel)…", "CSV table (Excel)…");
pub static GUI_EXPORT_JSON: Tr = Tr::new("Données JSON…", "JSON data…");
pub static GUI_SAVE_SCAN: Tr = Tr::new("Enregistrer l'analyse…", "Save scan…");
pub static GUI_COMPARE_SCAN: Tr = Tr::new(
    "Comparer avec une analyse enregistrée…",
    "Compare with a saved scan…",
);
pub static GUI_OPEN_SCAN: Tr = Tr::new("Ouvrir une analyse…", "Open a scan…");
pub static GUI_EXPORT_RUNNING: Tr = Tr::new("Export en cours…", "Exporting…");
pub static GUI_EXPORT_DONE: Tr = Tr::new("Fichier écrit :", "File written:");
pub static GUI_EXPORT_FAILED: Tr = Tr::new("Échec de l'écriture", "Could not write");
pub static GUI_OPEN_FAILED: Tr = Tr::new("Impossible d'ouvrir l'analyse", "Cannot open the scan");
pub static GUI_LOADED_FROM: Tr = Tr::new("Analyse enregistrée du", "Scan saved on");
pub static GUI_FILTER_HTML: Tr = Tr::new("Rapport HTML", "HTML report");
pub static GUI_FILTER_PDF: Tr = Tr::new("Rapport PDF", "PDF report");
pub static GUI_EXPORT_PDF: Tr = Tr::new(
    "Rapport PDF (à imprimer ou envoyer)…",
    "PDF report (to print or send)…",
);
pub static GUI_MENU_EXPORT_TREE: Tr = Tr::new("Exporter cette arborescence", "Export this tree");
pub static GUI_EXPORT_FORMAT_PDF: Tr = Tr::new("PDF", "PDF");
pub static GUI_EXPORT_FORMAT_HTML: Tr = Tr::new("HTML", "HTML");
pub static GUI_EXPORT_FORMAT_CSV: Tr = Tr::new("CSV (Excel)", "CSV (Excel)");
pub static GUI_EXPORT_FORMAT_JSON: Tr = Tr::new("JSON", "JSON");
pub static GUI_FILTER_CSV: Tr = Tr::new("Tableau CSV", "CSV table");
pub static GUI_FILTER_JSON: Tr = Tr::new("Données JSON", "JSON data");
pub static GUI_FILTER_SCAN: Tr = Tr::new("Analyse ScanDisk", "ScanDisk scan");
pub static GUI_CHANGES_TITLE: Tr = Tr::new("Comparé à l'analyse du", "Compared with the scan of");
pub static GUI_CHANGES_OTHER_ROOT: Tr = Tr::new(
    "Attention : l'analyse enregistrée portait sur un autre dossier",
    "Warning: the saved scan was of a different folder",
);
pub static GUI_CHANGES_NONE: Tr = Tr::new(
    "Aucun changement d'au moins 1 Mio",
    "No change of at least 1 MiB",
);
pub static GUI_CHANGES_HINT: Tr = Tr::new(
    "Seuls les écarts d'au moins 1 Mio sont listés · Double-clic : afficher dans l'arborescence",
    "Only differences of at least 1 MiB are listed · Double-click: show in tree",
);
pub static GUI_COL_BEFORE: Tr = Tr::new("Avant", "Before");
pub static GUI_COL_AFTER: Tr = Tr::new("Maintenant", "Now");
pub static GUI_COL_DELTA: Tr = Tr::new("Écart", "Difference");
pub static GUI_CHANGES_CLOSE: Tr = Tr::new("Fermer la comparaison", "Close comparison");
pub static CLI_ARG_NO_MFT: Tr = Tr::new(
    "Windows : ne pas lire directement la MFT NTFS (parcours classique, même en administrateur)",
    "Windows: do not read the NTFS MFT directly (classic scan, even as administrator)",
);
pub static CLI_FAST_NTFS: Tr = Tr::new("lecture directe NTFS", "direct NTFS read");
pub static GUI_OPT_FAST_NTFS: Tr = Tr::new(
    "Lecture directe NTFS en administrateur (Windows, beaucoup plus rapide)",
    "Direct NTFS read as administrator (Windows, much faster)",
);

// --- Barre d'outils, réglages et rapports --------------------------------------------------------

pub static GUI_PORTABLE: Tr = Tr::new("(portable)", "(portable)");
pub static GUI_RB_NEWS: Tr = Tr::new("Nouveautés", "What's new");
pub static GUI_NEWS_TITLE: Tr = Tr::new("Nouveautés de ScanDisk", "What's new in ScanDisk");
pub static GUI_NEWS_SINCE: Tr = Tr::new(
    "Ce qui a changé depuis la version",
    "What has changed since version",
);
pub static GUI_NEWS_CLOSE: Tr = Tr::new("Fermer", "Close");
pub static GUI_VERSION: Tr = Tr::new("Version", "Version");
pub static GUI_GROUP_SIZES: Tr = Tr::new("Tailles", "Sizes");
pub static GUI_GROUP_SCOPE: Tr = Tr::new("Portée", "Scope");
pub static GUI_GROUP_THEME: Tr = Tr::new("Thème", "Theme");
pub static GUI_GROUP_LANGUAGE: Tr = Tr::new("Langue", "Language");
pub static GUI_RB_LANG_SYSTEM: Tr = Tr::new("Système", "System");
pub static GUI_RB_LANG_SYSTEM_HINT: Tr = Tr::new(
    "Langue de Windows ou de la session : français si elle est française, sinon anglais",
    "Language of Windows or of the session: French if it is French, English otherwise",
);
pub static GUI_GROUP_SCAN_OPTIONS: Tr = Tr::new("Prochaine analyse", "Next scan");
pub static GUI_RB_RESCAN: Tr = Tr::new("Réanalyser", "Rescan");
pub static GUI_RB_STOP: Tr = Tr::new("Arrêter", "Stop");
pub static GUI_RB_ELEVATE: Tr = Tr::new("Mode rapide (admin)", "Fast mode (admin)");
pub static GUI_RB_ELEVATE_HINT: Tr = Tr::new(
    "Relancer ScanDisk en administrateur (invite refusée au lancement, ou compte sans droits) : il lit alors directement la table des fichiers NTFS (MFT), 10 à 20 fois plus vite, et compte aussi les dossiers protégés.",
    "Restart ScanDisk as administrator (prompt declined at startup, or an account without rights): it then reads the NTFS file table (MFT) directly, 10 to 20 times faster, and also counts protected folders.",
);
pub static GUI_ELEVATE_CANCELLED: Tr = Tr::new(
    "Relance en administrateur annulée.",
    "Restart as administrator cancelled.",
);
pub static GUI_SLOW_SCAN_HINT: Tr = Tr::new(
    "Analyse classique, sans droits administrateur. Pour un disque entier, « Mode rapide (admin) » lit directement la table NTFS : 10 à 20 fois plus vite.",
    "Classic scan, without administrator rights. For a whole disk, “Fast mode (admin)” reads the NTFS table directly: 10 to 20 times faster.",
);
pub static GUI_RB_LOGICAL: Tr = Tr::new("Taille", "Size");
pub static GUI_RB_ALLOCATED: Tr = Tr::new("Taille allouée", "Allocated size");
pub static GUI_RB_BINARY: Tr = Tr::new("Kio, Mio, Gio", "KiB, MiB, GiB");
pub static GUI_RB_DECIMAL: Tr = Tr::new("Ko, Mo, Go", "kB, MB, GB");
pub static GUI_RB_PDF: Tr = Tr::new("PDF", "PDF");
pub static GUI_RB_HTML: Tr = Tr::new("HTML", "HTML");
pub static GUI_RB_CSV: Tr = Tr::new("CSV (Excel)", "CSV (Excel)");
pub static GUI_RB_JSON: Tr = Tr::new("JSON", "JSON");
pub static GUI_RB_THEME_SYSTEM: Tr = Tr::new("Système", "System");
pub static GUI_RB_THEME_LIGHT: Tr = Tr::new("Clair", "Light");
pub static GUI_RB_THEME_DARK: Tr = Tr::new("Sombre", "Dark");

// --- Barre latérale, barre d'outils et ligne de résumé (0.3.0) ----------------------------

pub static GUI_NAV_HOME: Tr = Tr::new("Accueil", "Home");
pub static GUI_NAV_OVERVIEW: Tr = Tr::new("Vue d'ensemble", "Overview");
pub static GUI_NAV_TYPES: Tr = Tr::new("Types", "Types");
pub static GUI_NAV_AGES: Tr = Tr::new("Âge des fichiers", "File age");
pub static GUI_NAV_SEARCH: Tr = Tr::new("Recherche", "Search");
pub static GUI_NAV_DUPLICATES: Tr = Tr::new("Doublons", "Duplicates");
pub static GUI_NAV_CHANGES: Tr = Tr::new("Évolution", "Changes");
pub static GUI_NAV_REPORTS: Tr = Tr::new("Rapports", "Reports");
pub static GUI_NAV_MIGRATION: Tr = Tr::new("Migration", "Migration");

// --- À quoi sert chaque page : sous son titre, et au survol dans la barre de gauche --------

pub static PAGE_HOME: Tr = Tr::new(
    "Choisissez un lecteur ou un dossier pour voir ce qui prend de la place.",
    "Choose a drive or folder to see what's taking up space.",
);
pub static PAGE_OVERVIEW: Tr = Tr::new(
    "Ce qui prend de la place, dossier par dossier.",
    "See what's taking up space, folder by folder.",
);
pub static PAGE_TYPES: Tr = Tr::new(
    "Voyez la place prise par chaque type de fichier : vidéos, photos, documents, etc.",
    "See how much space each file type uses, from videos and photos to documents.",
);
pub static PAGE_AGES: Tr = Tr::new(
    "Regroupez les fichiers par date de dernière modification, pas de dernière ouverture.",
    "See files grouped by when they were last modified, not when they were last opened.",
);
pub static PAGE_SEARCH: Tr = Tr::new(
    "Retrouvez un fichier par son nom, sa taille, sa date ou son type.",
    "Find a file by name, size, date, or type.",
);
pub static PAGE_DUPLICATES: Tr = Tr::new(
    "Les mêmes fichiers rangés à plusieurs endroits. Comparez les emplacements avant de retirer une copie.",
    "Find files with identical contents and compare their locations before removing a copy.",
);
pub static PAGE_MIGRATION: Tr = Tr::new(
    "Vous changez de disque ou de PC ? ScanDisk vous aide à préparer la copie, puis à la vérifier. Il ne copie pas les fichiers.",
    "Prepare a copy to another drive or PC, then check the result. ScanDisk doesn't copy the files.",
);
/// Au survol dans la barre de gauche, plus court que sous le titre.
pub static PAGE_MIGRATION_TIP: Tr = Tr::new(
    "Préparer une copie vers un autre disque ou un autre PC, puis la vérifier.",
    "Prepare a copy to another drive or PC, then check the result.",
);
pub static PAGE_CLEANUP: Tr = Tr::new(
    "Repérez ce qui pourrait libérer de la place et vérifiez avant de supprimer.",
    "See what could free up space and check it before deleting anything.",
);
pub static PAGE_CHANGES: Tr = Tr::new(
    "Comparez deux analyses pour voir quels dossiers ont grossi ou diminué.",
    "Compare two scans to see which folders grew or shrank.",
);
pub static PAGE_REPORTS: Tr = Tr::new(
    "Créez un rapport de l'analyse à conserver ou à remettre à un client.",
    "Create a scan report to keep or share with a client.",
);
pub static PAGE_PROGRAMS: Tr = Tr::new(
    "Voyez combien de place prennent les programmes détectés.",
    "See how much space the detected programs use.",
);
pub static PAGE_SIZE_MAP: Tr = Tr::new(
    "Repérez les gros fichiers : les plus volumineux occupent les plus grands rectangles.",
    "Spot large files: the largest ones take up the biggest rectangles.",
);

// --- Migration : problèmes de copie ------------------------------------------------------

pub static GUI_COPY_TITLE: Tr = Tr::new("Problèmes de copie possibles", "Potential copy issues");
pub static GUI_COPY_WAIT: Tr = Tr::new(
    "Les problèmes de copie seront cherchés à la fin de l'analyse.",
    "Copy problems will be checked when the scan finishes.",
);
pub static GUI_COPY_NONE: Tr = Tr::new("Aucun problème de copie", "No copy problems");
pub static GUI_COPY_NONE_DETAIL: Tr = Tr::new(
    "Aucun problème trouvé par les contrôles des chemins pour Windows, des tailles pour une clé en FAT32 et des noms pour OneDrive.",
    "No issues found in the checks for Windows paths, FAT32 file sizes and OneDrive names.",
);
/// Sous « Aucun problème », quand un élément décoché en a.
pub static GUI_COPY_NONE_CHECKED: Tr = Tr::new(
    "Aucun problème dans les éléments cochés",
    "No problems in the checked items",
);
pub static GUI_COPY_SEE_ALL: Tr = Tr::new("Voir tous les problèmes ({})", "See all problems ({})");
pub static GUI_COPY_SEE_CHECKED: Tr = Tr::new(
    "Voir seulement les éléments cochés",
    "See checked items only",
);
/// Sens de « FAT32 », au survol du mot.
pub static GUI_COPY_FAT32: Tr = Tr::new(
    "Format courant des clés USB et des cartes mémoire. Un fichier doit y faire moins de 4 Gio.",
    "A common format for USB drives and memory cards. Each file must be smaller than 4 GiB.",
);
pub static GUI_ESTIMATE_TITLE: Tr =
    Tr::new("Que voulez-vous copier ?", "What do you want to copy?");
pub static GUI_ESTIMATE_ALL: Tr = Tr::new("Tout cocher", "Check all");
pub static GUI_ESTIMATE_NONE: Tr = Tr::new("Tout décocher", "Uncheck all");
pub static GUI_ESTIMATE_MORE: Tr = Tr::new("Afficher les {} autres éléments", "Show {} more items");
pub static GUI_ESTIMATE_SELECTION: Tr = Tr::new("À copier", "To copy");
/// Entre deux nombres : « 340 fichiers et 86 dossiers ».
pub static GUI_ESTIMATE_AND: Tr = Tr::new("et", "and");
pub static GUI_ESTIMATE_NOTE: Tr = Tr::new(
    "Durées estimées, à ajuster dans Réglages.",
    "Estimated times, adjustable in Settings.",
);
pub static GUI_ESTIMATE_FILES: Tr = Tr::new("fichiers", "files");
pub static GUI_ESTIMATE_DIRS: Tr = Tr::new("dossiers", "folders");
pub static GUI_ESTIMATE_USB: Tr = Tr::new("Clé USB 3", "USB 3 drive");
pub static GUI_ESTIMATE_NETWORK: Tr = Tr::new("Réseau 1 Gbit/s", "1 Gbit/s network");
pub static GUI_ESTIMATE_MB_S: Tr = Tr::new("Mo/s", "MB/s");
pub static GUI_ESTIMATE_MS_FILE: Tr = Tr::new("ms par fichier", "ms per file");
pub static GUI_ESTIMATE_HINT: Tr = Tr::new(
    "Estimation : le volume au débit du support, plus un temps fixe par fichier. Débits réglables dans Réglages › Migration.",
    "Estimate: the amount of data at the speed of the media, plus a fixed time per file. Speeds can be set in Settings › Migration.",
);
pub static GUI_GROUP_MIGRATION: Tr = Tr::new(
    "Migration : débits de la durée estimée",
    "Migration: speeds for the estimated time",
);
pub static GUI_COL_PROBLEM: Tr = Tr::new("Problème", "Problem");
pub static GUI_COL_ITEMS: Tr = Tr::new("Éléments", "Items");
pub static COPY_LONG_PATHS: Tr = Tr::new(
    "Chemins de plus de 259 caractères",
    "Paths longer than 259 characters",
);
pub static COPY_LONG_PATHS_SHORT: Tr = Tr::new(
    "L'Explorateur Windows peut échouer. Raccourcissez-les.",
    "Windows File Explorer may fail. Shorten them.",
);
pub static COPY_LONG_PATHS_NONE: Tr = Tr::new(
    "Aucun chemin de plus de 259 caractères",
    "No paths longer than 259 characters",
);
pub static COPY_LONG_PATHS_HINT: Tr = Tr::new(
    "Si un dossier est listé, son contenu peut aussi être difficile à copier. Sous Windows, vous pouvez utiliser un outil qui prend en charge les chemins longs, comme Robocopy.",
    "If a folder is listed, its contents may also be difficult to copy. On Windows, you can use a tool that supports long paths, such as Robocopy.",
);
pub static COPY_LARGE_FILES: Tr = Tr::new("Fichiers de 4 Gio ou plus", "Files of 4 GiB or more");
pub static COPY_LARGE_FILES_SHORT: Tr = Tr::new(
    "Ces fichiers sont trop gros pour FAT32. Cette limite ne s'applique pas à exFAT ni à NTFS.",
    "These files are too large for FAT32. This limit doesn't apply to exFAT or NTFS.",
);
pub static COPY_LARGE_FILES_NONE: Tr = Tr::new(
    "Aucun fichier de 4 Gio ou plus",
    "No files of 4 GiB or more",
);
pub static COPY_LARGE_FILES_HINT: Tr = Tr::new(
    "Si possible, utilisez un lecteur déjà formaté en exFAT ou en NTFS. Si vous devez reformater la destination, sauvegardez d'abord ses fichiers ailleurs et vérifiez la sauvegarde : le formatage efface les données du volume choisi.",
    "If possible, use a drive that's already formatted as exFAT or NTFS. If you need to reformat the destination, back up its files somewhere else and check the backup first: formatting erases the data on the selected volume.",
);
pub static COPY_BAD_NAMES: Tr = Tr::new("Noms refusés par OneDrive", "Names refused by OneDrive");
pub static COPY_BAD_NAMES_SHORT: Tr = Tr::new(
    "Renommez-les si vous copiez vers OneDrive.",
    "Rename them if you're copying to OneDrive.",
);
pub static COPY_BAD_NAMES_NONE: Tr = Tr::new(
    "Aucun nom refusé par OneDrive",
    "No names refused by OneDrive",
);
pub static COPY_BAD_NAMES_HINT: Tr = Tr::new(
    "OneDrive et SharePoint refusent ces noms : caractères \" * : < > ? / \\ |, espace au début ou à la fin, point à la fin, noms réservés (CON, NUL, COM1…), fichiers temporaires d'Office (~$).",
    "OneDrive and SharePoint refuse these names: characters \" * : < > ? / \\ |, a space at the start or end, a period at the end, reserved names (CON, NUL, COM1…), Office temporary files (~$).",
);
pub static COPY_UNREADABLE: Tr = Tr::new("Éléments illisibles", "Unreadable items");
pub static COPY_UNREADABLE_SHORT: Tr = Tr::new(
    "Ces éléments peuvent ne pas être copiés. Vérifiez que vous pouvez les ouvrir.",
    "These items might not be copied. Check that you can open them.",
);
pub static COPY_UNREADABLE_NONE: Tr = Tr::new("Aucun élément illisible", "No unreadable items");
pub static COPY_TIME_UNDER_A_MINUTE: Tr = Tr::new("moins d'une minute", "less than a minute");

// --- Nettoyage : ce qui peut partir (D1) ---------------------------------------------------

pub static CLEAN_TEMP: Tr = Tr::new("Fichiers temporaires", "Temporary files");
pub static CLEAN_TEMP_HINT: Tr = Tr::new(
    "Fichiers laissés par Windows et les programmes (dossiers Temp). Le Nettoyage de disque supprime les fichiers temporaires qui ne sont plus utilisés ; les fichiers encore ouverts restent en place.",
    "Files left behind by Windows and programs (Temp folders). Disk Cleanup deletes temporary files that are no longer in use; files that are still open stay in place.",
);
pub static CLEAN_BROWSERS: Tr = Tr::new("Caches des navigateurs", "Browser caches");
pub static CLEAN_BROWSERS_HINT: Tr = Tr::new(
    "Copies de pages web gardées par Chrome, Edge, Brave et Firefox. Elles se vident dans chaque navigateur : Paramètres › Confidentialité › Effacer les données de navigation › Images et fichiers en cache. Les mots de passe et l'historique ne sont pas touchés.",
    "Copies of web pages kept by Chrome, Edge, Brave and Firefox. Clear them in each browser: Settings › Privacy › Clear browsing data › Cached images and files. Passwords and history are not affected.",
);
pub static CLEAN_TEAMS: Tr = Tr::new("Cache de Teams", "Teams cache");
pub static CLEAN_TEAMS_HINT: Tr = Tr::new(
    "Fichiers temporaires de Microsoft Teams. Quitter Teams (y compris dans la zone de notification), puis supprimer ces dossiers ; Teams les recrée au démarrage. Pour le nouveau Teams : Paramètres de Windows › Applications › Teams › Options avancées › Réinitialiser.",
    "Microsoft Teams temporary files. Quit Teams (including from the notification area), then delete these folders; Teams recreates them when it starts. For the new Teams: Windows Settings › Apps › Teams › Advanced options › Reset.",
);
pub static CLEAN_RECYCLE_BIN: Tr = Tr::new(
    "Corbeille",
    if cfg!(windows) {
        "Recycle Bin"
    } else {
        "Trash"
    },
);
pub static CLEAN_RECYCLE_BIN_HINT: Tr = Tr::new(
    "Fichiers supprimés mais encore récupérables. Vider la corbeille les efface définitivement : vérifiez d'abord avec l'utilisateur qu'il n'y a rien à récupérer.",
    if cfg!(windows) {
        "Deleted files that can still be recovered. Emptying the Recycle Bin erases them for good: check with the user first that there is nothing to recover."
    } else {
        "Deleted files that can still be recovered. Emptying the trash erases them for good: check with the user first that there is nothing to recover."
    },
);
pub static CLEAN_OTHER_BINS: Tr = Tr::new(
    "Corbeilles des autres comptes",
    "Other accounts' Recycle Bins",
);
pub static CLEAN_OTHER_BINS_HINT: Tr = Tr::new(
    "Fichiers supprimés par d'autres comptes de cet ordinateur, ou restés d'un compte supprimé ou d'une ancienne installation de Windows. Ils ne sont pas dans votre corbeille : Windows ne vous les montre pas et « Vider la corbeille… » n'y touche pas. Chaque compte vide sa propre corbeille.",
    "Files deleted by other accounts on this computer, or left over from a deleted account or a previous Windows installation. They are not in your Recycle Bin: Windows does not show them to you and “Empty the Recycle Bin…” leaves them alone. Each account empties its own Recycle Bin.",
);
pub static CLEAN_WINDOWS_OLD: Tr = Tr::new(
    "Ancienne installation de Windows",
    "Previous Windows installation",
);
pub static CLEAN_WINDOWS_OLD_HINT: Tr = Tr::new(
    "Windows.old garde la version précédente de Windows après une mise à jour majeure, pour revenir en arrière pendant 10 jours. Ensuite, le Nettoyage de disque l'enlève : « Nettoyer les fichiers système », puis « Installation(s) précédente(s) de Windows ».",
    "Windows.old keeps the previous version of Windows after a major update, so that you can go back for 10 days. After that, Disk Cleanup removes it: “Clean up system files”, then “Previous Windows installation(s)”.",
);
pub static CLEAN_UPDATES: Tr = Tr::new("Fichiers de Windows Update", "Windows Update files");
pub static CLEAN_UPDATES_HINT: Tr = Tr::new(
    "Mises à jour déjà téléchargées et installées. Le Nettoyage de disque les enlève : « Nettoyer les fichiers système », puis « Nettoyage de Windows Update ».",
    "Updates already downloaded and installed. Disk Cleanup removes them: “Clean up system files”, then “Windows Update Cleanup”.",
);
pub static CLEAN_RESTORE_POINTS: Tr = Tr::new("Points de restauration", "Restore points");
pub static CLEAN_RESTORE_POINTS_HINT: Tr = Tr::new(
    "System Volume Information contient les points de restauration et les clichés instantanés. Le dernier point est utile en cas de panne : Nettoyage de disque › Nettoyer les fichiers système › Autres options › Restauration du système et clichés instantanés supprime tous les points sauf le plus récent. Protection du système › Configurer › Supprimer les efface tous. Sans droits administrateur, la taille n'est souvent pas lisible.",
    "System Volume Information holds restore points and shadow copies. The latest point is useful if something breaks: Disk Cleanup › Clean up system files › More Options › System Restore and Shadow Copies deletes all points except the most recent one. System Protection › Configure › Delete removes all of them. Without administrator rights, the size often cannot be read.",
);
pub static CLEAN_APP_CACHE: Tr = Tr::new("Caches des applications", "Application caches");
pub static CLEAN_APP_CACHE_HINT: Tr = Tr::new(
    "Dossier ~/.cache : vignettes, caches des navigateurs et des applications, qui se recréent au besoin. Fermer les applications, puis vider le dossier, ou utiliser BleachBit.",
    "The ~/.cache folder: thumbnails, browser and application caches, recreated when needed. Close the applications, then empty the folder, or use BleachBit.",
);
pub static CLEAN_PACKAGES: Tr = Tr::new("Cache des paquets", "Package cache");
pub static CLEAN_PACKAGES_HINT: Tr = Tr::new(
    "Paquets déjà installés, gardés en cache par le gestionnaire de paquets. Sans eux, il faut retélécharger un paquet pour le réinstaller, et revenir à une ancienne version peut devenir impossible. Arch : « paccache -rk1 » (paquet pacman-contrib) ne garde qu'une version en cache par paquet ; Debian, Ubuntu : « sudo apt clean » ; Fedora : « sudo dnf clean packages ».",
    "Packages already installed, kept in cache by the package manager. Without them, a package must be downloaded again to reinstall it, and going back to an older version may no longer be possible. Arch: “paccache -rk1” (from pacman-contrib) keeps only one cached version per package; Debian, Ubuntu: “sudo apt clean”; Fedora: “sudo dnf clean packages”.",
);
pub static CLEAN_JOURNAL: Tr = Tr::new("Journal du système", "System journal");
pub static CLEAN_JOURNAL_HINT: Tr = Tr::new(
    "Journaux de systemd. « sudo journalctl --vacuum-size=200M » supprime les plus anciens journaux archivés jusqu'à ramener les archives sous 200 Mo ; les journaux en cours ne sont pas touchés.",
    "systemd logs. “sudo journalctl --vacuum-size=200M” removes the oldest archived journal files until the archives take up less than 200 MB; active logs are not affected.",
);

pub static CLEAN_TEMP_ACTION: Tr = Tr::new(
    "Nettoyage de disque › Fichiers temporaires",
    "Disk Cleanup › Temporary files",
);
pub static CLEAN_BROWSERS_ACTION: Tr = Tr::new(
    "Dans chaque navigateur : Effacer les données de navigation › Images et fichiers en cache",
    "In each browser: Clear browsing data › Cached images and files",
);
pub static CLEAN_TEAMS_ACTION: Tr = Tr::new(
    "Quitter Teams, puis vider son cache (ou réinitialiser le nouveau Teams)",
    "Quit Teams, then clear its cache (or reset the new Teams)",
);
pub static CLEAN_RECYCLE_BIN_ACTION: Tr = Tr::new(
    "Vider la corbeille, avec l'accord de l'utilisateur",
    if cfg!(windows) {
        "Empty the Recycle Bin, with the user's agreement"
    } else {
        "Empty the trash, with the user's agreement"
    },
);
pub static CLEAN_OTHER_BINS_ACTION: Tr = Tr::new(
    "Vider la corbeille depuis chaque compte concerné",
    "Empty the Recycle Bin from each account concerned",
);
pub static CLEAN_WINDOWS_OLD_ACTION: Tr = Tr::new(
    "Nettoyage de disque › Nettoyer les fichiers système › Installation(s) précédente(s) de Windows",
    "Disk Cleanup › Clean up system files › Previous Windows installation(s)",
);
pub static CLEAN_UPDATES_ACTION: Tr = Tr::new(
    "Nettoyage de disque › Nettoyer les fichiers système › Nettoyage de Windows Update",
    "Disk Cleanup › Clean up system files › Windows Update Cleanup",
);
pub static CLEAN_RESTORE_POINTS_ACTION: Tr = Tr::new(
    "Nettoyage de disque › Nettoyer les fichiers système › Autres options : supprimer les points de restauration sauf le plus récent",
    "Disk Cleanup › Clean up system files › More Options: delete all restore points except the most recent one",
);
pub static CLEAN_APP_CACHE_ACTION: Tr = Tr::new(
    "Vider ~/.cache, applications fermées (ou BleachBit)",
    "Empty ~/.cache with the applications closed (or BleachBit)",
);
pub static CLEAN_PACKAGES_ACTION: Tr = Tr::new(
    "paccache -rk1 (pacman-contrib), sudo apt clean ou sudo dnf clean packages",
    "paccache -rk1 (pacman-contrib), sudo apt clean or sudo dnf clean packages",
);
pub static CLEAN_JOURNAL_ACTION: Tr = Tr::new(
    "sudo journalctl --vacuum-size=200M",
    "sudo journalctl --vacuum-size=200M",
);
pub static SHORTCUT_UNINSTALL: Tr = Tr::new("Désinstaller un programme", "Uninstall a program");
pub static SHORTCUT_DISK_CLEANUP: Tr = Tr::new("Nettoyage de disque", "Disk Cleanup");
pub static SHORTCUT_FREE_UP_SPACE: Tr = Tr::new("Libérer de l'espace…", "Free up space…");
pub static REPORT_RECO: Tr = Tr::new("Recommandations", "Recommendations");
pub static REPORT_RECO_CAN_FREE: Tr = Tr::new("Vous pouvez libérer jusqu'à", "You can free up to");
pub static REPORT_RECO_TO_CHECK: Tr =
    Tr::new("à vérifier avant de supprimer", "to check before deleting");
pub static CLEAN_NO_GOING_BACK: Tr = Tr::new(
    "Supprimer l'ancienne installation de Windows ou les points de restauration empêche de revenir en arrière.",
    "Deleting the previous Windows installation or the restore points makes it impossible to go back.",
);
pub static REPORT_RECO_WHAT: Tr = Tr::new("Ce qui peut partir", "What could go");
pub static REPORT_RECO_HOW: Tr = Tr::new("Comment", "How");
pub static REPORT_RECO_DUPLICATES: Tr = Tr::new(
    "Doublons à trier avec l'utilisateur",
    "Duplicates to sort out with the user",
);
pub static REPORT_RECO_PROGRAMS: Tr = Tr::new(
    "À laisser en place : des programmes peuvent avoir besoin de ces copies",
    "Leave in place: programs may need these copies",
);
/// Doublons d'un côté dans un tableau : « Doublons : fichiers personnels ».
pub static REPORT_RECO_DUP_PERSONAL: Tr = Tr::new(
    "Doublons : fichiers personnels",
    "Duplicates: personal files",
);
pub static REPORT_RECO_DUP_PROGRAMS: Tr = Tr::new(
    "Doublons : programmes et autres",
    "Duplicates: programs and other files",
);
pub static GUI_NAV_CLEANUP: Tr = Tr::new("Nettoyage", "Cleanup");
pub static GUI_CLEAN_WAIT: Tr = Tr::new(
    "Ce qui peut partir sera chiffré à la fin de l'analyse.",
    "What could go will be measured when the scan finishes.",
);
pub static GUI_CLEAN_NONE: Tr = Tr::new("Rien à libérer ici", "Nothing to free here");
pub static GUI_CLEAN_NONE_DETAIL: Tr = Tr::new(
    "Aucun emplacement connu (fichiers temporaires, caches, corbeille, Windows.old…) dans le dossier analysé. Analysez le disque entier pour vérifier plus d'emplacements.",
    if cfg!(windows) {
        "No known location (temporary files, caches, Recycle Bin, Windows.old…) in the scanned folder. Scan the whole disk to check more locations."
    } else {
        "No known location (temporary files, caches, trash, Windows.old…) in the scanned folder. Scan the whole disk to check more locations."
    },
);
pub static GUI_CLEAN_TOTAL: Tr = Tr::new(
    "peuvent être libérés : des pistes à vérifier",
    "can be freed: leads to check",
);
/// Sous la phrase de la page.
pub static GUI_CLEAN_NOTE: Tr = Tr::new(
    "ScanDisk ne supprime définitivement les fichiers de la corbeille que si vous confirmez son vidage.",
    if cfg!(windows) {
        "ScanDisk permanently deletes files from the Recycle Bin only if you confirm that you want to empty it."
    } else {
        "ScanDisk permanently deletes files from the trash only if you confirm that you want to empty it."
    },
);
pub static GUI_CLEAN_OPEN_CLEANMGR: Tr =
    Tr::new("Ouvrir le Nettoyage de disque", "Open Disk Cleanup");
pub static GUI_CLEAN_OPEN_PROTECTION: Tr =
    Tr::new("Ouvrir la Protection du système", "Open System Protection");
pub static GUI_CLEAN_COL_WHAT: Tr = Tr::new("Ce qui peut partir", "What could go");
pub static GUI_CLEAN_COL_SIZE: Tr = Tr::new("Dossiers", "Folders");
pub static GUI_CLEAN_EMPTY: Tr = Tr::new(
    "Vider la corbeille…",
    if cfg!(windows) {
        "Empty the Recycle Bin…"
    } else {
        "Empty the trash…"
    },
);
#[cfg(not(windows))]
pub static GUI_CLEAN_EMPTY_CONFIRM: Tr = Tr::new(
    "Vider définitivement la corbeille de la session (dossier personnel et autres disques)",
    "Permanently empty the session's trash (home folder and other disks)",
);
#[cfg(windows)]
pub static GUI_CLEAN_EMPTY_CONFIRM: Tr = Tr::new(
    "Vider définitivement la corbeille de ce lecteur",
    "Permanently empty this drive's Recycle Bin",
);
#[cfg(not(windows))]
pub static GUI_CLEAN_EMPTY_SCOPE: Tr = Tr::new(
    "La corbeille est vidée en entier, sur tous les disques, y compris ce qui n'apparaît pas dans cette analyse.",
    "The whole trash is emptied, on every disk, including what does not appear in this scan.",
);
#[cfg(windows)]
pub static GUI_CLEAN_EMPTY_SCOPE: Tr = Tr::new(
    "La corbeille de ce lecteur est vidée en entier, y compris ce qui n'apparaît pas dans cette analyse.",
    "This drive's whole Recycle Bin is emptied, including what does not appear in this scan.",
);
pub static GUI_CLEAN_EMPTY_IN_SCAN: Tr = Tr::new("Dans cette analyse :", "In this scan:");
pub static GUI_CLEAN_ITEM: Tr = Tr::new("élément", "item");
pub static GUI_CLEAN_ITEMS: Tr = Tr::new("éléments", "items");
pub static GUI_CLEAN_MEASURING: Tr = Tr::new(
    "Mesure de la corbeille…",
    if cfg!(windows) {
        "Measuring the Recycle Bin…"
    } else {
        "Measuring the trash…"
    },
);
pub static GUI_CLEAN_ALREADY_EMPTY: Tr = Tr::new(
    "La corbeille de la session est déjà vide.",
    if cfg!(windows) {
        "The Recycle Bin is already empty."
    } else {
        "The session's trash is already empty."
    },
);
pub static GUI_CLEAN_MEASURE_FAILED: Tr = Tr::new(
    "La corbeille n'a pas pu être mesurée",
    if cfg!(windows) {
        "The Recycle Bin could not be measured"
    } else {
        "The trash could not be measured"
    },
);
pub static GUI_CLEAN_BIN_CHANGED: Tr = Tr::new(
    "La taille ou le nombre d'éléments de la corbeille a changé depuis la mesure. Voici son nouveau contenu : confirmez de nouveau pour la vider.",
    if cfg!(windows) {
        "The size or number of items in the Recycle Bin has changed since it was measured. Here is its new content: confirm again to empty it."
    } else {
        "The size or number of items in the trash has changed since it was measured. Here is its new content: confirm again to empty it."
    },
);
pub static GUI_CLEAN_MOUNTED: Tr = Tr::new(
    "Un disque, un partage réseau ou un autre dossier est encore monté à l'intérieur de la corbeille. Vider la corbeille peut effacer définitivement les fichiers accessibles par ce montage. Pour les conserver, cliquez sur « Annuler », puis démontez les emplacements concernés avant de réessayer.",
    "A drive, network share or another folder is still mounted inside the trash. Emptying the trash can permanently delete files on that mount. To keep those files, click “Cancel”, then unmount the affected locations before trying again.",
);
pub static GUI_CLEAN_EMPTY_YES: Tr = Tr::new("Vider", "Empty");
pub static GUI_CLEAN_EMPTY_NO: Tr = Tr::new("Annuler", "Cancel");
pub static GUI_CLEAN_EMPTYING: Tr = Tr::new(
    "Vidage de la corbeille…",
    if cfg!(windows) {
        "Emptying the Recycle Bin…"
    } else {
        "Emptying the trash…"
    },
);
pub static GUI_CLEAN_EMPTIED: Tr = Tr::new(
    "Corbeille vidée.",
    if cfg!(windows) {
        "Recycle Bin emptied."
    } else {
        "Trash emptied."
    },
);
pub static GUI_CLEAN_EMPTY_FAILED: Tr = Tr::new(
    "La corbeille n'a pas pu être vidée",
    if cfg!(windows) {
        "The Recycle Bin could not be emptied"
    } else {
        "The trash could not be emptied"
    },
);
pub static GUI_CLEAN_EMPTY_LIVE_ONLY: Tr = Tr::new(
    "Analyse rouverte : la corbeille se vide depuis une analyse en direct du disque.",
    if cfg!(windows) {
        "Reopened scan: the Recycle Bin can only be emptied from a live scan of the disk."
    } else {
        "Reopened scan: the trash can only be emptied from a live scan of the disk."
    },
);
pub static GUI_FREE_UP_TITLE: Tr = Tr::new("Libérer de l'espace ?", "Free up space?");
pub static GUI_FREE_UP_CONFIRM: Tr = Tr::new("Libérer de l'espace", "Free up space");
pub static GUI_FREE_UP_NOTE: Tr = Tr::new(
    "OneDrive peut retirer les copies locales des fichiers synchronisés. Les copies en ligne sont gardées. Les fichiers restent visibles dans l'Explorateur, et il faudra une connexion internet pour les rouvrir.",
    "OneDrive can remove the local copies of synced files. The online copies are kept. The files remain visible in File Explorer and need an internet connection to open again.",
);
pub static GUI_FREE_UP_DONE: Tr = Tr::new(
    "Libération demandée à OneDrive pour",
    "OneDrive was asked to free up space for",
);
pub static GUI_FREE_UP_ITEMS: Tr = Tr::new("éléments", "items");
pub static GUI_FREE_UP_ITEMS_FAILED: Tr = Tr::new("en échec", "failed");
pub static GUI_FREE_UP_RESCAN: Tr = Tr::new(
    "Relancez l'analyse du dossier pour voir la place gagnée.",
    "Scan the folder again to see the space gained.",
);
pub static GUI_FREE_UP_FAILED: Tr = Tr::new(
    "Impossible de libérer l'espace de",
    "Could not free up space for",
);
pub static GUI_FREE_UP_ITEMS_SKIPPED: Tr = Tr::new(
    "hors synchronisation, laissés tels quels",
    "not synced, left as they are",
);
pub static GUI_FREE_UP_ITEMS_SKIPPED_ONE: Tr = Tr::new(
    "hors synchronisation, laissé tel quel",
    "not synced, left as it is",
);
pub static FREE_UP_NOT_SYNCED: Tr = Tr::new(
    "ce dossier n'est pas synchronisé par OneDrive (ni par un autre service en ligne). Rien n'y est gardé en ligne, il n'y a rien à libérer.",
    "this folder is not synced by OneDrive (or by another online service). Nothing in it is kept online, so there is nothing to free up.",
);
pub static FREE_UP_THROUGH_LINK: Tr = Tr::new(
    "le chemin passe par un lien ou une jonction. Action refusée.",
    "the path goes through a link or a junction. Action refused.",
);

// --- Migration : vérification d'une copie ------------------------------------------------

pub static CHECK_MISSING: Tr = Tr::new("Absents de la copie", "Missing from the copy");
pub static CHECK_MISSING_HINT: Tr = Tr::new(
    "Ces éléments de la source ne sont pas dans la copie (un dossier absent est listé seul, avec ses fichiers). Les recopier avant d'éteindre l'ancien poste ou serveur.",
    "These items of the source are not in the copy (a missing folder is listed on its own, with its files). Copy them again before switching off the old computer or server.",
);
pub static CHECK_LINK: Tr = Tr::new("Liens au lieu de copies", "Links instead of copies");
pub static CHECK_LINK_HINT: Tr = Tr::new(
    "Dans la copie, un lien (jonction ou lien symbolique) remplace un vrai dossier ou fichier de la source, renvoie ailleurs que le lien de la source, ou ne mène nulle part : les données ne sont pas copiées. Vérifier pour chaque élément s'il doit être un lien ou un vrai fichier ou dossier, puis corriger la copie.",
    "In the copy, a link (junction or symbolic link) replaces a real folder or file of the source, points somewhere other than the source's link, or leads nowhere: the data is not copied. Check whether each item should be a link or a regular file or folder, then repair the copy.",
);
pub static CHECK_EXTRA: Tr = Tr::new("En plus dans la copie", "Extra in the copy");
pub static CHECK_EXTRA_HINT: Tr = Tr::new(
    "La copie contient ces éléments, absents de la source : fichiers ajoutés depuis, ou fichiers créés par le système (Thumbs.db, desktop.ini). Rien à faire en général.",
    "The copy contains these items, which are not in the source: files added since, or files created by the system (Thumbs.db, desktop.ini). Usually nothing to do.",
);
pub static CHECK_SIZE: Tr = Tr::new("Taille différente", "Different size");
pub static CHECK_SIZE_HINT: Tr = Tr::new(
    "Même nom, mais pas la même taille : copie interrompue, ou fichier modifié d'un côté depuis la copie.",
    "Same name, but not the same size: interrupted copy, or a file changed on one side since the copy.",
);
pub static CHECK_DATE: Tr = Tr::new("Date différente", "Different date");
pub static CHECK_DATE_HINT: Tr = Tr::new(
    "Même taille, mais une date de modification différente de plus de 2 secondes : fichier modifié depuis, ou outil de copie qui ne garde pas les dates. Le contenu peut être identique ; cocher « Vérifier aussi le contenu » pour le savoir.",
    "Same size, but a modification date that differs by more than 2 seconds: file changed since, or a copy tool that does not keep dates. The content may be identical; tick “Also check the content” to find out.",
);
/// Contenu comparé et identique.
pub static CHECK_DATE_SAME_HINT: Tr = Tr::new(
    "Même taille et même contenu, mais les dates de modification diffèrent de plus de 2 secondes. L'outil de copie n'a peut-être pas conservé la date d'origine.",
    "Same size and contents, but the modification times differ by more than 2 seconds. The copy tool may not have preserved the original timestamp.",
);
/// Contenu demandé, mais fichiers en ligne non comparés.
pub static CHECK_DATE_ONLINE_HINT: Tr = Tr::new(
    "Même taille, mais les dates de modification diffèrent de plus de 2 secondes. Sans comparer le contenu, ScanDisk ne peut pas dire s'il est identique.",
    "Same size, but the modification times differ by more than 2 seconds. Without comparing the contents, ScanDisk can't tell whether they match.",
);
pub static CHECK_CONTENT: Tr = Tr::new("Contenu différent", "Different content");
pub static CHECK_CONTENT_HINT: Tr = Tr::new(
    "Même taille et même date de modification, mais un contenu différent. Vérifier quel exemplaire est le bon avant de le recopier.",
    "The files have the same size and modification date but different contents. Check which copy is correct before copying it again.",
);
pub static CHECK_UNREADABLE: Tr = Tr::new("Illisibles", "Unreadable");
pub static CHECK_CASE: Tr = Tr::new("Casse différente", "Different case");
pub static CHECK_CASE_HINT: Tr = Tr::new(
    "Retrouvés dans la copie sous un nom aux majuscules et minuscules différentes (copie vers Windows, un NAS ou OneDrive). Les données sont là, mais pour Linux et certains NAS ce sont deux noms différents : vérifier les raccourcis et scripts qui les citent.",
    "Found in the copy under a name with different upper and lower case letters (copy to Windows, a NAS or OneDrive). The data is there, but for Linux and some NAS these are two different names: check the shortcuts and scripts that refer to them.",
);
pub static CHECK_UNICODE: Tr = Tr::new("Forme Unicode différente", "Different Unicode form");
pub static CHECK_UNICODE_HINT: Tr = Tr::new(
    "Même nom à l'écran, mais les lettres accentuées sont codées autrement (précomposées d'un côté, lettre et accent séparés de l'autre, comme sur un Mac ou certains NAS). Les données sont là ; certains logiciels peuvent pourtant ne pas reconnaître le nom.",
    "Same name on screen, but accented letters are encoded differently (precomposed on one side, letter and accent separate on the other, as on a Mac or some NAS). The data is there; some software may still not recognize the name.",
);
pub static CHECK_ONLINE: Tr = Tr::new(
    "En ligne : contenu non comparé",
    "Online: contents not compared",
);
pub static CHECK_ONLINE_HINT: Tr = Tr::new(
    "Ces fichiers sont gardés seulement en ligne (OneDrive…), d'un côté ou de l'autre : les lire les téléchargerait. Leur taille et leur date ont été comparées, pas leur contenu.",
    "These files are kept only online (OneDrive…), on one side or the other: reading them would download them. Their size and date were compared, not their content.",
);
pub static CHECK_ONLINE_NOTE: Tr = Tr::new(
    "Le contenu de {} fichiers en ligne uniquement n'a pas été comparé, pour ne pas les télécharger.",
    "The content of {} online-only files was not compared, to avoid downloading them.",
);
pub static CHECK_ONLINE_NOTE_ONE: Tr = Tr::new(
    "Le contenu de {} fichier en ligne uniquement n'a pas été comparé, pour ne pas le télécharger.",
    "The content of {} online-only file was not compared, to avoid downloading it.",
);
pub static CHECK_TOO_DEEP: Tr = Tr::new("Non comparés (trop profonds)", "Not compared (too deep)");
pub static CHECK_TOO_DEEP_HINT: Tr = Tr::new(
    "Ces dossiers sont à plus de 512 niveaux de la racine : leur contenu n'a pas été comparé. Une telle profondeur vient souvent d'une boucle de dossiers ; les vérifier à la main.",
    "These folders are more than 512 levels below the root: their content was not compared. Such depth usually comes from a folder loop; check them by hand.",
);
pub static GUI_MIGRATION_BEFORE: Tr = Tr::new("Avant la copie", "Before the copy");
pub static GUI_MIGRATION_AFTER: Tr = Tr::new("Après la copie", "After the copy");
/// Entre les deux boutons : l'étape que ScanDisk ne fait pas.
pub static GUI_MIGRATION_COPY: Tr = Tr::new(
    "Vous copiez avec votre outil habituel",
    "You copy with your usual tool",
);
pub static GUI_MIGRATION_COPY_SHORT: Tr = Tr::new("Vous copiez", "You copy");
pub static GUI_CHECK_TITLE: Tr = Tr::new("Tout est-il bien arrivé ?", "Check the copy");
/// « {} » : `GUI_CHECK_WHOLE`, en gras.
pub static GUI_CHECK_INTRO: Tr = Tr::new(
    "Montrez à ScanDisk où se trouve la copie. Il la compare à {}, même aux éléments que vous avez décochés, et montre ce qui manque, ce qui diffère ou ce qui est en plus.",
    "Choose where the copy is stored. ScanDisk compares it with {}, including unchecked items, and lists anything missing, different, or extra.",
);
pub static GUI_CHECK_WHOLE: Tr = Tr::new("toute l'analyse", "all items from the original scan");
pub static GUI_CHECK_PICK: Tr = Tr::new("Choisir la copie…", "Choose the copy…");
pub static GUI_CHECK_NO_COPY: Tr = Tr::new("Aucune copie choisie", "No copy chosen");
pub static GUI_CHECK_CONTENT: Tr = Tr::new("Vérifier aussi le contenu", "Also check the content");
pub static GUI_CHECK_CONTENT_HINT: Tr = Tr::new(
    "ScanDisk compare aussi le contenu des fichiers présents des deux côtés. Cette vérification prend plus de temps.",
    "ScanDisk also compares the contents of files found on both sides. This check takes longer.",
);
pub static GUI_CHECK_RUN: Tr = Tr::new("Vérifier", "Check");
pub static GUI_CHECK_STOP: Tr = Tr::new("Arrêter", "Stop");
pub static GUI_CHECK_SCANNING: Tr = Tr::new("Analyse de la copie", "Scanning the copy");
pub static GUI_CHECK_ITEMS: Tr = Tr::new("éléments", "items");
pub static GUI_CHECK_READING: Tr = Tr::new("Relecture du contenu", "Reading the content again");
pub static GUI_CHECK_FAILED: Tr = Tr::new("Vérification impossible", "Cannot check");
pub static GUI_CHECK_COMPLETE: Tr = Tr::new("Copie complète", "Copy complete");
pub static GUI_CHECK_INCOMPLETE: Tr = Tr::new("Copie incomplète", "Copy incomplete");
/// Aucun écart, contenu non comparé partout. « {read} » sur « {all} » fichiers.
pub static GUI_CHECK_PARTIAL: Tr = Tr::new(
    "Aucun fichier manquant · contenu comparé pour {read} fichiers sur {all}",
    "No missing files · contents compared for {read} of {all} files",
);
pub static GUI_CHECK_COMPARED: Tr = Tr::new("fichiers comparés", "files compared");
pub static GUI_CHECK_BY_CONTENT: Tr = Tr::new("taille, date et contenu", "size, date and content");
pub static GUI_CHECK_BY_SIZE_DATE: Tr = Tr::new("taille et date seulement", "size and date only");
pub static GUI_CHECK_BY_CONTENT_PARTLY: Tr = Tr::new(
    "taille et date, contenu comparé en partie",
    "size and modification date, some contents compared",
);
/// « {n} » : nombre de fichiers ; « {size} » : taille à télécharger.
pub static GUI_CHECK_DOWNLOAD: Tr = Tr::new(
    "Télécharger les {n} fichiers en ligne ({size})",
    "Download {n} online-only files ({size})",
);
pub static GUI_CHECK_DOWNLOAD_ONE: Tr = Tr::new(
    "Télécharger le fichier en ligne ({size})",
    "Download the online-only file ({size})",
);
pub static GUI_CHECK_DOWNLOAD_HINT: Tr = Tr::new(
    "Cochez cette case pour télécharger les fichiers conservés uniquement en ligne (par exemple dans OneDrive) et comparer leur contenu. Sinon, ScanDisk compare seulement leur taille et leur date de modification.",
    "Select this option to download online-only files (for example, from OneDrive) and compare their contents. Otherwise, ScanDisk checks only their size and modification date.",
);
pub static GUI_CHECK_PARTIAL_ONE: Tr = Tr::new(
    "Aucun fichier manquant · contenu comparé pour {read} fichier sur {all}",
    "No missing files · contents compared for {read} of {all} files",
);
/// « {box} » : libellé de la case, sans la taille ; « {run} » : `GUI_CHECK_RUN`.
pub static GUI_CHECK_DOWNLOAD_WHERE: Tr = Tr::new(
    "Pour comparer aussi ce contenu, cochez « {box} » plus haut, puis cliquez sur « {run} ».",
    "To compare the contents too, select “{box}” above, then click “{run}”.",
);
/// « {} » : place libre.
pub static GUI_CHECK_DOWNLOAD_SPACE: Tr = Tr::new(
    "Place libre insuffisante pour tout télécharger : {} libres.",
    "Not enough free space to download everything: {} free.",
);
pub static GUI_CHECK_DOWNLOAD_MORE: Tr = Tr::new(
    "La copie contient aussi des fichiers en ligne uniquement. Le téléchargement serait plus volumineux que prévu ; aucun fichier n'a été téléchargé. Cochez de nouveau la case pour accepter la nouvelle taille.",
    "The copy also contains online-only files. The download would be larger than expected; no files were downloaded. Select the option again to accept the new download size.",
);
pub static GUI_CHECK_IDENTICAL: Tr = Tr::new(
    "Aucune différence trouvée dans les vérifications effectuées",
    "No differences found in the checks performed",
);
pub static GUI_COL_GAP: Tr = Tr::new("Écart", "Difference");
pub static GUI_CHECK_COL_PATH: Tr = Tr::new("Chemin", "Path");
pub static GUI_CHECK_COL_SOURCE: Tr = Tr::new("Source", "Source");
pub static GUI_CHECK_COL_COPY: Tr = Tr::new("Copie", "Copy");
pub static CHECK_UNREADABLE_HINT: Tr = Tr::new(
    "ScanDisk n'a pas pu lire ces éléments d'un côté ou de l'autre : la vérification est incomplète pour eux.",
    "ScanDisk could not read these items on one side or the other: the check is incomplete for them.",
);
pub static COPY_UNREADABLE_HINT: Tr = Tr::new(
    "ScanDisk n'a pas pu les lire : une copie avec les mêmes droits échouera aussi. Relancer en administrateur, ou vérifier les autorisations.",
    "ScanDisk could not read them: a copy with the same permissions will fail too. Run again as administrator, or check the permissions.",
);
pub static GUI_SIDE_EXPAND: Tr = Tr::new("Afficher les noms", "Show names");
pub static GUI_SIDE_COLLAPSE: Tr = Tr::new("Réduire aux icônes", "Show icons only");
pub static GUI_SIDE_DRIVES: Tr = Tr::new("Lecteurs", "Drives");
pub static GUI_SIDE_DRIVES_REFRESH: Tr = Tr::new(
    "Actualiser la liste des lecteurs",
    "Refresh the list of drives",
);
pub static GUI_SIDE_HEALTH: Tr = Tr::new("Santé", "Health");
pub static GUI_SIDE_SAVED: Tr = Tr::new("Analyses enregistrées", "Saved scans");
pub static GUI_SIDE_OPEN: Tr = Tr::new("Ouvrir…", "Open…");
pub static GUI_SIDE_SAVE: Tr = Tr::new("Enregistrer…", "Save…");
pub static GUI_SIDE_COMPARE: Tr = Tr::new("Comparer…", "Compare…");
pub static GUI_SIDE_OPEN_HINT: Tr = Tr::new(
    "Rouvrir une analyse enregistrée (fichier .scandisk)",
    "Reopen a saved scan (.scandisk file)",
);
pub static GUI_SIDE_SAVE_HINT: Tr = Tr::new(
    "Enregistrer cette analyse pour la rouvrir ou la comparer plus tard",
    "Save this scan to reopen or compare it later",
);
pub static GUI_SIDE_COMPARE_HINT: Tr = Tr::new(
    "Comparer cette analyse à une analyse enregistrée (onglet « Évolution »)",
    "Compare this scan with a saved scan (“Changes” tab)",
);
pub static GUI_SIDE_OF: Tr = Tr::new("sur", "of");
pub static GUI_TB_REPORT: Tr = Tr::new("Créer le rapport", "Create report");
pub static GUI_TB_SETTINGS: Tr = Tr::new("Réglages", "Settings");
pub static GUI_TB_RING_HINT: Tr = Tr::new(
    "Afficher ou masquer l'anneau de répartition, à droite",
    "Show or hide the breakdown ring, on the right",
);
pub static GUI_TB_SIZE_MAP_HINT: Tr = Tr::new(
    "Afficher ou masquer la carte des tailles, en bas",
    "Show or hide the treemap, at the bottom",
);
pub static GUI_TB_CHART: Tr = Tr::new("Graphique", "Chart");
pub static GUI_TB_ZOOM: Tr = Tr::new("Zoom", "Zoom");
pub static GUI_SUM_USED_OF: Tr = Tr::new("utilisés sur", "used of");
pub static GUI_SUM_DISK: Tr = Tr::new("Espace du lecteur", "Drive space");
pub static GUI_SUM_FOLDER_TITLE: Tr = Tr::new("Dossier analysé", "Scanned folder");
pub static GUI_SUM_DRIVE_TITLE: Tr = Tr::new("Lecteur analysé", "Scanned drive");
pub static GUI_SUM_THIS_FOLDER: Tr = Tr::new("Ce dossier", "This folder");
pub static GUI_SUM_THIS_SCAN: Tr = Tr::new("Cette analyse", "This scan");
pub static GUI_SUM_PARTIAL: Tr = Tr::new("total partiel", "partial total");
pub static GUI_SUM_PARTIAL_HINT: Tr = Tr::new(
    "Des éléments n'ont pas pu être lus : la taille réelle peut être plus grande.",
    "Some items could not be read: the actual size may be larger.",
);
pub static GUI_SUM_SHARE: Tr = Tr::new("Partage réseau", "Network share");
pub static GUI_SUM_FREE_ON_SERVER: Tr = Tr::new("libres sur le serveur", "free on the server");
pub static GUI_SUM_ALLOCATED_HINT: Tr =
    Tr::new("Taille allouée sur le disque :", "Allocated size on disk:");
pub static GUI_SUM_FILES_LOWER: Tr = Tr::new("fichiers", "files");
pub static GUI_SUM_DIRS_LOWER: Tr = Tr::new("dossiers", "folders");
pub static GUI_SUM_ERROR_ONE: Tr = Tr::new("élément inaccessible", "item could not be accessed");
pub static GUI_SUM_ERROR_MANY: Tr =
    Tr::new("éléments inaccessibles", "items could not be accessed");
pub static GUI_SUM_UNSCANNED: Tr = Tr::new(
    "Non analysé (inaccessible ou hors de l'analyse)",
    "Not scanned (inaccessible or outside the scan)",
);
pub static GUI_SUM_REST_OF_DISK: Tr = Tr::new("Autre espace utilisé", "Other used space");
pub static GUI_SUM_FREE_LEGEND: Tr = Tr::new("Libre", "Free");
pub static GUI_REPORT_CLIENT: Tr = Tr::new("Client", "Client");
pub static GUI_REPORT_CLIENT_HINT: Tr =
    Tr::new("Nom du client (facultatif)", "Client name (optional)");
pub static GUI_REPORT_COMPUTER: Tr = Tr::new("Ordinateur", "Computer");
pub static GUI_REPORT_COMPUTER_NOTE: Tr = Tr::new(
    "Repris du nom du PC et de la session de l'analyse",
    "Taken from the PC name and the session of the scan",
);
pub static GUI_REPORT_FORMAT: Tr = Tr::new("Format", "Format");
pub static GUI_REPORT_GENERATE: Tr = Tr::new("Générer le rapport…", "Generate report…");
pub static GUI_REPORT_EXPORT_DATA: Tr = Tr::new("Exporter les données…", "Export data…");
pub static GUI_REPORT_SAVED_IN: Tr = Tr::new("Dernier enregistrement dans", "Last saved in");
pub static GUI_REPORT_RECENT: Tr = Tr::new("Rapports récents", "Recent reports");
pub static GUI_REPORT_RECENT_EMPTY: Tr = Tr::new(
    "Aucun rapport pour l'instant : chaque rapport produit s'affiche ici avec son emplacement.",
    "No reports yet: each report you create is shown here with its location.",
);
pub static GUI_REPORT_COL_NAME: Tr = Tr::new("Fichier", "File");
pub static GUI_REPORT_COL_FOLDER: Tr = Tr::new("Dossier", "Folder");
pub static GUI_REPORT_COL_DATE: Tr = Tr::new("Créé", "Created");
pub static GUI_REPORT_OPEN_HINT: Tr = Tr::new(
    "Ouvrir avec l'application par défaut",
    "Open with the default application",
);
pub static GUI_REPORT_PREVIEW_EMPTY: Tr = Tr::new(
    "L'aperçu du rapport s'affiche après une analyse.",
    "The report preview appears after a scan.",
);
pub static GUI_REPORT_PREVIEW_WAIT: Tr = Tr::new(
    "L'aperçu s'affiche à la fin de l'analyse.",
    "The preview appears when the scan finishes.",
);
pub static GUI_REPORT_PREVIEW_CSV: Tr = Tr::new(
    "Tableau pour Excel : une ligne par élément, sur les niveaux de sous-dossiers choisis.",
    "Table for Excel: one row per item, over the chosen subfolder levels.",
);
pub static GUI_REPORT_PREVIEW_JSON: Tr = Tr::new(
    "Données structurées : l'arborescence sur les niveaux choisis, avec le poste et la date.",
    "Structured data: the tree over the chosen levels, with the computer and the date.",
);
pub static GUI_REPORT_PREVIEW_FOLDERS: Tr = Tr::new("Dossiers principaux", "Main folders");
pub static GUI_REPORT_PREVIEW_TYPES: Tr = Tr::new("Types", "Types");
pub static GUI_REPORT_PREVIEW_DUPLICATES: Tr = Tr::new("Doublons", "Duplicates");
pub static GUI_REPORT_PREVIEW_NO_DUPLICATES: Tr = Tr::new(
    "Recherche non lancée : section absente du rapport",
    "Search not started: section left out of the report",
);
pub static GUI_REPORT_ANALYSED: Tr = Tr::new("analysés", "scanned");
pub static GUI_REPORT_PREVIEW_ERRORS: Tr = Tr::new(
    "listés à la fin du rapport",
    "listed at the end of the report",
);
pub static GUI_REPORT_PREVIEW_ERRORS_ONE: Tr = Tr::new(
    "listé à la fin du rapport",
    "listed at the end of the report",
);
pub static GUI_EXPORT_SCOPE_ALL: Tr = Tr::new("Toute l'analyse", "Whole scan");
pub static GUI_EXPORT_SCOPE_SELECTION: Tr = Tr::new("Dossier sélectionné", "Selected folder");
pub static GUI_EXPORT_SCOPE_HINT: Tr = Tr::new(
    "N'exporter que ce dossier et tout son contenu (clic droit sur un dossier : même chose)",
    "Export only this folder and everything in it (right-click on a folder: same thing)",
);

pub static GUI_EXPORT_WITH_FILES: Tr = Tr::new("Avec les fichiers", "With files");
pub static GUI_EXPORT_LEVELS: Tr = Tr::new("Sous-dossiers", "Subfolders");
pub static GUI_EXPORT_LEVELS_HINT: Tr = Tr::new(
    "Jusqu'où descendre dans l'arborescence exportée (PDF, HTML, CSV, JSON). « 1 niveau » : pour C:\\Users, la liste des comptes sans leur contenu.",
    "How deep to go in the exported tree (PDF, HTML, CSV, JSON). “1 level”: for C:\\Users, the list of accounts without their content.",
);
pub static GUI_EXPORT_LEVELS_TOP: Tr = Tr::new("Les plus volumineux", "The largest");
pub static GUI_EXPORT_LEVELS_ALL: Tr = Tr::new("Tous les niveaux", "All levels");
pub static GUI_EXPORT_LEVEL_ONE: Tr = Tr::new("1 niveau", "1 level");
pub static GUI_EXPORT_LEVELS_N: Tr = Tr::new("niveaux", "levels");
pub static CLI_ARG_TREE_DEPTH: Tr = Tr::new(
    "Avec --full-tree : nombre de niveaux de sous-dossiers (1 = sous-dossiers directs)",
    "With --full-tree: number of subfolder levels (1 = direct subfolders)",
);

// Santé du disque (SMART, D10).
pub static HEALTH_TITLE: Tr = Tr::new("Santé du disque", "Disk health");
pub static HEALTH_GOOD: Tr = Tr::new("bonne", "good");
pub static HEALTH_WATCH: Tr = Tr::new("à surveiller", "warning");
pub static HEALTH_FAILING: Tr = Tr::new("mauvaise", "failing");
pub static HEALTH_UNAVAILABLE: Tr = Tr::new("non disponible", "not available");
pub static HEALTH_WEAR: Tr = Tr::new("usure", "wear");
pub static HEALTH_HOURS: Tr = Tr::new("h de fonctionnement", "power-on hours");
pub static HEALTH_BAD_SECTOR: Tr = Tr::new("secteur défectueux", "bad sector");
pub static HEALTH_BAD_SECTORS: Tr = Tr::new("secteurs défectueux", "bad sectors");
pub static HEALTH_WATCH_HINT: Tr = Tr::new(
    "Secteurs défectueux ou SSD très usé : sauvegarder les données et suivre l'évolution.",
    "Bad sectors or a very worn SSD: back up the data and keep an eye on it.",
);
pub static HEALTH_FAILING_HINT: Tr = Tr::new(
    "Le disque annonce lui-même une défaillance : sauvegarder tout de suite et le remplacer.",
    "The disk itself reports a failure: back up now and replace it.",
);
pub static HEALTH_NEEDS_ADMIN_WINDOWS: Tr = Tr::new(
    "lancer ScanDisk en administrateur pour la lire",
    "run ScanDisk as administrator to read it",
);
pub static HEALTH_NEEDS_ROOT: Tr = Tr::new(
    "UDisks2 ne fournit pas de relevé pour ce disque ; smartctl nécessite les droits root",
    "UDisks2 has no reading for this disk; smartctl requires root privileges",
);
pub static HEALTH_TOOL_MISSING: Tr = Tr::new(
    "UDisks2 ne la donne pas pour ce disque ; smartctl (smartmontools) n'est pas installé",
    "UDisks2 does not provide it for this disk; smartctl (smartmontools) is not installed",
);
pub static HEALTH_UDISKS_MISSING: Tr = Tr::new(
    "service UDisks2 indisponible ; vérifiez qu'udisks2 est installé et que le service fonctionne",
    "UDisks2 service unavailable; check that udisks2 is installed and the service is running",
);
pub static HEALTH_SMART_OFF: Tr = Tr::new(
    "SMART est désactivé sur ce disque",
    "SMART is turned off on this disk",
);
pub static HEALTH_NOT_READ_YET: Tr = Tr::new(
    "aucun relevé disponible pour l'instant ; le disque est peut-être en veille ou vient d'être branché",
    "no reading available yet; the disk may be asleep or may have just been connected",
);
/// {} : date et heure.
pub static HEALTH_READ_AT: Tr = Tr::new("relevé du {}", "read on {}");
/// {} : nombre de disques, 2 au moins.
pub static HEALTH_WORST_OF: Tr =
    Tr::new("le moins bon des {}\u{a0}disques", "worst of {}\u{a0}disks");
pub static HEALTH_ASLEEP: Tr = Tr::new(
    "disque en veille, non réveillé pour la lire",
    "disk asleep, not woken up to read it",
);
pub static HEALTH_UNSUPPORTED: Tr = Tr::new(
    "le disque ne la donne pas (clé ou boîtier USB, disque virtuel)",
    "the disk does not provide it (USB drive or enclosure, virtual disk)",
);
pub static HEALTH_NO_ANSWER: Tr = Tr::new(
    "le disque n'a pas répondu en 10 s (smartctl arrêté)",
    "the disk did not answer within 10 s (smartctl stopped)",
);
pub static HEALTH_MISSING_DISK: Tr = Tr::new(
    "un des disques de ce volume est absent ou n'a pas pu être identifié",
    "one of this volume's disks is missing or couldn't be identified",
);
pub static HEALTH_NOT_A_DISK: Tr = Tr::new(
    "pas de disque physique derrière ce dossier (partage réseau, système de fichiers virtuel)",
    "no physical disk behind this folder (network share, virtual file system)",
);
pub static CLI_ARG_HEALTH: Tr = Tr::new(
    "Afficher la santé du disque qui contient le dossier (SMART : usure, heures, secteurs défectueux)",
    "Show the health of the disk that holds the folder (SMART: wear, hours, bad sectors)",
);

// --- Lecture directe de la MFT : raisons d'un retour au parcours classique ---------------

pub static MFT_NO_VOLUME_ROOT: Tr =
    Tr::new("racine du volume introuvable", "volume root not found");
pub static MFT_NO_DRIVE_LETTER: Tr = Tr::new(
    "volume sans lettre de lecteur",
    "volume without a drive letter",
);
pub static MFT_NOT_NTFS: Tr = Tr::new(
    "système de fichiers autre que NTFS",
    "file system other than NTFS",
);
pub static MFT_BAD_GEOMETRY: Tr = Tr::new("géométrie NTFS inattendue", "unexpected NTFS geometry");
pub static MFT_BAD_START: Tr = Tr::new("début de MFT", "MFT start");
pub static MFT_BAD_RECORD: Tr = Tr::new("enregistrement $MFT illisible", "unreadable $MFT record");
pub static MFT_BAD_RUNS: Tr = Tr::new("fragments de la MFT", "MFT fragments");
pub static MFT_BAD_SIZE: Tr = Tr::new("taille de MFT", "MFT size");
pub static MFT_BAD_RUN: Tr = Tr::new("fragment de MFT", "MFT fragment");
pub static MFT_TREE_TOO_LARGE: Tr = Tr::new("arbre trop grand", "tree too large");

// --- Divers : doublons, rapports, noms de fichiers proposés ------------------------------

pub static DUP_ERR_SIZE_CHANGED: Tr = Tr::new(
    "taille modifiée depuis l'analyse",
    "size changed since the scan",
);
/// Date et heure dans les rapports (format de chrono).
pub static REPORT_DATE_FORMAT: Tr = Tr::new("%d/%m/%Y à %H:%M", "%d %b %Y, %H:%M");
/// Jour seul (format de chrono).
pub static DATE_FORMAT: Tr = Tr::new("%d/%m/%Y", "%d %b %Y");
/// Date et heure dans les listes et les comparaisons (format de chrono).
pub static DATE_TIME_FORMAT: Tr = Tr::new("%d/%m/%Y %H:%M", "%d %b %Y %H:%M");
pub static GUI_MB_PER_S_SUFFIX: Tr = Tr::new(" Mo/s", " MB/s");
/// Noms des valeurs des options dans l'aide du CLI (`--json <FICHIER>`).
pub static CLI_VALUE_FILE: Tr = Tr::new("FICHIER", "FILE");
pub static CLI_VALUE_COPY: Tr = Tr::new("COPIE", "COPY");
pub static CLI_VALUE_PATTERN: Tr = Tr::new("MOTIF", "PATTERN");
pub static CLI_VALUE_SIZE: Tr = Tr::new("TAILLE", "SIZE");
pub static CLI_VALUE_DAYS: Tr = Tr::new("JOURS", "DAYS");
pub static GUI_FILE_PREFIX_REPORT: Tr = Tr::new("rapport-scandisk", "scandisk-report");
pub static GUI_FILE_PREFIX_SNAPSHOT: Tr = Tr::new("analyse", "scan");
pub static GUI_MS_PER_FILE_SUFFIX: Tr = Tr::new(" ms/fichier", " ms/file");

// --- Programmes installés ------------------------------------------------------------------

pub static GUI_NAV_PROGRAMS: Tr = Tr::new("Programmes", "Programs");
pub static PROGRAMS_SEARCH: Tr = Tr::new("Rechercher un programme", "Search programs");
pub static PROGRAMS_LOADING: Tr = Tr::new(
    "Recherche des programmes installés…",
    "Finding installed programs…",
);
pub static PROGRAMS_NONE: Tr = Tr::new("Aucun programme trouvé.", "No programs found.");
pub static PROGRAMS_NO_MATCH: Tr = Tr::new(
    "Aucun programme ne correspond à cette recherche.",
    "No programs match this search.",
);
pub static PROGRAMS_INCOMPLETE: Tr = Tr::new(
    "Liste incomplète : certaines entrées de Windows n'ont pas pu être lues.",
    "Incomplete list: some Windows entries couldn't be read.",
);
pub static PROGRAMS_OTHER_ACCOUNT: Tr = Tr::new(
    "Seuls les programmes installés pour tous les comptes sont affichés. ScanDisk utilise un autre \
     compte Windows que celui de la session ouverte, ou n'a pas pu confirmer qu'il s'agit du même \
     compte.",
    "Only programs installed for all users are shown. ScanDisk is running under a different \
     Windows account from the one signed in, or couldn't confirm that the accounts match.",
);
pub static PROGRAMS_PUBLISHER: Tr = Tr::new("Éditeur", "Publisher");
pub static PROGRAMS_INSTALLED: Tr = Tr::new("Installé le", "Installed on");
pub static PROGRAMS_MEASURED: Tr = Tr::new("Taille mesurée dans {}", "Size measured in {}");
pub static PROGRAMS_ESTIMATE: Tr = Tr::new("{} (estimation)", "{} (estimate)");
pub static PROGRAMS_ESTIMATE_HINT: Tr = Tr::new(
    "Estimation indiquée par l'éditeur, non vérifiée par ScanDisk.",
    "Estimate provided by the publisher, not checked by ScanDisk.",
);
pub static PROGRAMS_UNKNOWN_SIZE: Tr = Tr::new("Inconnue", "Unknown");
pub static UNINSTALL_BUTTON: Tr = Tr::new("Désinstaller…", "Uninstall…");
pub static UNINSTALL_NAMED: Tr = Tr::new("Désinstaller {}…", "Uninstall {}…");
pub static UNINSTALL_FROM_FOLDER: Tr = Tr::new(
    "Désinstaller un programme de ce dossier",
    "Uninstall a program from this folder",
);
pub static UNINSTALL_OPEN_SETTINGS: Tr =
    Tr::new("Ouvrir Paramètres › Applications", "Open Settings › Apps");
pub static UNINSTALL_TITLE: Tr = Tr::new("Désinstaller {} ?", "Uninstall {}?");
pub static UNINSTALL_NOTE: Tr = Tr::new(
    "ScanDisk lance le désinstalleur prévu par le programme. ScanDisk ne supprime aucun fichier \
     pendant la désinstallation.",
    "ScanDisk launches the uninstaller provided for this program. ScanDisk itself doesn't delete \
     any files during uninstallation.",
);
pub static UNINSTALL_NO_QUESTION: Tr = Tr::new(
    "Une fois lancé, ce désinstalleur peut retirer le programme sans autre confirmation.",
    "Once started, this uninstaller may remove the program without asking again.",
);
pub static UNINSTALL_MAY_BE_OPEN: Tr = Tr::new(
    "Le désinstalleur de {} est peut-être encore ouvert. Si c'est le cas, terminer la \
     désinstallation ou fermer le désinstalleur avant de continuer.",
    "The uninstaller for {} may still be open. If it is, finish the uninstall or close the \
     uninstaller before continuing.",
);
pub static UNINSTALL_INSTALLER_NAME: Tr = Tr::new(
    "Nom enregistré par Windows Installer : {}",
    "Name recorded by Windows Installer: {}",
);
pub static UNINSTALL_COMMAND: Tr = Tr::new("Commande lancée :", "Command to run:");
pub static UNINSTALL_RUN: Tr = Tr::new("Lancer le désinstalleur", "Run uninstaller");
pub static UNINSTALL_STARTING: Tr = Tr::new(
    "Lancement du désinstalleur de {}…",
    "Starting the uninstaller for {}…",
);
pub static UNINSTALL_STARTED: Tr =
    Tr::new("Désinstalleur de {} lancé.", "Uninstaller for {} started.");
pub static UNINSTALL_UNCONFIRMED: Tr = Tr::new(
    "ScanDisk a demandé à Windows de lancer le désinstalleur de {}. S'il s'ouvre, suivre ses \
     instructions.",
    "ScanDisk asked Windows to open the uninstaller for {}. If it opens, follow its instructions.",
);
pub static UNINSTALL_FAILED: Tr = Tr::new(
    "Impossible de lancer le désinstalleur de {}",
    "Couldn't run the uninstaller for {}",
);
pub static UNINSTALL_CANCELLED: Tr = Tr::new(
    "La demande d'autorisation Windows a été annulée. Le désinstalleur de {} n'a pas été lancé.",
    "The Windows permission prompt was cancelled. The uninstaller for {} did not start.",
);
pub static UNINSTALL_CHANGED: Tr = Tr::new(
    "Les informations de désinstallation ont changé depuis l'ouverture de cette fenêtre. Rien \
     n'a été lancé.",
    "The uninstall information changed after this dialog opened. Nothing was run.",
);
pub static UNINSTALL_ONE_AT_A_TIME: Tr = Tr::new(
    "Fermer d'abord le panneau de désinstallation de {} au-dessus de la liste.",
    "First close the uninstall panel for {} above the list.",
);
pub static UNINSTALL_CHECK: Tr = Tr::new("Vérifier le résultat", "Check result");
pub static UNINSTALL_GONE: Tr = Tr::new(
    "{} n'est plus dans la liste des programmes installés.",
    "{} is no longer in the list of installed programs.",
);
pub static UNINSTALL_STILL_THERE: Tr = Tr::new(
    "{} est toujours dans la liste des programmes installés. La désinstallation n'est peut-être \
     pas terminée.",
    "{} is still in the list of installed programs. The uninstall may not be finished.",
);
pub static UNINSTALL_UNREADABLE: Tr = Tr::new(
    "Impossible de vérifier si {} est encore installé : ScanDisk n'a pas pu lire les \
     informations de Windows sur ce programme.",
    "ScanDisk couldn't check whether {} is still installed because it couldn't read Windows' \
     information for this program.",
);
pub static UNINSTALL_REMAINING: Tr = Tr::new("Il reste {} dans {}.", "{} remains in {}.");
pub static LEFTOVERS_TITLE: Tr = Tr::new(
    "Dossiers peut-être liés à {}",
    "Folders that may be related to {}",
);
pub static LEFTOVERS_NOTE: Tr = Tr::new(
    "Ces suggestions se fondent uniquement sur le nom des dossiers. Vérifier leur contenu avant \
     d'y toucher : ils peuvent contenir des réglages ou des documents, ou servir à un autre \
     programme. ScanDisk ne les supprime pas.",
    "These suggestions are based only on folder names. Check the contents before changing \
     anything: they may contain settings or documents, or be used by another program. ScanDisk \
     doesn't delete them.",
);
pub static LEFTOVERS_PROGRAM: Tr = Tr::new(
    "Nom proche de celui du programme",
    "Name matches or resembles the program's name",
);
pub static LEFTOVERS_PUBLISHER: Tr = Tr::new(
    "Nom proche de celui de l'éditeur",
    "Name matches or resembles the publisher's name",
);
pub static LEFTOVERS_SAME_PUBLISHER: Tr = Tr::new(
    "D'autres programmes de cet éditeur sont encore installés : {}. Ce dossier peut leur servir.",
    "Other programs from this publisher are still installed: {}. They may use this folder.",
);
pub static LEFTOVERS_SAME_NAME: Tr = Tr::new(
    "Un autre programme du même nom est encore installé : {}. Ce dossier peut lui servir.",
    "Another program with the same name is still installed: {}. It may use this folder.",
);
pub static LEFTOVERS_NONE: Tr = Tr::new(
    "Aucun dossier au nom proche dans AppData et ProgramData.",
    "No folders with a similar name in AppData or ProgramData.",
);
pub static GUI_TRASH_INSTALLED_WARNING: Tr = Tr::new(
    "Mettre cet élément à la corbeille peut empêcher un programme installé de fonctionner. Pour \
     retirer {}, mieux vaut le désinstaller : Programmes › Désinstaller…, ou Paramètres › \
     Applications dans Windows.",
    "Moving this item to the Recycle Bin may stop an installed program from working. To remove \
     {}, uninstall it instead: Programs › Uninstall…, or Windows Settings › Apps.",
);
pub static GUI_DELETE_INSTALLED_WARNING: Tr = Tr::new(
    "Supprimer cet élément peut empêcher un programme installé de fonctionner. Pour retirer {}, \
     mieux vaut le désinstaller : Programmes › Désinstaller…, ou Paramètres › Applications dans \
     Windows.",
    "Deleting this item may stop an installed program from working. To remove {}, uninstall it \
     instead: Programs › Uninstall…, or Windows Settings › Apps.",
);

pub static UNINSTALL_ITSELF: Tr = Tr::new(
    "Pour désinstaller ScanDisk, passer par Windows : Paramètres › Applications.",
    "To uninstall ScanDisk, use Windows Settings › Apps.",
);
pub static UNINSTALL_NOT_OFFERED: Tr = Tr::new(
    "La désinstallation de ce programme n'est pas proposée dans ScanDisk.",
    "ScanDisk doesn't offer to uninstall this program.",
);
pub static UNINSTALL_NO_COMMAND: Tr = Tr::new(
    "ScanDisk n'a pas trouvé de commande de désinstallation pour ce programme. Essayer depuis \
     Windows : Paramètres › Applications.",
    "ScanDisk couldn't find an uninstall command for this program. Try Windows Settings › Apps.",
);
pub static UNINSTALL_MISSING: Tr = Tr::new(
    "Le désinstalleur de ce programme est introuvable. Essayer depuis Windows : Paramètres › \
     Applications.",
    "This program's uninstaller couldn't be found. Try Windows Settings › Apps.",
);
pub static UNINSTALL_UNSUPPORTED: Tr = Tr::new(
    "ScanDisk ne lance pas ce désinstalleur. Pour désinstaller ce programme, passer par \
     Windows : Paramètres › Applications.",
    "ScanDisk won't run this uninstaller. To uninstall this program, use Windows Settings › Apps.",
);
pub static UNINSTALL_ELEVATED_USER: Tr = Tr::new(
    "ScanDisk est lancé en tant qu'administrateur. Il ne lance pas le désinstalleur de ce \
     programme, installé pour un seul compte Windows. Passer par Windows : Paramètres › \
     Applications.",
    "ScanDisk is running as an administrator. It won't run the uninstaller for this program, \
     which was installed for one Windows account only. Use Windows Settings › Apps.",
);
pub static UNINSTALL_ELEVATED: Tr = Tr::new(
    "ScanDisk est lancé en tant qu'administrateur. Il ne lance pas le désinstalleur de ce \
     programme. Passer par Windows : Paramètres › Applications.",
    "ScanDisk is running as an administrator. It won't run the uninstaller for this program. Use \
     Windows Settings › Apps.",
);

// --- Annonce d'une version plus récente --------------------------------------------------

pub static GUI_GROUP_UPDATES: Tr = Tr::new("Nouvelles versions", "New versions");
pub static GUI_UPDATE_AUTO: Tr = Tr::new("Vérifier automatiquement", "Check automatically");
pub static GUI_UPDATE_NOW: Tr = Tr::new("Vérifier maintenant", "Check now");
pub static GUI_UPDATE_RUNNING: Tr = Tr::new("Vérification…", "Checking…");
pub static GUI_UPDATE_AVAILABLE: Tr = Tr::new(
    "Mise à jour disponible : ScanDisk {}",
    "Update available: ScanDisk {}",
);
pub static GUI_UPDATE_NONE: Tr =
    Tr::new("Aucune nouvelle version trouvée.", "No new version found.");
pub static GUI_UPDATE_FAILED: Tr = Tr::new("Vérification impossible.", "Could not check.");
pub static GUI_UPDATE_NO_CURL: Tr = Tr::new(
    "Vérification impossible : ScanDisk ne trouve pas curl.",
    "Could not check: ScanDisk couldn't find curl.",
);
pub static GUI_UPDATE_OPEN: Tr = Tr::new("Voir la version", "View version");
pub static GUI_UPDATE_IGNORE: Tr = Tr::new("Ignorer cette version", "Skip this version");
pub static GUI_UPDATE_NOT_SAVED: Tr =
    Tr::new("Choix non enregistré.", "Your choice could not be saved.");
/// {} : adresse, quand le navigateur n'a pas pu être ouvert.
pub static GUI_UPDATE_PAGE: Tr = Tr::new(
    "À ouvrir dans votre navigateur : {}",
    "Open in your browser: {}",
);

// --- Démarrage et plantages : journal crash.log et boîte d'erreur -----------------------

pub static CRASH_FALLBACK: Tr = Tr::new(
    "repli sur le rendu logiciel",
    "falling back to software rendering",
);
pub static CRASH_PANIC: Tr = Tr::new("panique", "panic");
pub static CRASH_STOP: Tr = Tr::new("arrêt sur erreur", "stopped on error");
pub static CRASH_UNNAMED_THREAD: Tr = Tr::new("sans nom", "unnamed");
pub static CRASH_NO_SOFTWARE_ADAPTER: Tr = Tr::new(
    "aucun adaptateur logiciel DirectX 12",
    "no DirectX 12 software adapter",
);
pub static CRASH_NO_DISPLAY: Tr = Tr::new(
    "ScanDisk n'a pas pu afficher son interface graphique sur cet ordinateur.\n\n\
     Mettre à jour Windows ou le pilote graphique, si une carte graphique est présente, peut \
     résoudre le problème. En attendant, il est possible d'utiliser ScanDisk en ligne de \
     commande (scandisk-cli.exe).",
    "ScanDisk couldn't open its graphical interface on this computer.\n\n\
     Updating Windows or, if a graphics card is present, its driver may help. In the meantime, \
     you can use the command-line version (scandisk-cli.exe).",
);
pub static CRASH_BASIC_DISPLAY: Tr = Tr::new(
    "affichage de secours DirectX 11",
    "falling back to basic DirectX 11 display",
);
pub static CRASH_CANNOT_CONTINUE: Tr = Tr::new(
    "ScanDisk n'a pas pu continuer.",
    "ScanDisk could not continue.",
);
pub static CRASH_DETAILS_SAVED: Tr = Tr::new("Détails enregistrés dans :", "Details saved in:");

/// Fil d'une panique, en tête de son entrée dans le journal.
pub fn crash_thread(name: &str) -> String {
    CRASH_THREAD.fill(name)
}
pub static CRASH_THREAD: Tr = Tr::new("fil « {} »", "thread “{}”");

/// Erreur de la première tentative de démarrage, notée avant le repli.
pub fn crash_first_attempt(error: &dyn std::fmt::Display) -> String {
    CRASH_FIRST_ATTEMPT.fill(error)
}
pub static CRASH_FIRST_ATTEMPT: Tr = Tr::new("première tentative : {}", "first attempt: {}");

/// Erreur écrite sur la sortie d'erreur.
pub fn error_line(error: &dyn std::fmt::Display) -> String {
    ERROR_LINE.fill(error)
}
pub static ERROR_LINE: Tr = Tr::new("Erreur : {}", "Error: {}");

/// Singulier ou pluriel selon `count` : en français, singulier pour 0 et 1 ; en anglais,
/// pour 1 seulement.
pub fn plural(count: u64, one: &'static Tr, many: &'static Tr) -> &'static str {
    let singular = match crate::lang::current() {
        crate::lang::Lang::Fr => count < 2,
        crate::lang::Lang::En => count == 1,
    };
    if singular { one.get() } else { many.get() }
}

/// Journal des plantages impossible à écrire.
pub fn crash_log_failed(path: &std::path::Path, error: &dyn std::fmt::Display) -> String {
    format!("{}{COLON}{error}", CRASH_LOG_FAILED.fill(path.display()))
}
pub static CRASH_LOG_FAILED: Tr = Tr::new("journal des plantages {}", "crash log {}");

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lang::{Lang, scoped};

    #[test]
    fn singular_and_plural() {
        let words = |lang| {
            let _lang = scoped(lang);
            [0, 1, 2].map(|n| plural(n, &CLI_DUP_GROUP, &CLI_DUP_GROUPS))
        };
        assert_eq!(words(Lang::Fr), ["groupe", "groupe", "groupes"]);
        assert_eq!(words(Lang::En), ["groups", "group", "groups"]);
    }
}
