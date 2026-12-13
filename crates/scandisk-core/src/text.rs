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
pub const SMB_INCOMPLETE: &str =
    "adresse incomplète ou invalide : il faut smb://serveur/partage[/dossier], sans « .. »";
pub const SMB_NOT_OPEN: &str = "partage non ouvert. Ouvrez-le d'abord dans le gestionnaire de fichiers (Dolphin, Fichiers, Nemo…), puis relancez ScanDisk.";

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

// --- Fichiers et dossiers système expliqués --------------------------------------------

pub const EXPLAIN_PAGEFILE: &str = "Fichier d'échange de Windows (mémoire virtuelle). Ne pas le supprimer : sa taille se règle dans Paramètres système avancés › Performances › Mémoire virtuelle.";
pub const EXPLAIN_SWAPFILE: &str = "Fichier d'échange des applications du Microsoft Store, géré par Windows avec pagefile.sys. Ne pas le supprimer.";
pub const EXPLAIN_HIBERFIL: &str = "Mise en veille prolongée et démarrage rapide : copie de la mémoire vive. Pour le retirer, « powercfg /hibernate off » dans une invite de commandes en administrateur (le démarrage rapide disparaît aussi).";
pub const EXPLAIN_WINSXS: &str = "Magasin des composants de Windows (mises à jour, réparations). Sa taille est surestimée : beaucoup de fichiers sont des liens durs vers Windows. Ne rien y supprimer à la main ; pour le réduire, Nettoyage de disque › Nettoyer les fichiers système.";
pub const EXPLAIN_WINDOWS_OLD: &str = "Ancienne installation de Windows, gardée après une mise à niveau pour pouvoir revenir en arrière. Se supprime par Nettoyage de disque › Nettoyer les fichiers système › Installations précédentes de Windows.";
pub const EXPLAIN_RECYCLE_BIN: &str = "Corbeille de tous les comptes du PC. Se vide depuis la Corbeille de chaque compte, ou par Nettoyage de disque.";
pub const EXPLAIN_SYSTEM_VOLUME: &str = "Points de restauration et index de Windows. L'accès est refusé même en administrateur, c'est normal. Pour réduire : Protection du système › Configurer › Supprimer, ou Nettoyage de disque › Autres options.";

// --- Export CSV ----------------------------------------------------------------------

pub const CSV_HEADERS: [&str; 11] = [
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
];

// --- Poste et session de l'analyse ---------------------------------------------------

pub const MACHINE_COMPUTER: &str = "Ordinateur";
pub const MACHINE_SESSION: &str = "Session";
/// Client à qui le rapport est remis (en tête des rapports HTML et PDF).
pub const REPORT_CLIENT: &str = "Client";
pub const MACHINE_UNKNOWN_COMPUTER: &str = "inconnu";
pub const MACHINE_UNKNOWN_SESSION: &str = "inconnue";
pub const MACHINE_RUN_AS: &str = "analyse lancée en tant que";

// --- CLI -----------------------------------------------------------------------------

pub const CLI_ABOUT: &str = "ScanDisk — analyse de l'occupation disque (taille logique et allouée, \
liens durs comptés une fois, sans suivre les liens ni changer de système de fichiers).";
pub const CLI_ARG_PATH: &str = "Dossier à analyser, ou partage smb://serveur/partage";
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
pub const CLI_HEADER_ONLINE: &str = "En ligne";
pub const CLI_HEADER_PERCENT: &str = "% parent";
pub const CLI_HEADER_FILES: &str = "Fichiers";
pub const CLI_HEADER_DIRS: &str = "Dossiers";
pub const CLI_HEADER_NAME: &str = "Nom";

pub const CLI_ERROR: &str = "Erreur :";
pub const CLI_IO_NOT_FOUND: &str = "introuvable";
pub const CLI_IO_DENIED: &str = "accès refusé";
pub const CLI_IO_EXISTS: &str = "existe déjà";
pub const CLI_IO_READ_ONLY: &str = "support en lecture seule";
pub const CLI_IO_FULL: &str = "plus de place sur le support";
pub const CLI_SUMMARY_ROOT: &str = "Dossier";
pub const CLI_SUMMARY_SIZE: &str = "Taille";
pub const CLI_SUMMARY_ALLOCATED: &str = "Allouée";
pub const CLI_SUMMARY_ONLINE: &str = "En ligne";
pub const CLI_ONLINE_HINT: &str =
    "(fichiers en ligne uniquement, OneDrive… : comptés dans la taille, mais pas sur le disque)";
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

// --- Interface graphique ------------------------------------------------------------

pub const GUI_APP_TITLE: &str = "ScanDisk";
pub const GUI_PICK_FOLDER: &str = "Analyser un dossier…";
pub const GUI_PICK_TITLE: &str = "Choisir le dossier à analyser";
pub const GUI_DRIVES: &str = "Lecteurs";
pub const GUI_RESCAN_ALL: &str = "Réanalyser";
pub const GUI_CANCEL: &str = "Annuler";
pub const GUI_MENU_OPTIONS: &str = "Options";
pub const GUI_OPT_FOLLOW: &str = "Suivre les liens symboliques et jonctions";
pub const GUI_OPT_CROSS: &str = "Traverser les points de montage";
pub const GUI_OPT_SCAN_NOTE: &str = "(appliqué à la prochaine analyse)";
pub const GUI_OPT_BINARY: &str = "Unités binaires (Kio, Mio, Gio)";
pub const GUI_OPT_DECIMAL: &str = "Unités décimales (Ko, Mo, Go)";
pub const GUI_OPT_BASIS_LOGICAL: &str = "Pourcentages selon la taille";
pub const GUI_OPT_BASIS_ALLOCATED: &str = "Pourcentages selon la taille allouée";

pub const GUI_HOME_TITLE: &str = "Choisissez un lecteur ou un dossier à analyser :";
pub const GUI_HOME_REFRESH: &str = "Actualiser";
pub const GUI_HOME_LOADING: &str = "Recherche des lecteurs…";
pub const GUI_HOME_NONE: &str = "Aucun lecteur trouvé : utilisez « Analyser un dossier ».";
pub const GUI_VOLUME_FREE_OF: &str = "libres sur";
pub const GUI_VOLUME_UNKNOWN: &str = "espace inconnu";
pub const GUI_KIND_FIXED: &str = "Disque";
pub const GUI_KIND_REMOVABLE: &str = "Amovible";
pub const GUI_KIND_NETWORK: &str = "Réseau";
pub const GUI_KIND_OPTICAL: &str = "Optique";
pub const GUI_KIND_OTHER: &str = "Autre";

pub const GUI_COL_NAME: &str = "Nom";
pub const GUI_COL_SIZE: &str = "Taille";
pub const GUI_COL_ALLOCATED: &str = "Allouée";
pub const GUI_COL_ONLINE: &str = "En ligne";
pub const GUI_COL_PERCENT: &str = "% du parent";
pub const GUI_COL_FILES: &str = "Fichiers";
pub const GUI_COL_DIRS: &str = "Dossiers";
pub const GUI_COL_MODIFIED: &str = "Dernière modif.";

pub const GUI_STATUS_SCANNING: &str = "Analyse en cours";
pub const GUI_STATUS_RESCANNING: &str = "Réanalyse de";
pub const GUI_STATUS_DONE: &str = "Analyse terminée en";
pub const GUI_STATUS_CANCELLED: &str = "Analyse interrompue après";
pub const GUI_STATUS_ITEMS: &str = "éléments";
pub const GUI_STATUS_PER_SEC: &str = "él./s";
pub const GUI_STATUS_ERRORS: &str = "erreurs d'accès";

pub const GUI_MENU_REVEAL: &str = "Afficher dans le gestionnaire de fichiers";
pub const GUI_MENU_COPY: &str = "Copier le chemin";
pub const GUI_MENU_RESCAN: &str = "Rescanner ce dossier";
pub const GUI_MENU_TRASH: &str = "Envoyer à la corbeille…";

pub const GUI_TRASH_TITLE: &str = "Envoyer à la corbeille ?";
pub const GUI_TRASH_DIR_NOTE: &str = "Le dossier et tout son contenu seront déplacés dans la corbeille (rien n'est supprimé définitivement).";
pub const GUI_TRASH_FILE_NOTE: &str =
    "Le fichier sera déplacé dans la corbeille (rien n'est supprimé définitivement).";
pub const GUI_TRASH_CONFIRM: &str = "Envoyer à la corbeille";
pub const GUI_TRASH_CANCEL: &str = "Annuler";
pub const GUI_TRASH_DONE: &str = "Envoyé à la corbeille :";
pub const GUI_TRASH_FAILED: &str = "Impossible d'envoyer à la corbeille";
pub const GUI_TRASH_UNDER_LINK: &str = "affiché à travers un lien suivi, il se trouve ailleurs sur le disque : le mettre à la corbeille depuis son vrai dossier";
pub const GUI_TRASH_CHANGED: &str = "il a changé depuis l'analyse (dossier remplacé par un lien, élément modifié, déplacé ou supprimé) : relancer l'analyse avant de le mettre à la corbeille";
pub const GUI_REVEAL_FAILED: &str = "Impossible d'ouvrir le gestionnaire de fichiers";
pub const GUI_COPIED: &str = "Chemin copié :";
pub const GUI_SCAN_FAILED: &str = "Impossible d'analyser";
pub const GUI_RESCAN_DONE: &str = "Dossier réanalysé :";
pub const GUI_RESCAN_FAILED: &str = "Réanalyse impossible (arbre trop grand)";
pub const GUI_DISMISS: &str = "Fermer";

// --- Types de fichiers ----------------------------------------------------------------

pub const CAT_VIDEO: &str = "Vidéos";
pub const CAT_IMAGE: &str = "Images et photos";
pub const CAT_AUDIO: &str = "Musique et audio";
pub const CAT_ARCHIVE: &str = "Archives et fichiers compressés";
pub const CAT_MAIL: &str = "Messagerie (Outlook, Thunderbird…)";
pub const CAT_DOCUMENT: &str = "Documents";
pub const CAT_DISK_IMAGE: &str = "Images disque et machines virtuelles";
pub const CAT_PROGRAM: &str = "Programmes et installateurs";
pub const CAT_DATABASE: &str = "Bases de données";
pub const CAT_BACKUP: &str = "Sauvegardes";
pub const CAT_TEMPORARY: &str = "Temporaires, caches et journaux";
pub const CAT_GAMES: &str = "Jeux";
pub const CAT_DEVELOPMENT: &str = "Développement (code, compilation)";
pub const CAT_FONT: &str = "Polices de caractères";
pub const CAT_APP_DATA: &str = "Données d'applications";
pub const CAT_SYSTEM: &str = "Système (Windows, mémoire virtuelle)";
pub const CAT_TRASH: &str = "Corbeille";
pub const CAT_OTHER: &str = "Autres";
pub const NO_EXTENSION: &str = "(sans extension)";
pub const CLI_ARG_TYPES: &str =
    "Afficher la répartition par type de fichiers (catégories et extensions)";
pub const CLI_TYPES_TITLE: &str = "Répartition par type de fichiers";
pub const GUI_TYPES_SCOPE: &str = "Dans :";
pub const GUI_TYPES_WHOLE: &str = "Toute l'analyse";
pub const GUI_TYPES_WAIT: &str = "La répartition par type sera calculée à la fin de l'analyse.";
pub const GUI_TYPES_PICK: &str =
    "Sélectionnez une catégorie ou une extension pour voir ses plus gros fichiers.";
pub const GUI_TYPES_FILES_TITLE: &str = "Plus gros fichiers";
pub const GUI_TYPES_SEARCH: &str = "Rechercher un type ou une extension";
pub const GUI_TYPES_SPREAD: &str = "répartis en";
pub const GUI_TYPES_COUNT: &str = "types";
pub const GUI_TYPES_EMPTY: &str = "Aucun fichier";
pub const GUI_TYPES_NONE: &str = "Aucun fichier à classer par type";
pub const GUI_COL_TYPE: &str = "Type";
pub const GUI_COL_PATH: &str = "Emplacement";
pub const GUI_MENU_SHOW_IN_TREE: &str = "Afficher dans l'arborescence";
pub const GUI_MENU_TYPES_OF: &str = "Types de fichiers de ce dossier";
pub const GUI_COL_SHARE: &str = "% du total";
pub const GUI_OPT_THEME_SYSTEM: &str = "Thème du système";
pub const GUI_OPT_THEME_LIGHT: &str = "Thème clair";
pub const GUI_OPT_THEME_DARK: &str = "Thème sombre";
pub const GUI_HOME_SUBTITLE: &str = "Analyse de l'occupation disque";
pub const GUI_VOLUME_USED: &str = "utilisés";
pub const GUI_SUM_SIZE: &str = "Taille";
pub const GUI_SUM_ALLOCATED: &str = "Allouée sur le disque";
pub const GUI_SUM_FILES: &str = "Fichiers";
pub const GUI_SUM_DIRS: &str = "Dossiers";
pub const GUI_SUM_ERRORS: &str = "Erreurs d'accès";
pub const GUI_SUM_SCANNING: &str = "analyse en cours…";
pub const GUI_ERRORS_TOOLTIP: &str = "Éléments inaccessibles (droits insuffisants) :";
pub const GUI_ERRORS_MORE: &str = "autres";
pub const GUI_TYPES_SHARE_TOOLTIP: &str = "du total";
pub const GUI_VOLUME_ALSO: &str = "Aussi :";
pub const GUI_ZOOM_IN: &str = "Agrandir le texte (Ctrl + molette vers le haut, ou Ctrl +)";
pub const GUI_ZOOM_OUT: &str = "Réduire le texte (Ctrl + molette vers le bas, ou Ctrl −)";
pub const GUI_ZOOM_RESET: &str = "Taille normale (Ctrl 0)";

// --- Carte des tailles (treemap) ------------------------------------------------------

pub const GUI_TREEMAP_TOGGLE: &str = "Carte des tailles";
pub const GUI_TREEMAP_HINT: &str =
    "Clic : sélectionner · Double-clic : entrer dans le dossier · Clic droit : actions";
pub const GUI_TREEMAP_ZOOM: &str = "Entrer dans ce dossier";
pub const GUI_TREEMAP_LEGEND: &str = "Couleur selon le type :";
pub const GUI_TREEMAP_HIGHLIGHT_HINT: &str =
    "Clic : mettre ce type en évidence dans la carte (nouveau clic : tout afficher)";
pub const GUI_MODIFIED_ON: &str = "Modifié le";
pub const GUI_BADGE_OLD_WINDOWS: &str = "ancienne installation";
pub const GUI_DATE_TODAY: &str = "aujourd'hui";
pub const GUI_DATE_YESTERDAY: &str = "hier";
pub const GUI_DATE_AGO: &str = "il y a";
pub const GUI_DATE_DAYS: &str = "j";
pub const GUI_DATE_WEEKS: &str = "sem.";
pub const GUI_DATE_MONTHS: &str = "mois";
pub const GUI_MONTHS_SHORT: [&str; 12] = [
    "janv.", "févr.", "mars", "avr.", "mai", "juin", "juil.", "août", "sept.", "oct.", "nov.",
    "déc.",
];
pub const GUI_TREEMAP_OF_VIEW: &str = "de la vue";
pub const GUI_TREEMAP_WAIT: &str = "La carte s'affichera à la fin de l'analyse.";

// --- Diagramme circulaire et disque ---------------------------------------------------

pub const GUI_CHART_TOGGLE: &str = "Diagramme";
pub const GUI_CHART_LOGICAL: &str = "(taille)";
pub const GUI_CHART_ALLOCATED: &str = "(taille allouée)";
pub const GUI_CHART_SHOW_FREE: &str = "Tout le disque";
pub const GUI_CHART_UNSCANNED: &str = "Non analysé";
pub const GUI_CHART_UNSCANNED_HINT: &str = "Espace occupé que l'analyse n'a pas parcouru : autres points de montage\nou sous-volumes, dossiers inaccessibles, fichiers système du disque.";
pub const GUI_CHART_FREE: &str = "Espace libre";
pub const GUI_CHART_OTHERS: &str = "Autres";
pub const GUI_CHART_ITEMS: &str = "éléments";
pub const GUI_CHART_FILES: &str = "fichiers";
pub const GUI_CHART_PARENT: &str = "Dossier parent";
pub const GUI_CHART_PARENT_HINT: &str = "Remonter au dossier parent";
pub const GUI_CHART_HINT: &str = "Clic : détailler ce dossier · Clic droit : actions";
/// États vides communs à plusieurs écrans.
pub const GUI_EMPTY_NOTHING: &str = "Rien à afficher";
pub const GUI_EMPTY_NOTHING_DETAIL: &str =
    "Ce dossier ne contient aucun fichier de taille non nulle.";
pub const GUI_EMPTY_SCANNING: &str = "Analyse en cours";
pub const GUI_CHART_MODE_FOLDERS: &str = "Dossiers";
pub const GUI_CHART_MODE_TYPES: &str = "Types";
pub const GUI_CHART_OTHER_TYPES: &str = "Autres types";
pub const GUI_CHART_TYPES_WORD: &str = "types";
pub const GUI_CHART_TYPES_WAIT: &str = "La répartition par type s'affichera à la fin de l'analyse.";
pub const GUI_CHART_TYPE_HINT: &str = "Clic : détail par extension dans l'onglet Types";
pub const GUI_DISK_USED: &str = "utilisés";
pub const GUI_DISK_FREE: &str = "libres";
pub const GUI_DISK_TOTAL: &str = "au total";
pub const GUI_DISK_CONTAINING: &str = "(disque contenant le dossier analysé)";

// --- Âge des fichiers et recherche -----------------------------------------------------

pub const AGE_LESS_MONTH: &str = "Moins d'un mois";
pub const AGE_1_6_MONTHS: &str = "1 à 6 mois";
pub const AGE_6_12_MONTHS: &str = "6 à 12 mois";
pub const AGE_1_3_YEARS: &str = "1 à 3 ans";
pub const AGE_MORE_3_YEARS: &str = "Plus de 3 ans";
pub const AGE_UNKNOWN: &str = "Date inconnue";
pub const CLI_ARG_AGES: &str = "Afficher la répartition par âge de dernière modification";
pub const CLI_ARG_COPY_ISSUES: &str = "Lister les problèmes de copie avant une migration : chemins de plus de 259 caractères, fichiers de plus de 4 Gio (FAT32), noms refusés par OneDrive, éléments illisibles";
pub const CLI_COPY_TITLE: &str = "Problèmes de copie";
pub const CLI_ARG_COPY_TIME: &str = "Estimer la durée de copie du dossier analysé : clé USB 3 et réseau 1 Gbit/s (100 Mo/s, plus un temps fixe par fichier)";
pub const CLI_COPY_TIME_TITLE: &str = "Durée de copie estimée";
pub const CLI_ARG_CLEANUP: &str = "Chiffrer ce qui peut libérer de la place, des pistes à vérifier : fichiers temporaires, caches, corbeille, Windows.old, fichiers de Windows Update…";
pub const CLI_CLEANUP_TITLE: &str = "Ce qui peut partir";
pub const CLI_ARG_VERIFY_COPY: &str = "Vérifier une copie du dossier analysé : éléments absents, en plus, de taille ou de date différente. Code de sortie 2 si la copie est incomplète";
pub const CLI_ARG_VERIFY_CONTENT: &str = "Avec --verify-copy : relire aussi le contenu des fichiers de même taille et de même date (plus lent)";
pub const CLI_VERIFY_TITLE: &str = "Vérification de la copie";
pub const CLI_VERIFY_FAILED: &str = "Impossible d'analyser la copie";
pub const CLI_COPY_NONE: &str = "aucun";
pub const CLI_COPY_MORE: &str = "autres";
pub const CLI_ARG_PATTERN: &str =
    "Ne lister (--top) que les fichiers dont le nom correspond : *.log, IMG_????.jpg, *.pst;*.ost…";
pub const CLI_ARG_MIN_SIZE: &str =
    "Ne lister (--top) que les fichiers d'au moins cette taille : 100M, 2G, 500Ko…";
pub const CLI_ARG_OLDER: &str =
    "Ne lister (--top) que les fichiers non modifiés depuis au moins N jours";
pub const CLI_ARG_NEWER: &str =
    "Ne lister (--top) que les fichiers modifiés depuis moins de N jours";
pub const CLI_AGES_TITLE: &str = "Répartition par âge de dernière modification";
pub const CLI_FILTER_MATCHES: &str = "fichiers correspondent au filtre, pour";
pub const CLI_ERR_SIZE: &str = "taille invalide (exemples : 100M, 2G, 500Ko)";
pub const GUI_COL_AGE: &str = "Dernière modification";
pub const GUI_AGES_WAIT: &str = "La répartition par âge sera calculée à la fin de l'analyse.";
pub const GUI_AGES_PICK: &str = "Sélectionnez une tranche d'âge pour voir ses plus gros fichiers.";
pub const GUI_SEARCH_WAIT: &str = "La recherche sera disponible à la fin de l'analyse.";
pub const GUI_SEARCH_NONE: &str = "Aucun fichier ne correspond";
pub const GUI_SEARCH_NONE_DETAIL: &str = "Élargissez les critères, ou effacez les filtres.";
pub const GUI_AGES_NONE: &str = "Aucun fichier à dater";
pub const GUI_SEARCH_NAME: &str = "Nom :";
pub const GUI_SEARCH_NAME_HINT: &str = "*.log ; *.pst ; rapport…";
pub const GUI_SEARCH_NAME_TIP: &str = "* = n'importe quelle suite, ? = un caractère, plusieurs motifs séparés par ; — sans joker, le texte est cherché n'importe où dans le nom. Majuscules ignorées.";
pub const GUI_SEARCH_MIN_SIZE: &str = "Taille min. :";
pub const GUI_SEARCH_MIN_HINT: &str = "ex. 100 Mio";
pub const GUI_SEARCH_SIZE_INVALID: &str = "Taille invalide (exemples : 100 Mio, 2G, 500 Ko)";
pub const GUI_SEARCH_DATE: &str = "Modifié :";
pub const GUI_SEARCH_TYPE: &str = "Type :";
pub const GUI_SEARCH_ALL_TYPES: &str = "Tous les types";
pub const GUI_SEARCH_CLEAR: &str = "Effacer les filtres";
pub const GUI_SEARCH_RESULT: &str = "fichiers correspondent";
pub const GUI_SEARCH_OF_TOTAL: &str = "de l'analyse";
pub const GUI_SEARCH_SHOWN: &str = "plus gros affichés";
pub const GUI_DATE_ANY: &str = "N'importe quand";
pub const GUI_DATE_NEWER_MONTH: &str = "Il y a moins d'un mois";
pub const GUI_DATE_NEWER_6M: &str = "Il y a moins de 6 mois";
pub const GUI_DATE_OLDER_6M: &str = "Il y a plus de 6 mois";
pub const GUI_DATE_OLDER_1Y: &str = "Il y a plus d'un an";
pub const GUI_DATE_OLDER_3Y: &str = "Il y a plus de 3 ans";

// --- Doublons --------------------------------------------------------------------------

pub const DUP_STAGE_PARTIAL: &str = "Lecture du début des fichiers de même taille";
pub const DUP_STAGE_FULL: &str = "Comparaison complète des candidats";
pub const DUP_STAGE_DONE: &str = "Terminé";
pub const CLI_ARG_DUPLICATES: &str =
    "Chercher les fichiers en double (taille minimale : --min-size, 1 Mio par défaut)";
pub const CLI_DUP_TITLE: &str = "Fichiers en double";
pub const CLI_DUP_GROUPS: &str = "groupes";
pub const CLI_DUP_RECOVERABLE: &str = "récupérables";
pub const CLI_DUP_READ: &str = "fichiers lus au début";
pub const CLI_DUP_READ_FULL: &str = "en entier";
pub const CLI_DUP_SKIPPED: &str = "ignorés (illisibles ou modifiés depuis le scan)";
pub const CLI_DUP_COPIES: &str = "exemplaires de";
pub const CLI_DUP_MORE: &str = "autres groupes (augmenter --top pour les voir)";
pub const GUI_DUP_INTRO: &str = "Les fichiers de même taille sont comparés sur leurs 64 premiers Kio, puis en entier s'ils coïncident encore (empreinte BLAKE3). Lecture seule : rien n'est modifié.";
pub const GUI_DUP_NOTE: &str = "Ignorés : fichiers vides, liens durs (déjà un seul fichier), liens symboliques et fichiers « en ligne uniquement » (OneDrive…), pour ne pas les télécharger.";
pub const GUI_DUP_MIN: &str = "Taille minimale :";
pub const GUI_DUP_START: &str = "Chercher les doublons";
pub const GUI_DUP_RESTART: &str = "Relancer la recherche";
pub const GUI_DUP_STOP: &str = "Arrêter";
pub const GUI_DUP_WAIT: &str = "La recherche de doublons sera disponible à la fin de l'analyse.";
pub const GUI_DUP_GROUPS: &str = "groupes de doublons";
pub const GUI_DUP_RECOVERABLE: &str = "récupérables";
pub const GUI_DUP_NONE: &str = "Aucun doublon trouvé";
pub const GUI_DUP_NONE_DETAIL: &str =
    "Aucun fichier d'au moins la taille minimale n'existe en plusieurs exemplaires.";
pub const GUI_DUP_READY: &str = "Aucune recherche lancée";
pub const GUI_DUP_CANCELLED: &str = "Recherche interrompue : résultats incomplets.";
pub const GUI_DUP_COPIES: &str = "exemplaires de";
pub const GUI_DUP_READ: &str = "fichiers lus au début";
pub const GUI_DUP_READ_FULL: &str = "en entier";
pub const GUI_DUP_SKIPPED: &str = "ignorés (illisibles ou modifiés depuis l'analyse)";
pub const GUI_DUP_KEEP: &str = "À garder";
pub const GUI_DUP_KEEP_HINT: &str =
    "Le plus ancien exemplaire, sans doute l'original : c'est celui qu'on garde.";
pub const GUI_DUP_TRASH: &str = "Corbeille";
pub const GUI_DUP_TRASH_HINT: &str = "Envoyer cet exemplaire à la corbeille (avec confirmation)";

// --- Analyses enregistrées et comparaison ------------------------------------------------

pub const SNAP_ERR_IO: &str = "Lecture impossible";
pub const SNAP_ERR_NOT_SCANDISK: &str = "Ce fichier n'est pas une analyse ScanDisk.";
pub const SNAP_ERR_VERSION: &str = "Analyse enregistrée par une version incompatible de ScanDisk";
pub const SNAP_ERR_CORRUPT: &str = "Fichier d'analyse endommagé";
pub const SNAP_ERR_VARINT: &str = "nombre mal codé";
pub const SNAP_ERR_COUNTER: &str = "compteur invalide";
pub const SNAP_ERR_NAME: &str = "nom trop long";
pub const SNAP_ERR_END: &str = "fin de fichier absente";
pub const SNAP_ERR_LIMIT: &str = "L’analyse dépasse la limite de chargement.";
pub const SNAP_ERR_MEMORY: &str = "Mémoire insuffisante pour charger l’analyse.";

// --- Rapport HTML ----------------------------------------------------------------------

pub const REPORT_TITLE: &str = "Rapport d'occupation disque";
pub const REPORT_SCANNED_ON: &str = "Analyse du";
pub const REPORT_VOLUME: &str = "Occupation du disque";
pub const REPORT_USED_OF: &str = "utilisés sur";
pub const REPORT_FREE: &str = "libres";
pub const REPORT_FOLDERS: &str = "Dossiers et fichiers les plus volumineux";
pub const REPORT_TREE: &str = "Arborescence complète";
pub const REPORT_TREE_WHAT_DIRS: &str = "Sous-dossiers";
pub const REPORT_TREE_WHAT_FILES: &str = "Sous-dossiers et fichiers";
pub const REPORT_TREE_ALL_LEVELS: &str = "à toutes les profondeurs";
pub const REPORT_TREE_ONE_LEVEL: &str = "directs (un seul niveau)";
pub const REPORT_TREE_ON: &str = "sur";
pub const REPORT_TREE_LEVELS: &str = "niveaux";
pub const REPORT_TREE_SORTED: &str = "triés par taille ; pourcentages du dossier parent.";
pub const REPORT_PAGE: &str = "Page";
pub const REPORT_TYPES: &str = "Répartition par type de fichiers";
pub const REPORT_MAIN_EXTENSIONS: &str = "Principales extensions";
pub const REPORT_AGES: &str = "Âge des fichiers (dernière modification)";
pub const REPORT_LARGEST: &str = "Plus gros fichiers";
pub const REPORT_DUPLICATES: &str = "Fichiers en double";
pub const REPORT_DUP_RECOVERABLE: &str = "Récupérable (doublons)";
pub const REPORT_DUP_COPIES: &str = "Exemplaires";
pub const REPORT_ERRORS: &str = "Éléments inaccessibles";
pub const REPORT_ERRORS_NOTE: &str =
    "Ces dossiers n'ont pas pu être lus (droits insuffisants) : leur taille n'est pas comptée.";
pub const REPORT_FOOTER: &str = "Rapport généré par ScanDisk";
pub const REPORT_GENERATED_ON: &str = "le";
pub const CLI_ARG_SAVE: &str =
    "Enregistrer l'analyse dans ce fichier (.scandisk) pour la rouvrir ou la comparer plus tard";
pub const CLI_ARG_COMPARE: &str =
    "Comparer avec une analyse enregistrée (.scandisk) : ce qui a grossi ou diminué";
pub const CLI_ARG_HTML: &str =
    "Écrire un rapport HTML autonome dans ce fichier (doublons inclus avec --duplicates)";
pub const CLI_ARG_PDF: &str =
    "Écrire un rapport PDF (A4) dans ce fichier (doublons inclus avec --duplicates)";
pub const CLI_ARG_FULL_TREE: &str =
    "Rapports HTML et PDF : arborescence complète (tous les sous-dossiers) au lieu des plus gros";
pub const CLI_ARG_WITH_FILES: &str = "Avec --full-tree : lister aussi les fichiers";
pub const CLI_COMPARE_TITLE: &str = "Évolution depuis l'analyse du";
pub const CLI_COMPARE_FAILED: &str = "Impossible de lire l'analyse à comparer";
pub const DIFF_ADDED: &str = "nouveau";
pub const DIFF_REMOVED: &str = "supprimé";

// --- Interface : exports, analyses enregistrées, évolution -------------------------------

pub const GUI_MENU_EXPORT: &str = "Exporter";
pub const GUI_EXPORT_HTML: &str = "Rapport HTML (à remettre au client)…";
pub const GUI_EXPORT_CSV: &str = "Tableau CSV (Excel)…";
pub const GUI_EXPORT_JSON: &str = "Données JSON…";
pub const GUI_SAVE_SCAN: &str = "Enregistrer l'analyse…";
pub const GUI_COMPARE_SCAN: &str = "Comparer avec une analyse enregistrée…";
pub const GUI_OPEN_SCAN: &str = "Ouvrir une analyse…";
pub const GUI_EXPORT_RUNNING: &str = "Export en cours…";
pub const GUI_EXPORT_DONE: &str = "Fichier écrit :";
pub const GUI_EXPORT_FAILED: &str = "Échec de l'écriture";
pub const GUI_OPEN_FAILED: &str = "Impossible d'ouvrir l'analyse";
pub const GUI_LOADED_FROM: &str = "Analyse enregistrée du";
pub const GUI_FILTER_HTML: &str = "Rapport HTML";
pub const GUI_FILTER_PDF: &str = "Rapport PDF";
pub const GUI_EXPORT_PDF: &str = "Rapport PDF (à imprimer ou envoyer)…";
pub const GUI_MENU_EXPORT_TREE: &str = "Exporter cette arborescence";
pub const GUI_EXPORT_FORMAT_PDF: &str = "PDF";
pub const GUI_EXPORT_FORMAT_HTML: &str = "HTML";
pub const GUI_EXPORT_FORMAT_CSV: &str = "CSV (Excel)";
pub const GUI_EXPORT_FORMAT_JSON: &str = "JSON";
pub const GUI_FILTER_CSV: &str = "Tableau CSV";
pub const GUI_FILTER_JSON: &str = "Données JSON";
pub const GUI_FILTER_SCAN: &str = "Analyse ScanDisk";
pub const GUI_CHANGES_TITLE: &str = "Comparé à l'analyse du";
pub const GUI_CHANGES_OTHER_ROOT: &str =
    "Attention : l'analyse enregistrée portait sur un autre dossier";
pub const GUI_CHANGES_NONE: &str = "Aucun changement d'au moins 1 Mio";
pub const GUI_CHANGES_HINT: &str =
    "Seuls les écarts d'au moins 1 Mio sont listés · Double-clic : afficher dans l'arborescence";
pub const GUI_COL_BEFORE: &str = "Avant";
pub const GUI_COL_AFTER: &str = "Maintenant";
pub const GUI_COL_DELTA: &str = "Écart";
pub const GUI_CHANGES_CLOSE: &str = "Fermer la comparaison";
pub const CLI_ARG_NO_MFT: &str =
    "Windows : ne pas lire directement la MFT NTFS (parcours classique, même en administrateur)";
pub const CLI_FAST_NTFS: &str = "lecture directe NTFS";
pub const GUI_OPT_FAST_NTFS: &str =
    "Lecture directe NTFS en administrateur (Windows, beaucoup plus rapide)";

// --- Barre d'outils, réglages et rapports --------------------------------------------------------

pub const GUI_PORTABLE: &str = "(portable)";
pub const GUI_RB_NEWS: &str = "Nouveautés";
pub const GUI_NEWS_TITLE: &str = "Nouveautés de ScanDisk";
pub const GUI_NEWS_SINCE: &str = "Ce qui a changé depuis la version";
pub const GUI_NEWS_CLOSE: &str = "Fermer";
pub const GUI_VERSION: &str = "Version";
pub const GUI_GROUP_SIZES: &str = "Tailles";
pub const GUI_GROUP_SCOPE: &str = "Portée";
pub const GUI_GROUP_THEME: &str = "Thème";
pub const GUI_GROUP_SCAN_OPTIONS: &str = "Analyse (appliqué au prochain scan)";
pub const GUI_RB_RESCAN: &str = "Réanalyser";
pub const GUI_RB_STOP: &str = "Arrêter";
pub const GUI_RB_ELEVATE: &str = "Mode rapide (admin)";
pub const GUI_RB_ELEVATE_HINT: &str = "Relancer ScanDisk en administrateur (invite refusée au lancement, ou compte sans droits) : il lit alors directement la table des fichiers NTFS (MFT), 10 à 20 fois plus vite, et compte aussi les dossiers protégés.";
pub const GUI_ELEVATE_CANCELLED: &str = "Relance en administrateur annulée.";
pub const GUI_SLOW_SCAN_HINT: &str = "Analyse classique, sans droits administrateur. Pour un disque entier, « Mode rapide (admin) » lit directement la table NTFS : 10 à 20 fois plus vite.";
pub const GUI_RB_LOGICAL: &str = "Taille";
pub const GUI_RB_ALLOCATED: &str = "Taille allouée";
pub const GUI_RB_BINARY: &str = "Kio, Mio, Gio";
pub const GUI_RB_DECIMAL: &str = "Ko, Mo, Go";
pub const GUI_RB_PDF: &str = "PDF";
pub const GUI_RB_HTML: &str = "HTML";
pub const GUI_RB_CSV: &str = "CSV (Excel)";
pub const GUI_RB_JSON: &str = "JSON";
pub const GUI_RB_THEME_SYSTEM: &str = "Système";
pub const GUI_RB_THEME_LIGHT: &str = "Clair";
pub const GUI_RB_THEME_DARK: &str = "Sombre";

// --- Barre latérale, barre d'outils et ligne de résumé (0.3.0) ----------------------------

pub const GUI_NAV_HOME: &str = "Accueil";
pub const GUI_NAV_OVERVIEW: &str = "Vue d'ensemble";
pub const GUI_NAV_TYPES: &str = "Types";
pub const GUI_NAV_AGES: &str = "Âge des fichiers";
pub const GUI_NAV_SEARCH: &str = "Recherche";
pub const GUI_NAV_DUPLICATES: &str = "Doublons";
pub const GUI_NAV_CHANGES: &str = "Évolution";
pub const GUI_NAV_REPORTS: &str = "Rapports";
pub const GUI_NAV_MIGRATION: &str = "Migration";

// --- Migration : problèmes de copie ------------------------------------------------------

pub const GUI_COPY_TITLE: &str = "Problèmes de copie";
pub const GUI_COPY_WAIT: &str = "Les problèmes de copie seront cherchés à la fin de l'analyse.";
pub const GUI_COPY_NONE: &str = "Aucun problème de copie";
pub const GUI_COPY_NONE_DETAIL: &str =
    "Chemins, tailles et noms conviennent à Windows, à une clé en FAT32 et à OneDrive.";
pub const GUI_ESTIMATE_TITLE: &str = "Durée de la copie";
pub const GUI_ESTIMATE_ALL: &str = "Tout cocher";
pub const GUI_ESTIMATE_NONE: &str = "Tout décocher";
pub const GUI_ESTIMATE_SELECTION: &str = "Sélection";
pub const GUI_ESTIMATE_FILES: &str = "fichiers";
pub const GUI_ESTIMATE_DIRS: &str = "dossiers";
pub const GUI_ESTIMATE_USB: &str = "Clé USB 3";
pub const GUI_ESTIMATE_NETWORK: &str = "Réseau 1 Gbit/s";
pub const GUI_ESTIMATE_MB_S: &str = "Mo/s";
pub const GUI_ESTIMATE_MS_FILE: &str = "ms par fichier";
pub const GUI_ESTIMATE_HINT: &str = "Estimation : le volume au débit du support, plus un temps fixe par fichier. Débits réglables dans Réglages › Migration.";
pub const GUI_GROUP_MIGRATION: &str = "Migration : débits de la durée estimée";
pub const GUI_COPY_PICK: &str = "Sélectionnez un problème pour voir les éléments concernés.";
pub const GUI_COL_PROBLEM: &str = "Problème";
pub const GUI_COL_ITEMS: &str = "Éléments";
pub const COPY_LONG_PATHS: &str = "Chemins de plus de 259 caractères";
pub const COPY_LONG_PATHS_HINT: &str = "L'Explorateur et beaucoup d'outils de copie s'arrêtent sur ces chemins (tout le contenu des dossiers listés est touché). Raccourcir un nom de dossier, ou copier avec robocopy.";
pub const COPY_LARGE_FILES: &str = "Fichiers de plus de 4 Gio";
pub const COPY_LARGE_FILES_HINT: &str =
    "Une clé ou un disque en FAT32 refuse ces fichiers : le formater en exFAT ou en NTFS.";
pub const COPY_BAD_NAMES: &str = "Noms refusés par OneDrive";
pub const COPY_BAD_NAMES_HINT: &str = "OneDrive et SharePoint refusent ces noms : caractères \" * : < > ? / \\ |, espace au début ou à la fin, point à la fin, noms réservés (CON, NUL, COM1…), fichiers temporaires d'Office (~$).";
pub const COPY_UNREADABLE: &str = "Éléments illisibles";
pub const COPY_TIME_UNDER_A_MINUTE: &str = "moins d'une minute";

// --- Nettoyage : ce qui peut partir (D1) ---------------------------------------------------

pub const CLEAN_TEMP: &str = "Fichiers temporaires";
pub const CLEAN_TEMP_HINT: &str = "Fichiers laissés par Windows et les programmes (dossiers Temp). Le Nettoyage de disque supprime les fichiers temporaires qui ne sont plus utilisés ; les fichiers encore ouverts restent en place.";
pub const CLEAN_BROWSERS: &str = "Caches des navigateurs";
pub const CLEAN_BROWSERS_HINT: &str = "Copies de pages web gardées par Chrome, Edge, Brave et Firefox. Elles se vident dans chaque navigateur : Paramètres › Confidentialité › Effacer les données de navigation › Images et fichiers en cache. Les mots de passe et l'historique ne sont pas touchés.";
pub const CLEAN_TEAMS: &str = "Cache de Teams";
pub const CLEAN_TEAMS_HINT: &str = "Fichiers temporaires de Microsoft Teams. Quitter Teams (y compris dans la zone de notification), puis supprimer ces dossiers ; Teams les recrée au démarrage. Pour le nouveau Teams : Paramètres de Windows › Applications › Teams › Options avancées › Réinitialiser.";
pub const CLEAN_RECYCLE_BIN: &str = "Corbeille";
pub const CLEAN_RECYCLE_BIN_HINT: &str = "Fichiers supprimés mais encore récupérables. Vider la corbeille les efface définitivement : vérifiez d'abord avec l'utilisateur qu'il n'y a rien à récupérer.";
pub const CLEAN_WINDOWS_OLD: &str = "Ancienne installation de Windows";
pub const CLEAN_WINDOWS_OLD_HINT: &str = "Windows.old garde la version précédente de Windows après une mise à jour majeure, pour revenir en arrière pendant 10 jours. Ensuite, le Nettoyage de disque l'enlève : « Nettoyer les fichiers système », puis « Installation(s) précédente(s) de Windows ».";
pub const CLEAN_UPDATES: &str = "Fichiers de Windows Update";
pub const CLEAN_UPDATES_HINT: &str = "Mises à jour déjà téléchargées et installées. Le Nettoyage de disque les enlève : « Nettoyer les fichiers système », puis « Nettoyage de Windows Update ».";
pub const CLEAN_RESTORE_POINTS: &str = "Points de restauration";
pub const CLEAN_RESTORE_POINTS_HINT: &str = "System Volume Information contient les points de restauration et les clichés instantanés. Le dernier point est utile en cas de panne : supprimer seulement les anciens (Protection du système › Configurer, ou Nettoyage de disque › Autres options). Sans droits administrateur, la taille n'est souvent pas lisible.";
pub const CLEAN_APP_CACHE: &str = "Caches des applications";
pub const CLEAN_APP_CACHE_HINT: &str = "Dossier ~/.cache : vignettes, caches des navigateurs et des applications, qui se recréent au besoin. Fermer les applications, puis vider le dossier, ou utiliser BleachBit.";
pub const CLEAN_PACKAGES: &str = "Cache des paquets";
pub const CLEAN_PACKAGES_HINT: &str = "Paquets déjà installés gardés par le gestionnaire de paquets. Arch : « paccache -rk1 » ; Debian, Ubuntu : « sudo apt clean » ; Fedora : « sudo dnf clean packages ».";
pub const CLEAN_JOURNAL: &str = "Journal du système";
pub const CLEAN_JOURNAL_HINT: &str =
    "Journaux de systemd. « sudo journalctl --vacuum-size=200M » garde les 200 derniers Mo.";

pub const CLEAN_TEMP_ACTION: &str = "Nettoyage de disque › Fichiers temporaires";
pub const CLEAN_BROWSERS_ACTION: &str =
    "Dans chaque navigateur : Effacer les données de navigation › Images et fichiers en cache";
pub const CLEAN_TEAMS_ACTION: &str =
    "Quitter Teams, puis vider son cache (ou réinitialiser le nouveau Teams)";
pub const CLEAN_RECYCLE_BIN_ACTION: &str = "Vider la corbeille, avec l'accord de l'utilisateur";
pub const CLEAN_WINDOWS_OLD_ACTION: &str = "Nettoyage de disque › Nettoyer les fichiers système › Installation(s) précédente(s) de Windows";
pub const CLEAN_UPDATES_ACTION: &str =
    "Nettoyage de disque › Nettoyer les fichiers système › Nettoyage de Windows Update";
pub const CLEAN_RESTORE_POINTS_ACTION: &str =
    "Protection du système : supprimer les anciens points de restauration";
pub const CLEAN_APP_CACHE_ACTION: &str = "Vider ~/.cache, applications fermées (ou BleachBit)";
pub const CLEAN_PACKAGES_ACTION: &str = "paccache -rk1, sudo apt clean ou sudo dnf clean packages";
pub const CLEAN_JOURNAL_ACTION: &str = "sudo journalctl --vacuum-size=200M";
pub const SHORTCUT_UNINSTALL: &str = "Désinstaller un programme";
pub const SHORTCUT_DISK_CLEANUP: &str = "Nettoyage de disque";
pub const SHORTCUT_FREE_UP_SPACE: &str = "Libérer de l'espace…";
pub const REPORT_RECO: &str = "Recommandations";
pub const REPORT_RECO_CAN_FREE: &str = "Vous pouvez libérer jusqu'à";
pub const REPORT_RECO_TO_CHECK: &str = "à vérifier avant de supprimer";
pub const CLEAN_NO_GOING_BACK: &str = "Supprimer l'ancienne installation de Windows ou les points de restauration empêche de revenir en arrière.";
pub const REPORT_RECO_WHAT: &str = "Ce qui peut partir";
pub const REPORT_RECO_HOW: &str = "Comment";
pub const REPORT_RECO_DUPLICATES: &str = "Doublons à trier avec l'utilisateur";
pub const GUI_NAV_CLEANUP: &str = "Nettoyage";
pub const GUI_CLEAN_WAIT: &str = "Ce qui peut partir sera chiffré à la fin de l'analyse.";
pub const GUI_CLEAN_NONE: &str = "Rien à libérer ici";
pub const GUI_CLEAN_NONE_DETAIL: &str = "Aucun emplacement connu (fichiers temporaires, caches, corbeille, Windows.old…) dans le dossier analysé. Analysez le disque entier pour tout trouver.";
pub const GUI_CLEAN_TOTAL: &str = "peuvent être libérés : des pistes à vérifier";
pub const GUI_CLEAN_INTRO: &str = "ScanDisk chiffre et explique ; il ne supprime rien lui-même, sauf la corbeille si vous le demandez. Suivez l'action indiquée pour chaque piste.";
pub const GUI_CLEAN_OPEN_CLEANMGR: &str = "Ouvrir le Nettoyage de disque";
pub const GUI_CLEAN_OPEN_PROTECTION: &str = "Ouvrir la Protection du système";
pub const GUI_CLEAN_COL_WHAT: &str = "Ce qui peut partir";
pub const GUI_CLEAN_COL_SIZE: &str = "Dossiers";
pub const GUI_CLEAN_EMPTY: &str = "Vider la corbeille…";
#[cfg(not(windows))]
pub const GUI_CLEAN_EMPTY_CONFIRM: &str =
    "Vider définitivement la corbeille de la session (dossier personnel et autres disques)";
#[cfg(windows)]
pub const GUI_CLEAN_EMPTY_CONFIRM: &str = "Vider définitivement la corbeille de ce lecteur";
#[cfg(not(windows))]
pub const GUI_CLEAN_EMPTY_SCOPE: &str = "La corbeille est vidée en entier, sur tous les disques, y compris ce qui n'apparaît pas dans cette analyse.";
#[cfg(windows)]
pub const GUI_CLEAN_EMPTY_SCOPE: &str = "La corbeille de ce lecteur est vidée en entier, y compris ce qui n'apparaît pas dans cette analyse.";
pub const GUI_CLEAN_EMPTY_IN_SCAN: &str = "Dans cette analyse :";
pub const GUI_CLEAN_ITEM: &str = "élément";
pub const GUI_CLEAN_ITEMS: &str = "éléments";
pub const GUI_CLEAN_MEASURING: &str = "Mesure de la corbeille…";
pub const GUI_CLEAN_ALREADY_EMPTY: &str = "La corbeille de la session est déjà vide.";
pub const GUI_CLEAN_MEASURE_FAILED: &str = "La corbeille n'a pas pu être mesurée";
pub const GUI_CLEAN_BIN_CHANGED: &str = "La taille ou le nombre d'éléments de la corbeille a changé depuis la mesure. Voici son nouveau contenu : confirmez de nouveau pour la vider.";
pub const GUI_CLEAN_EMPTY_YES: &str = "Vider";
pub const GUI_CLEAN_EMPTY_NO: &str = "Annuler";
pub const GUI_CLEAN_EMPTYING: &str = "Vidage de la corbeille…";
pub const GUI_CLEAN_EMPTIED: &str = "Corbeille vidée.";
pub const GUI_CLEAN_EMPTY_FAILED: &str = "La corbeille n'a pas pu être vidée";
pub const GUI_CLEAN_EMPTY_LIVE_ONLY: &str =
    "Analyse rouverte : la corbeille se vide depuis une analyse en direct du disque.";
pub const GUI_FREE_UP_TITLE: &str = "Libérer de l'espace ?";
pub const GUI_FREE_UP_CONFIRM: &str = "Libérer de l'espace";
pub const GUI_FREE_UP_NOTE: &str = "OneDrive ne gardera plus ces fichiers qu'en ligne : ils restent visibles dans l'Explorateur et se téléchargent de nouveau à la première ouverture. Rien n'est supprimé, mais il faudra une connexion pour les rouvrir.";
pub const GUI_FREE_UP_DONE: &str = "Libération demandée à OneDrive pour";
pub const GUI_FREE_UP_ITEMS: &str = "éléments";
pub const GUI_FREE_UP_ITEMS_FAILED: &str = "en échec";
pub const GUI_FREE_UP_RESCAN: &str = "Relancez l'analyse du dossier pour voir la place gagnée.";
pub const GUI_FREE_UP_FAILED: &str = "Impossible de libérer l'espace de";
pub const GUI_FREE_UP_ITEMS_SKIPPED: &str = "hors synchronisation, laissés tels quels";
pub const FREE_UP_NOT_SYNCED: &str = "ce dossier n'est pas synchronisé par OneDrive (ni par un autre service en ligne). Rien n'y est gardé en ligne, il n'y a rien à libérer.";
pub const FREE_UP_THROUGH_LINK: &str =
    "le chemin passe par un lien ou une jonction. Action refusée.";

// --- Migration : vérification d'une copie ------------------------------------------------

pub const CHECK_MISSING: &str = "Absents de la copie";
pub const CHECK_MISSING_HINT: &str = "Ces éléments de la source ne sont pas dans la copie (un dossier absent est listé seul, avec ses fichiers). Les recopier avant d'éteindre l'ancien poste ou serveur.";
pub const CHECK_LINK: &str = "Liens au lieu de copies";
pub const CHECK_LINK_HINT: &str = "Dans la copie, un lien (jonction ou lien symbolique) remplace un vrai dossier ou fichier de la source, renvoie ailleurs que le lien de la source, ou ne mène nulle part : les données ne sont pas copiées. Recopier ces éléments pour de vrai.";
pub const CHECK_EXTRA: &str = "En plus dans la copie";
pub const CHECK_EXTRA_HINT: &str = "La copie contient ces éléments, absents de la source : fichiers ajoutés depuis, ou fichiers créés par le système (Thumbs.db, desktop.ini). Rien à faire en général.";
pub const CHECK_SIZE: &str = "Taille différente";
pub const CHECK_SIZE_HINT: &str = "Même nom, mais pas la même taille : copie interrompue, ou fichier modifié d'un côté depuis la copie.";
pub const CHECK_DATE: &str = "Date différente";
pub const CHECK_DATE_HINT: &str = "Même taille, mais une date de modification différente de plus de 2 secondes : fichier modifié depuis, ou outil de copie qui ne garde pas les dates. Le contenu peut être identique ; cocher « Vérifier aussi le contenu » pour le savoir.";
pub const CHECK_CONTENT: &str = "Contenu différent";
pub const CHECK_CONTENT_HINT: &str = "Même taille et même date, mais un contenu différent : fichier abîmé pendant la copie. Le recopier.";
pub const CHECK_UNREADABLE: &str = "Illisibles";
pub const CHECK_CASE: &str = "Casse différente";
pub const CHECK_CASE_HINT: &str = "Retrouvés dans la copie sous un nom aux majuscules et minuscules différentes (copie vers Windows, un NAS ou OneDrive). Les données sont là, mais pour Linux et certains NAS ce sont deux noms différents : vérifier les raccourcis et scripts qui les citent.";
pub const CHECK_UNICODE: &str = "Forme Unicode différente";
pub const CHECK_UNICODE_HINT: &str = "Même nom à l'écran, mais les lettres accentuées sont codées autrement (précomposées d'un côté, lettre et accent séparés de l'autre, comme sur un Mac ou certains NAS). Les données sont là ; certains logiciels peuvent pourtant ne pas reconnaître le nom.";
pub const CHECK_TOO_DEEP: &str = "Non comparés (trop profonds)";
pub const CHECK_TOO_DEEP_HINT: &str = "Ces dossiers sont à plus de 512 niveaux de la racine : leur contenu n'a pas été comparé. Une telle profondeur vient souvent d'une boucle de dossiers ; les vérifier à la main.";
pub const GUI_MIGRATION_BEFORE: &str = "Avant la copie";
pub const GUI_MIGRATION_AFTER: &str = "Après la copie";
pub const GUI_CHECK_INTRO: &str = "Comparez la source analysée à sa copie (nouveau serveur, disque, clé) : ce qui manque, ce qui diffère, ce qui est en plus.";
pub const GUI_CHECK_PICK: &str = "Choisir la copie…";
pub const GUI_CHECK_NO_COPY: &str = "Aucune copie choisie";
pub const GUI_CHECK_CONTENT: &str =
    "Vérifier aussi le contenu (plus lent : chaque fichier est relu des deux côtés)";
pub const GUI_CHECK_RUN: &str = "Vérifier";
pub const GUI_CHECK_STOP: &str = "Arrêter";
pub const GUI_CHECK_SCANNING: &str = "Analyse de la copie";
pub const GUI_CHECK_ITEMS: &str = "éléments";
pub const GUI_CHECK_READING: &str = "Relecture du contenu";
pub const GUI_CHECK_FAILED: &str = "Vérification impossible";
pub const GUI_CHECK_COMPLETE: &str = "Copie complète";
pub const GUI_CHECK_INCOMPLETE: &str = "Copie incomplète";
pub const GUI_CHECK_COMPARED: &str = "fichiers comparés";
pub const GUI_CHECK_BY_CONTENT: &str = "taille, date et contenu";
pub const GUI_CHECK_BY_SIZE_DATE: &str = "taille et date seulement";
pub const GUI_CHECK_IDENTICAL: &str = "La copie est identique à la source";
pub const GUI_COL_GAP: &str = "Écart";
pub const GUI_CHECK_COL_PATH: &str = "Chemin";
pub const GUI_CHECK_COL_SOURCE: &str = "Source";
pub const GUI_CHECK_COL_COPY: &str = "Copie";
pub const CHECK_UNREADABLE_HINT: &str = "ScanDisk n'a pas pu lire ces éléments d'un côté ou de l'autre : la vérification est incomplète pour eux.";
pub const COPY_UNREADABLE_HINT: &str = "ScanDisk n'a pas pu les lire : une copie avec les mêmes droits échouera aussi. Relancer en administrateur, ou vérifier les autorisations.";
pub const GUI_SIDE_DRIVES: &str = "Lecteurs";
pub const GUI_SIDE_DRIVES_REFRESH: &str = "Actualiser la liste des lecteurs";
pub const GUI_SIDE_HEALTH: &str = "Santé";
pub const GUI_SIDE_SAVED: &str = "Analyses enregistrées";
pub const GUI_SIDE_OPEN: &str = "Ouvrir…";
pub const GUI_SIDE_SAVE: &str = "Enregistrer…";
pub const GUI_SIDE_COMPARE: &str = "Comparer…";
pub const GUI_SIDE_OPEN_HINT: &str = "Rouvrir une analyse enregistrée (fichier .scandisk)";
pub const GUI_SIDE_SAVE_HINT: &str =
    "Enregistrer cette analyse pour la rouvrir ou la comparer plus tard";
pub const GUI_SIDE_COMPARE_HINT: &str =
    "Comparer cette analyse à une analyse enregistrée (onglet « Évolution »)";
pub const GUI_SIDE_OF: &str = "sur";
pub const GUI_TB_REPORT: &str = "Créer le rapport";
pub const GUI_TB_SETTINGS: &str = "Réglages";
pub const GUI_TB_RING_HINT: &str = "Afficher ou masquer l'anneau de répartition, à droite";
pub const GUI_TB_SIZE_MAP_HINT: &str = "Afficher ou masquer la carte des tailles, en bas";
pub const GUI_TB_ZOOM: &str = "Zoom";
pub const GUI_SUM_USED_OF: &str = "utilisés sur";
pub const GUI_SUM_DISK: &str = "Disque";
pub const GUI_SUM_SHARE: &str = "Partage réseau";
pub const GUI_SUM_FREE_ON_SERVER: &str = "libres sur le serveur";
pub const GUI_SUM_ALLOCATED_HINT: &str = "Taille allouée sur le disque :";
pub const GUI_SUM_FILES_LOWER: &str = "fichiers";
pub const GUI_SUM_DIRS_LOWER: &str = "dossiers";
pub const GUI_SUM_ERROR_ONE: &str = "élément inaccessible";
pub const GUI_SUM_ERROR_MANY: &str = "éléments inaccessibles";
pub const GUI_SUM_UNSCANNED: &str = "Non analysé (inaccessible ou hors de l'analyse)";
pub const GUI_SUM_REST_OF_DISK: &str = "Reste du disque";
pub const GUI_SUM_FREE_LEGEND: &str = "Libre";
pub const GUI_REPORT_CLIENT: &str = "Client";
pub const GUI_REPORT_CLIENT_HINT: &str = "Nom du client (facultatif)";
pub const GUI_REPORT_COMPUTER: &str = "Ordinateur";
pub const GUI_REPORT_COMPUTER_NOTE: &str = "Repris du nom du PC et de la session de l'analyse";
pub const GUI_REPORT_FORMAT: &str = "Format";
pub const GUI_REPORT_GENERATE: &str = "Générer le rapport…";
pub const GUI_REPORT_EXPORT_DATA: &str = "Exporter les données…";
pub const GUI_REPORT_SAVED_IN: &str = "Dernier enregistrement dans";
pub const GUI_REPORT_RECENT: &str = "Rapports récents";
pub const GUI_REPORT_RECENT_EMPTY: &str =
    "Aucun rapport pour l'instant : chaque rapport produit s'affiche ici avec son emplacement.";
pub const GUI_REPORT_COL_NAME: &str = "Fichier";
pub const GUI_REPORT_COL_FOLDER: &str = "Dossier";
pub const GUI_REPORT_COL_DATE: &str = "Créé";
pub const GUI_REPORT_OPEN_HINT: &str = "Ouvrir avec l'application par défaut";
pub const GUI_REPORT_PREVIEW_EMPTY: &str = "L'aperçu du rapport s'affiche après une analyse.";
pub const GUI_REPORT_PREVIEW_WAIT: &str = "L'aperçu s'affiche à la fin de l'analyse.";
pub const GUI_REPORT_PREVIEW_CSV: &str =
    "Tableau pour Excel : une ligne par élément, sur les niveaux de sous-dossiers choisis.";
pub const GUI_REPORT_PREVIEW_JSON: &str =
    "Données structurées : l'arborescence sur les niveaux choisis, avec le poste et la date.";
pub const GUI_REPORT_PREVIEW_FOLDERS: &str = "Dossiers principaux";
pub const GUI_REPORT_PREVIEW_TYPES: &str = "Types";
pub const GUI_REPORT_PREVIEW_DUPLICATES: &str = "Doublons";
pub const GUI_REPORT_PREVIEW_NO_DUPLICATES: &str =
    "Recherche non lancée : section absente du rapport";
pub const GUI_REPORT_ANALYSED: &str = "analysés";
pub const GUI_REPORT_PREVIEW_ERRORS: &str = "listés à la fin du rapport";
pub const GUI_EXPORT_SCOPE_ALL: &str = "Toute l'analyse";
pub const GUI_EXPORT_SCOPE_SELECTION: &str = "Dossier sélectionné";
pub const GUI_EXPORT_SCOPE_HINT: &str =
    "N'exporter que ce dossier et tout son contenu (clic droit sur un dossier : même chose)";

pub const GUI_EXPORT_WITH_FILES: &str = "Avec les fichiers";
pub const GUI_EXPORT_LEVELS: &str = "Sous-dossiers";
pub const GUI_EXPORT_LEVELS_HINT: &str = "Jusqu'où descendre dans l'arborescence exportée (PDF, HTML, CSV, JSON). « 1 niveau » : pour C:\\Users, la liste des comptes sans leur contenu.";
pub const GUI_EXPORT_LEVELS_TOP: &str = "Les plus volumineux";
pub const GUI_EXPORT_LEVELS_ALL: &str = "Tous les niveaux";
pub const GUI_EXPORT_LEVEL_ONE: &str = "1 niveau";
pub const GUI_EXPORT_LEVELS_N: &str = "niveaux";
pub const CLI_ARG_TREE_DEPTH: &str =
    "Avec --full-tree : nombre de niveaux de sous-dossiers (1 = sous-dossiers directs)";

// Santé du disque (SMART, D10).
pub const HEALTH_TITLE: &str = "Santé du disque";
pub const HEALTH_GOOD: &str = "bonne";
pub const HEALTH_WATCH: &str = "à surveiller";
pub const HEALTH_FAILING: &str = "mauvaise";
pub const HEALTH_UNAVAILABLE: &str = "non disponible";
pub const HEALTH_WEAR: &str = "usure";
pub const HEALTH_HOURS: &str = "h de fonctionnement";
pub const HEALTH_BAD_SECTOR: &str = "secteur défectueux";
pub const HEALTH_BAD_SECTORS: &str = "secteurs défectueux";
pub const HEALTH_WATCH_HINT: &str =
    "Secteurs défectueux ou SSD très usé : sauvegarder les données et suivre l'évolution.";
pub const HEALTH_FAILING_HINT: &str =
    "Le disque annonce lui-même une défaillance : sauvegarder tout de suite et le remplacer.";
pub const HEALTH_NEEDS_ADMIN_WINDOWS: &str = "lancer ScanDisk en administrateur pour la lire";
pub const HEALTH_NEEDS_ROOT: &str = "smartctl demande les droits root (sudo smartctl -a)";
pub const HEALTH_TOOL_MISSING: &str = "installer smartmontools (smartctl) pour la lire";
pub const HEALTH_ASLEEP: &str = "disque en veille, non réveillé pour la lire";
pub const HEALTH_UNSUPPORTED: &str =
    "le disque ne la donne pas (clé ou boîtier USB, disque virtuel)";
pub const HEALTH_NO_ANSWER: &str = "le disque n'a pas répondu en 10 s (smartctl arrêté)";
pub const HEALTH_NOT_A_DISK: &str =
    "pas de disque physique derrière ce dossier (partage réseau, système de fichiers virtuel)";
pub const CLI_ARG_HEALTH: &str = "Afficher la santé du disque qui contient le dossier (SMART : usure, heures, secteurs défectueux)";
