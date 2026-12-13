//! Toutes les chaînes affichées à l'utilisateur, regroupées pour une traduction future.
//!
//! Les identifiants techniques non traduits (clés JSON, indicateurs JSON) restent dans
//! les modules qui les produisent.

pub use crate::lang::{Tr, TrList};

// --- Unités -----------------------------------------------------------------------

pub static UNITS_BINARY: TrList = TrList::fr(&["o", "Kio", "Mio", "Gio", "Tio", "Pio", "Eio"]);
pub static UNITS_DECIMAL: TrList = TrList::fr(&["o", "Ko", "Mo", "Go", "To", "Po", "Eo"]);

// --- Erreurs du moteur ---------------------------------------------------------------

pub static ERR_ROOT_UNREADABLE: Tr = Tr::fr("Impossible de lire");
pub static ERR_NOT_A_DIRECTORY: Tr = Tr::fr("n'est pas un dossier");
pub static ERR_THREAD: Tr = Tr::fr("Impossible de démarrer le thread de scan");
pub static SMB_INCOMPLETE: Tr =
    Tr::fr("adresse incomplète ou invalide : il faut smb://serveur/partage[/dossier], sans « .. »");
pub static SMB_NOT_OPEN: Tr = Tr::fr(
    "partage non ouvert. Ouvrez-le d'abord dans le gestionnaire de fichiers (Dolphin, Fichiers, Nemo…), puis relancez ScanDisk.",
);

// --- Types et indicateurs d'éléments -------------------------------------------------

pub static KIND_DIR: Tr = Tr::fr("Dossier");
pub static KIND_FILE: Tr = Tr::fr("Fichier");
pub static KIND_LINK: Tr = Tr::fr("Lien");

pub static FLAG_LINK: Tr = Tr::fr("lien");
pub static FLAG_ERROR: Tr = Tr::fr("erreur d'accès");
pub static FLAG_MOUNT_POINT: Tr = Tr::fr("point de montage");
pub static FLAG_HARDLINK_DUP: Tr = Tr::fr("lien dur déjà compté");
pub static FLAG_CLOUD: Tr = Tr::fr("en ligne uniquement");
pub static FLAG_SKIPPED: Tr = Tr::fr("ignoré");

// --- Fichiers et dossiers système expliqués --------------------------------------------

pub static EXPLAIN_PAGEFILE: Tr = Tr::fr(
    "Fichier d'échange de Windows (mémoire virtuelle). Ne pas le supprimer : sa taille se règle dans Paramètres système avancés › Performances › Mémoire virtuelle.",
);
pub static EXPLAIN_SWAPFILE: Tr = Tr::fr(
    "Fichier d'échange des applications du Microsoft Store, géré par Windows avec pagefile.sys. Ne pas le supprimer.",
);
pub static EXPLAIN_HIBERFIL: Tr = Tr::fr(
    "Mise en veille prolongée et démarrage rapide : copie de la mémoire vive. Pour le retirer, « powercfg /hibernate off » dans une invite de commandes en administrateur (le démarrage rapide disparaît aussi).",
);
pub static EXPLAIN_WINSXS: Tr = Tr::fr(
    "Magasin des composants de Windows (mises à jour, réparations). Sa taille est surestimée : beaucoup de fichiers sont des liens durs vers Windows. Ne rien y supprimer à la main ; pour le réduire, Nettoyage de disque › Nettoyer les fichiers système.",
);
pub static EXPLAIN_WINDOWS_OLD: Tr = Tr::fr(
    "Ancienne installation de Windows, gardée après une mise à niveau pour pouvoir revenir en arrière. Se supprime par Nettoyage de disque › Nettoyer les fichiers système › Installations précédentes de Windows.",
);
pub static EXPLAIN_RECYCLE_BIN: Tr = Tr::fr(
    "Corbeille de tous les comptes du PC. Se vide depuis la Corbeille de chaque compte, ou par Nettoyage de disque.",
);
pub static EXPLAIN_SYSTEM_VOLUME: Tr = Tr::fr(
    "Points de restauration et index de Windows. L'accès est refusé même en administrateur, c'est normal. Pour réduire : Protection du système › Configurer › Supprimer, ou Nettoyage de disque › Autres options.",
);

// --- Export CSV ----------------------------------------------------------------------

pub static CSV_HEADERS: TrList = TrList::fr(&[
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
]);

// --- Poste et session de l'analyse ---------------------------------------------------

pub static MACHINE_COMPUTER: Tr = Tr::fr("Ordinateur");
pub static MACHINE_SESSION: Tr = Tr::fr("Session");
/// Client à qui le rapport est remis (en tête des rapports HTML et PDF).
pub static REPORT_CLIENT: Tr = Tr::fr("Client");
pub static MACHINE_UNKNOWN_COMPUTER: Tr = Tr::fr("inconnu");
pub static MACHINE_UNKNOWN_SESSION: Tr = Tr::fr("inconnue");
pub static MACHINE_RUN_AS: Tr = Tr::fr("analyse lancée en tant que");

// --- CLI -----------------------------------------------------------------------------

pub static CLI_ABOUT: Tr = Tr::fr(
    "ScanDisk — analyse de l'occupation disque (taille logique et allouée, \
liens durs comptés une fois, sans suivre les liens ni changer de système de fichiers).",
);
pub static CLI_ARG_PATH: Tr = Tr::fr("Dossier à analyser, ou partage smb://serveur/partage");
pub static CLI_ARG_DEPTH: Tr =
    Tr::fr("Profondeur de l'arborescence affichée (et exportée si précisée)");
pub static CLI_ARG_TOP: Tr = Tr::fr("Nombre de plus gros fichiers à lister (0 = aucun)");
pub static CLI_ARG_JSON: Tr =
    Tr::fr("Exporter l'arbre en JSON dans ce fichier (« - » = sortie standard)");
pub static CLI_ARG_CSV: Tr =
    Tr::fr("Exporter l'arbre en CSV dans ce fichier (« - » = sortie standard)");
pub static CLI_ARG_ONE_FS: Tr =
    Tr::fr("Rester sur le même système de fichiers (comportement par défaut)");
pub static CLI_ARG_CROSS: Tr =
    Tr::fr("Traverser les points de montage (hors montages réseau et /proc, /sys, /dev, /run)");
pub static CLI_ARG_FOLLOW: Tr =
    Tr::fr("Suivre les liens symboliques et jonctions (avec protection anti-boucle)");
pub static CLI_ARG_DECIMAL: Tr =
    Tr::fr("Unités décimales (Ko, Mo, Go) au lieu de binaires (Kio, Mio, Gio)");
pub static CLI_ARG_ALLOCATED: Tr =
    Tr::fr("Trier selon la taille allouée plutôt que la taille logique");
pub static CLI_ARG_THREADS: Tr = Tr::fr("Nombre de threads (0 = nombre de cœurs)");
pub static CLI_ARG_ERRORS: Tr = Tr::fr("Lister les éléments inaccessibles");
pub static CLI_ARG_QUIET: Tr = Tr::fr("Ne pas afficher la progression");

pub static CLI_HEADER_SIZE: Tr = Tr::fr("Taille");
pub static CLI_HEADER_ALLOCATED: Tr = Tr::fr("Allouée");
pub static CLI_HEADER_ONLINE: Tr = Tr::fr("En ligne");
pub static CLI_HEADER_PERCENT: Tr = Tr::fr("% parent");
pub static CLI_HEADER_FILES: Tr = Tr::fr("Fichiers");
pub static CLI_HEADER_DIRS: Tr = Tr::fr("Dossiers");
pub static CLI_HEADER_NAME: Tr = Tr::fr("Nom");

pub static CLI_ERROR: Tr = Tr::fr("Erreur :");
pub static CLI_IO_NOT_FOUND: Tr = Tr::fr("introuvable");
pub static CLI_IO_DENIED: Tr = Tr::fr("accès refusé");
pub static CLI_IO_EXISTS: Tr = Tr::fr("existe déjà");
pub static CLI_IO_READ_ONLY: Tr = Tr::fr("support en lecture seule");
pub static CLI_IO_FULL: Tr = Tr::fr("plus de place sur le support");
pub static CLI_SUMMARY_ROOT: Tr = Tr::fr("Dossier");
pub static CLI_SUMMARY_SIZE: Tr = Tr::fr("Taille");
pub static CLI_SUMMARY_ALLOCATED: Tr = Tr::fr("Allouée");
pub static CLI_SUMMARY_ONLINE: Tr = Tr::fr("En ligne");
pub static CLI_ONLINE_HINT: Tr = Tr::fr(
    "(fichiers en ligne uniquement, OneDrive… : comptés dans la taille, mais pas sur le disque)",
);
pub static CLI_SUMMARY_CONTENT: Tr = Tr::fr("Contenu");
pub static CLI_SUMMARY_DURATION: Tr = Tr::fr("Durée");
pub static CLI_SUMMARY_ERRORS: Tr = Tr::fr("Erreurs d'accès");
pub static CLI_FILES: Tr = Tr::fr("fichiers");
pub static CLI_DIRS: Tr = Tr::fr("dossiers");
pub static CLI_ITEMS_PER_SEC: Tr = Tr::fr("éléments/s");
pub static CLI_CANCELLED: Tr = Tr::fr("Scan interrompu : résultats partiels.");
pub static CLI_TOP_TITLE: Tr = Tr::fr("Plus gros fichiers");
pub static CLI_ERRORS_TITLE: Tr = Tr::fr("Éléments inaccessibles");
pub static CLI_ERRORS_HINT: Tr = Tr::fr("(relancer avec --show-errors pour les lister)");
pub static CLI_EXPORT_DONE: Tr = Tr::fr("Export écrit dans");
pub static CLI_EXPORT_FAILED: Tr = Tr::fr("Échec de l'export vers");
pub static CLI_PROGRESS_ITEMS: Tr = Tr::fr("éléments");

// --- Interface graphique ------------------------------------------------------------

pub static GUI_APP_TITLE: Tr = Tr::fr("ScanDisk");
pub static GUI_PICK_FOLDER: Tr = Tr::fr("Analyser un dossier…");
pub static GUI_PICK_TITLE: Tr = Tr::fr("Choisir le dossier à analyser");
pub static GUI_DRIVES: Tr = Tr::fr("Lecteurs");
pub static GUI_RESCAN_ALL: Tr = Tr::fr("Réanalyser");
pub static GUI_CANCEL: Tr = Tr::fr("Annuler");
pub static GUI_MENU_OPTIONS: Tr = Tr::fr("Options");
pub static GUI_OPT_FOLLOW: Tr = Tr::fr("Suivre les liens symboliques et jonctions");
pub static GUI_OPT_CROSS: Tr = Tr::fr("Traverser les points de montage");
pub static GUI_OPT_SCAN_NOTE: Tr = Tr::fr("(appliqué à la prochaine analyse)");
pub static GUI_OPT_BINARY: Tr = Tr::fr("Unités binaires (Kio, Mio, Gio)");
pub static GUI_OPT_DECIMAL: Tr = Tr::fr("Unités décimales (Ko, Mo, Go)");
pub static GUI_OPT_BASIS_LOGICAL: Tr = Tr::fr("Pourcentages selon la taille");
pub static GUI_OPT_BASIS_ALLOCATED: Tr = Tr::fr("Pourcentages selon la taille allouée");

pub static GUI_HOME_TITLE: Tr = Tr::fr("Choisissez un lecteur ou un dossier à analyser :");
pub static GUI_HOME_REFRESH: Tr = Tr::fr("Actualiser");
pub static GUI_HOME_LOADING: Tr = Tr::fr("Recherche des lecteurs…");
pub static GUI_HOME_NONE: Tr = Tr::fr("Aucun lecteur trouvé : utilisez « Analyser un dossier ».");
pub static GUI_VOLUME_FREE_OF: Tr = Tr::fr("libres sur");
pub static GUI_VOLUME_UNKNOWN: Tr = Tr::fr("espace inconnu");
pub static GUI_KIND_FIXED: Tr = Tr::fr("Disque");
pub static GUI_KIND_REMOVABLE: Tr = Tr::fr("Amovible");
pub static GUI_KIND_NETWORK: Tr = Tr::fr("Réseau");
pub static GUI_KIND_OPTICAL: Tr = Tr::fr("Optique");
pub static GUI_KIND_OTHER: Tr = Tr::fr("Autre");

pub static GUI_COL_NAME: Tr = Tr::fr("Nom");
pub static GUI_COL_SIZE: Tr = Tr::fr("Taille");
pub static GUI_COL_ALLOCATED: Tr = Tr::fr("Allouée");
pub static GUI_COL_ONLINE: Tr = Tr::fr("En ligne");
pub static GUI_COL_PERCENT: Tr = Tr::fr("% du parent");
pub static GUI_COL_FILES: Tr = Tr::fr("Fichiers");
pub static GUI_COL_DIRS: Tr = Tr::fr("Dossiers");
pub static GUI_COL_MODIFIED: Tr = Tr::fr("Dernière modif.");

pub static GUI_STATUS_SCANNING: Tr = Tr::fr("Analyse en cours");
pub static GUI_STATUS_RESCANNING: Tr = Tr::fr("Réanalyse de");
pub static GUI_STATUS_DONE: Tr = Tr::fr("Analyse terminée en");
pub static GUI_STATUS_CANCELLED: Tr = Tr::fr("Analyse interrompue après");
pub static GUI_STATUS_ITEMS: Tr = Tr::fr("éléments");
pub static GUI_STATUS_PER_SEC: Tr = Tr::fr("él./s");
pub static GUI_STATUS_ERRORS: Tr = Tr::fr("erreurs d'accès");

pub static GUI_MENU_REVEAL: Tr = Tr::fr("Afficher dans le gestionnaire de fichiers");
pub static GUI_MENU_COPY: Tr = Tr::fr("Copier le chemin");
pub static GUI_MENU_RESCAN: Tr = Tr::fr("Rescanner ce dossier");
pub static GUI_MENU_TRASH: Tr = Tr::fr("Envoyer à la corbeille…");

pub static GUI_TRASH_TITLE: Tr = Tr::fr("Envoyer à la corbeille ?");
pub static GUI_TRASH_DIR_NOTE: Tr = Tr::fr(
    "Le dossier et tout son contenu seront déplacés dans la corbeille (rien n'est supprimé définitivement).",
);
pub static GUI_TRASH_FILE_NOTE: Tr =
    Tr::fr("Le fichier sera déplacé dans la corbeille (rien n'est supprimé définitivement).");
pub static GUI_TRASH_CONFIRM: Tr = Tr::fr("Envoyer à la corbeille");
pub static GUI_TRASH_CANCEL: Tr = Tr::fr("Annuler");
pub static GUI_TRASH_DONE: Tr = Tr::fr("Envoyé à la corbeille :");
pub static GUI_TRASH_FAILED: Tr = Tr::fr("Impossible d'envoyer à la corbeille");
pub static GUI_TRASH_UNDER_LINK: Tr = Tr::fr(
    "affiché à travers un lien suivi, il se trouve ailleurs sur le disque : le mettre à la corbeille depuis son vrai dossier",
);
pub static GUI_TRASH_CHANGED: Tr = Tr::fr(
    "il a changé depuis l'analyse (dossier remplacé par un lien, élément modifié, déplacé ou supprimé) : relancer l'analyse avant de le mettre à la corbeille",
);
pub static GUI_REVEAL_FAILED: Tr = Tr::fr("Impossible d'ouvrir le gestionnaire de fichiers");
pub static GUI_COPIED: Tr = Tr::fr("Chemin copié :");
pub static GUI_SCAN_FAILED: Tr = Tr::fr("Impossible d'analyser");
pub static GUI_RESCAN_DONE: Tr = Tr::fr("Dossier réanalysé :");
pub static GUI_RESCAN_FAILED: Tr = Tr::fr("Réanalyse impossible (arbre trop grand)");
pub static GUI_DISMISS: Tr = Tr::fr("Fermer");

// --- Types de fichiers ----------------------------------------------------------------

pub static CAT_VIDEO: Tr = Tr::fr("Vidéos");
pub static CAT_IMAGE: Tr = Tr::fr("Images et photos");
pub static CAT_AUDIO: Tr = Tr::fr("Musique et audio");
pub static CAT_ARCHIVE: Tr = Tr::fr("Archives et fichiers compressés");
pub static CAT_MAIL: Tr = Tr::fr("Messagerie (Outlook, Thunderbird…)");
pub static CAT_DOCUMENT: Tr = Tr::fr("Documents");
pub static CAT_DISK_IMAGE: Tr = Tr::fr("Images disque et machines virtuelles");
pub static CAT_PROGRAM: Tr = Tr::fr("Programmes et installateurs");
pub static CAT_DATABASE: Tr = Tr::fr("Bases de données");
pub static CAT_BACKUP: Tr = Tr::fr("Sauvegardes");
pub static CAT_TEMPORARY: Tr = Tr::fr("Temporaires, caches et journaux");
pub static CAT_GAMES: Tr = Tr::fr("Jeux");
pub static CAT_DEVELOPMENT: Tr = Tr::fr("Développement (code, compilation)");
pub static CAT_FONT: Tr = Tr::fr("Polices de caractères");
pub static CAT_APP_DATA: Tr = Tr::fr("Données d'applications");
pub static CAT_SYSTEM: Tr = Tr::fr("Système (Windows, mémoire virtuelle)");
pub static CAT_TRASH: Tr = Tr::fr("Corbeille");
pub static CAT_OTHER: Tr = Tr::fr("Autres");
pub static NO_EXTENSION: Tr = Tr::fr("(sans extension)");
pub static CLI_ARG_TYPES: Tr =
    Tr::fr("Afficher la répartition par type de fichiers (catégories et extensions)");
pub static CLI_TYPES_TITLE: Tr = Tr::fr("Répartition par type de fichiers");
pub static GUI_TYPES_SCOPE: Tr = Tr::fr("Dans :");
pub static GUI_TYPES_WHOLE: Tr = Tr::fr("Toute l'analyse");
pub static GUI_TYPES_WAIT: Tr =
    Tr::fr("La répartition par type sera calculée à la fin de l'analyse.");
pub static GUI_TYPES_PICK: Tr =
    Tr::fr("Sélectionnez une catégorie ou une extension pour voir ses plus gros fichiers.");
pub static GUI_TYPES_FILES_TITLE: Tr = Tr::fr("Plus gros fichiers");
pub static GUI_TYPES_SEARCH: Tr = Tr::fr("Rechercher un type ou une extension");
pub static GUI_TYPES_SPREAD: Tr = Tr::fr("répartis en");
pub static GUI_TYPES_COUNT: Tr = Tr::fr("types");
pub static GUI_TYPES_EMPTY: Tr = Tr::fr("Aucun fichier");
pub static GUI_TYPES_NONE: Tr = Tr::fr("Aucun fichier à classer par type");
pub static GUI_COL_TYPE: Tr = Tr::fr("Type");
pub static GUI_COL_PATH: Tr = Tr::fr("Emplacement");
pub static GUI_MENU_SHOW_IN_TREE: Tr = Tr::fr("Afficher dans l'arborescence");
pub static GUI_MENU_TYPES_OF: Tr = Tr::fr("Types de fichiers de ce dossier");
pub static GUI_COL_SHARE: Tr = Tr::fr("% du total");
pub static GUI_OPT_THEME_SYSTEM: Tr = Tr::fr("Thème du système");
pub static GUI_OPT_THEME_LIGHT: Tr = Tr::fr("Thème clair");
pub static GUI_OPT_THEME_DARK: Tr = Tr::fr("Thème sombre");
pub static GUI_HOME_SUBTITLE: Tr = Tr::fr("Analyse de l'occupation disque");
pub static GUI_VOLUME_USED: Tr = Tr::fr("utilisés");
pub static GUI_SUM_SIZE: Tr = Tr::fr("Taille");
pub static GUI_SUM_ALLOCATED: Tr = Tr::fr("Allouée sur le disque");
pub static GUI_SUM_FILES: Tr = Tr::fr("Fichiers");
pub static GUI_SUM_DIRS: Tr = Tr::fr("Dossiers");
pub static GUI_SUM_ERRORS: Tr = Tr::fr("Erreurs d'accès");
pub static GUI_SUM_SCANNING: Tr = Tr::fr("analyse en cours…");
pub static GUI_ERRORS_TOOLTIP: Tr = Tr::fr("Éléments inaccessibles (droits insuffisants) :");
pub static GUI_ERRORS_MORE: Tr = Tr::fr("autres");
pub static GUI_TYPES_SHARE_TOOLTIP: Tr = Tr::fr("du total");
pub static GUI_VOLUME_ALSO: Tr = Tr::fr("Aussi :");
pub static GUI_ZOOM_IN: Tr = Tr::fr("Agrandir le texte (Ctrl + molette vers le haut, ou Ctrl +)");
pub static GUI_ZOOM_OUT: Tr = Tr::fr("Réduire le texte (Ctrl + molette vers le bas, ou Ctrl −)");
pub static GUI_ZOOM_RESET: Tr = Tr::fr("Taille normale (Ctrl 0)");

// --- Carte des tailles (treemap) ------------------------------------------------------

pub static GUI_TREEMAP_TOGGLE: Tr = Tr::fr("Carte des tailles");
pub static GUI_TREEMAP_HINT: Tr =
    Tr::fr("Clic : sélectionner · Double-clic : entrer dans le dossier · Clic droit : actions");
pub static GUI_TREEMAP_ZOOM: Tr = Tr::fr("Entrer dans ce dossier");
pub static GUI_TREEMAP_LEGEND: Tr = Tr::fr("Couleur selon le type :");
pub static GUI_TREEMAP_HIGHLIGHT_HINT: Tr =
    Tr::fr("Clic : mettre ce type en évidence dans la carte (nouveau clic : tout afficher)");
pub static GUI_MODIFIED_ON: Tr = Tr::fr("Modifié le");
pub static GUI_BADGE_OLD_WINDOWS: Tr = Tr::fr("ancienne installation");
pub static GUI_DATE_TODAY: Tr = Tr::fr("aujourd'hui");
pub static GUI_DATE_YESTERDAY: Tr = Tr::fr("hier");
pub static GUI_DATE_AGO: Tr = Tr::fr("il y a");
pub static GUI_DATE_DAYS: Tr = Tr::fr("j");
pub static GUI_DATE_WEEKS: Tr = Tr::fr("sem.");
pub static GUI_DATE_MONTHS: Tr = Tr::fr("mois");
pub static GUI_MONTHS_SHORT: TrList = TrList::fr(&[
    "janv.", "févr.", "mars", "avr.", "mai", "juin", "juil.", "août", "sept.", "oct.", "nov.",
    "déc.",
]);
pub static GUI_TREEMAP_OF_VIEW: Tr = Tr::fr("de la vue");
pub static GUI_TREEMAP_WAIT: Tr = Tr::fr("La carte s'affichera à la fin de l'analyse.");

// --- Diagramme circulaire et disque ---------------------------------------------------

pub static GUI_CHART_TOGGLE: Tr = Tr::fr("Diagramme");
pub static GUI_CHART_LOGICAL: Tr = Tr::fr("(taille)");
pub static GUI_CHART_ALLOCATED: Tr = Tr::fr("(taille allouée)");
pub static GUI_CHART_SHOW_FREE: Tr = Tr::fr("Tout le disque");
pub static GUI_CHART_UNSCANNED: Tr = Tr::fr("Non analysé");
pub static GUI_CHART_UNSCANNED_HINT: Tr = Tr::fr(
    "Espace occupé que l'analyse n'a pas parcouru : autres points de montage\nou sous-volumes, dossiers inaccessibles, fichiers système du disque.",
);
pub static GUI_CHART_FREE: Tr = Tr::fr("Espace libre");
pub static GUI_CHART_OTHERS: Tr = Tr::fr("Autres");
pub static GUI_CHART_ITEMS: Tr = Tr::fr("éléments");
pub static GUI_CHART_FILES: Tr = Tr::fr("fichiers");
pub static GUI_CHART_PARENT: Tr = Tr::fr("Dossier parent");
pub static GUI_CHART_PARENT_HINT: Tr = Tr::fr("Remonter au dossier parent");
pub static GUI_CHART_HINT: Tr = Tr::fr("Clic : détailler ce dossier · Clic droit : actions");
/// États vides communs à plusieurs écrans.
pub static GUI_EMPTY_NOTHING: Tr = Tr::fr("Rien à afficher");
pub static GUI_EMPTY_NOTHING_DETAIL: Tr =
    Tr::fr("Ce dossier ne contient aucun fichier de taille non nulle.");
pub static GUI_EMPTY_SCANNING: Tr = Tr::fr("Analyse en cours");
pub static GUI_CHART_MODE_FOLDERS: Tr = Tr::fr("Dossiers");
pub static GUI_CHART_MODE_TYPES: Tr = Tr::fr("Types");
pub static GUI_CHART_OTHER_TYPES: Tr = Tr::fr("Autres types");
pub static GUI_CHART_TYPES_WORD: Tr = Tr::fr("types");
pub static GUI_CHART_TYPES_WAIT: Tr =
    Tr::fr("La répartition par type s'affichera à la fin de l'analyse.");
pub static GUI_CHART_TYPE_HINT: Tr = Tr::fr("Clic : détail par extension dans l'onglet Types");
pub static GUI_DISK_USED: Tr = Tr::fr("utilisés");
pub static GUI_DISK_FREE: Tr = Tr::fr("libres");
pub static GUI_DISK_TOTAL: Tr = Tr::fr("au total");
pub static GUI_DISK_CONTAINING: Tr = Tr::fr("(disque contenant le dossier analysé)");

// --- Âge des fichiers et recherche -----------------------------------------------------

pub static AGE_LESS_MONTH: Tr = Tr::fr("Moins d'un mois");
pub static AGE_1_6_MONTHS: Tr = Tr::fr("1 à 6 mois");
pub static AGE_6_12_MONTHS: Tr = Tr::fr("6 à 12 mois");
pub static AGE_1_3_YEARS: Tr = Tr::fr("1 à 3 ans");
pub static AGE_MORE_3_YEARS: Tr = Tr::fr("Plus de 3 ans");
pub static AGE_UNKNOWN: Tr = Tr::fr("Date inconnue");
pub static CLI_ARG_AGES: Tr = Tr::fr("Afficher la répartition par âge de dernière modification");
pub static CLI_ARG_COPY_ISSUES: Tr = Tr::fr(
    "Lister les problèmes de copie avant une migration : chemins de plus de 259 caractères, fichiers de plus de 4 Gio (FAT32), noms refusés par OneDrive, éléments illisibles",
);
pub static CLI_COPY_TITLE: Tr = Tr::fr("Problèmes de copie");
pub static CLI_ARG_COPY_TIME: Tr = Tr::fr(
    "Estimer la durée de copie du dossier analysé : clé USB 3 et réseau 1 Gbit/s (100 Mo/s, plus un temps fixe par fichier)",
);
pub static CLI_COPY_TIME_TITLE: Tr = Tr::fr("Durée de copie estimée");
pub static CLI_ARG_CLEANUP: Tr = Tr::fr(
    "Chiffrer ce qui peut libérer de la place, des pistes à vérifier : fichiers temporaires, caches, corbeille, Windows.old, fichiers de Windows Update…",
);
pub static CLI_CLEANUP_TITLE: Tr = Tr::fr("Ce qui peut partir");
pub static CLI_ARG_VERIFY_COPY: Tr = Tr::fr(
    "Vérifier une copie du dossier analysé : éléments absents, en plus, de taille ou de date différente. Code de sortie 2 si la copie est incomplète",
);
pub static CLI_ARG_VERIFY_CONTENT: Tr = Tr::fr(
    "Avec --verify-copy : relire aussi le contenu des fichiers de même taille et de même date (plus lent)",
);
pub static CLI_VERIFY_TITLE: Tr = Tr::fr("Vérification de la copie");
pub static CLI_VERIFY_FAILED: Tr = Tr::fr("Impossible d'analyser la copie");
pub static CLI_COPY_NONE: Tr = Tr::fr("aucun");
pub static CLI_COPY_MORE: Tr = Tr::fr("autres");
pub static CLI_ARG_PATTERN: Tr = Tr::fr(
    "Ne lister (--top) que les fichiers dont le nom correspond : *.log, IMG_????.jpg, *.pst;*.ost…",
);
pub static CLI_ARG_MIN_SIZE: Tr =
    Tr::fr("Ne lister (--top) que les fichiers d'au moins cette taille : 100M, 2G, 500Ko…");
pub static CLI_ARG_OLDER: Tr =
    Tr::fr("Ne lister (--top) que les fichiers non modifiés depuis au moins N jours");
pub static CLI_ARG_NEWER: Tr =
    Tr::fr("Ne lister (--top) que les fichiers modifiés depuis moins de N jours");
pub static CLI_AGES_TITLE: Tr = Tr::fr("Répartition par âge de dernière modification");
pub static CLI_FILTER_MATCHES: Tr = Tr::fr("fichiers correspondent au filtre, pour");
pub static CLI_ERR_SIZE: Tr = Tr::fr("taille invalide (exemples : 100M, 2G, 500Ko)");
pub static GUI_COL_AGE: Tr = Tr::fr("Dernière modification");
pub static GUI_AGES_WAIT: Tr =
    Tr::fr("La répartition par âge sera calculée à la fin de l'analyse.");
pub static GUI_AGES_PICK: Tr =
    Tr::fr("Sélectionnez une tranche d'âge pour voir ses plus gros fichiers.");
pub static GUI_SEARCH_WAIT: Tr = Tr::fr("La recherche sera disponible à la fin de l'analyse.");
pub static GUI_SEARCH_NONE: Tr = Tr::fr("Aucun fichier ne correspond");
pub static GUI_SEARCH_NONE_DETAIL: Tr = Tr::fr("Élargissez les critères, ou effacez les filtres.");
pub static GUI_AGES_NONE: Tr = Tr::fr("Aucun fichier à dater");
pub static GUI_SEARCH_NAME: Tr = Tr::fr("Nom :");
pub static GUI_SEARCH_NAME_HINT: Tr = Tr::fr("*.log ; *.pst ; rapport…");
pub static GUI_SEARCH_NAME_TIP: Tr = Tr::fr(
    "* = n'importe quelle suite, ? = un caractère, plusieurs motifs séparés par ; — sans joker, le texte est cherché n'importe où dans le nom. Majuscules ignorées.",
);
pub static GUI_SEARCH_MIN_SIZE: Tr = Tr::fr("Taille min. :");
pub static GUI_SEARCH_MIN_HINT: Tr = Tr::fr("ex. 100 Mio");
pub static GUI_SEARCH_SIZE_INVALID: Tr = Tr::fr("Taille invalide (exemples : 100 Mio, 2G, 500 Ko)");
pub static GUI_SEARCH_DATE: Tr = Tr::fr("Modifié :");
pub static GUI_SEARCH_TYPE: Tr = Tr::fr("Type :");
pub static GUI_SEARCH_ALL_TYPES: Tr = Tr::fr("Tous les types");
pub static GUI_SEARCH_CLEAR: Tr = Tr::fr("Effacer les filtres");
pub static GUI_SEARCH_RESULT: Tr = Tr::fr("fichiers correspondent");
pub static GUI_SEARCH_OF_TOTAL: Tr = Tr::fr("de l'analyse");
pub static GUI_SEARCH_SHOWN: Tr = Tr::fr("plus gros affichés");
pub static GUI_DATE_ANY: Tr = Tr::fr("N'importe quand");
pub static GUI_DATE_NEWER_MONTH: Tr = Tr::fr("Il y a moins d'un mois");
pub static GUI_DATE_NEWER_6M: Tr = Tr::fr("Il y a moins de 6 mois");
pub static GUI_DATE_OLDER_6M: Tr = Tr::fr("Il y a plus de 6 mois");
pub static GUI_DATE_OLDER_1Y: Tr = Tr::fr("Il y a plus d'un an");
pub static GUI_DATE_OLDER_3Y: Tr = Tr::fr("Il y a plus de 3 ans");

// --- Doublons --------------------------------------------------------------------------

pub static DUP_STAGE_PARTIAL: Tr = Tr::fr("Lecture du début des fichiers de même taille");
pub static DUP_STAGE_FULL: Tr = Tr::fr("Comparaison complète des candidats");
pub static DUP_STAGE_DONE: Tr = Tr::fr("Terminé");
pub static CLI_ARG_DUPLICATES: Tr =
    Tr::fr("Chercher les fichiers en double (taille minimale : --min-size, 1 Mio par défaut)");
pub static CLI_DUP_TITLE: Tr = Tr::fr("Fichiers en double");
pub static CLI_DUP_GROUPS: Tr = Tr::fr("groupes");
pub static CLI_DUP_RECOVERABLE: Tr = Tr::fr("récupérables");
pub static CLI_DUP_READ: Tr = Tr::fr("fichiers lus au début");
pub static CLI_DUP_READ_FULL: Tr = Tr::fr("en entier");
pub static CLI_DUP_SKIPPED: Tr = Tr::fr("ignorés (illisibles ou modifiés depuis le scan)");
pub static CLI_DUP_COPIES: Tr = Tr::fr("exemplaires de");
pub static CLI_DUP_MORE: Tr = Tr::fr("autres groupes (augmenter --top pour les voir)");
pub static GUI_DUP_INTRO: Tr = Tr::fr(
    "Les fichiers de même taille sont comparés sur leurs 64 premiers Kio, puis en entier s'ils coïncident encore (empreinte BLAKE3). Lecture seule : rien n'est modifié.",
);
pub static GUI_DUP_NOTE: Tr = Tr::fr(
    "Ignorés : fichiers vides, liens durs (déjà un seul fichier), liens symboliques et fichiers « en ligne uniquement » (OneDrive…), pour ne pas les télécharger.",
);
pub static GUI_DUP_MIN: Tr = Tr::fr("Taille minimale :");
pub static GUI_DUP_START: Tr = Tr::fr("Chercher les doublons");
pub static GUI_DUP_RESTART: Tr = Tr::fr("Relancer la recherche");
pub static GUI_DUP_STOP: Tr = Tr::fr("Arrêter");
pub static GUI_DUP_WAIT: Tr =
    Tr::fr("La recherche de doublons sera disponible à la fin de l'analyse.");
pub static GUI_DUP_GROUPS: Tr = Tr::fr("groupes de doublons");
pub static GUI_DUP_RECOVERABLE: Tr = Tr::fr("récupérables");
pub static GUI_DUP_NONE: Tr = Tr::fr("Aucun doublon trouvé");
pub static GUI_DUP_NONE_DETAIL: Tr =
    Tr::fr("Aucun fichier d'au moins la taille minimale n'existe en plusieurs exemplaires.");
pub static GUI_DUP_READY: Tr = Tr::fr("Aucune recherche lancée");
pub static GUI_DUP_CANCELLED: Tr = Tr::fr("Recherche interrompue : résultats incomplets.");
pub static GUI_DUP_COPIES: Tr = Tr::fr("exemplaires de");
pub static GUI_DUP_READ: Tr = Tr::fr("fichiers lus au début");
pub static GUI_DUP_READ_FULL: Tr = Tr::fr("en entier");
pub static GUI_DUP_SKIPPED: Tr = Tr::fr("ignorés (illisibles ou modifiés depuis l'analyse)");
pub static GUI_DUP_KEEP: Tr = Tr::fr("À garder");
pub static GUI_DUP_KEEP_HINT: Tr =
    Tr::fr("Le plus ancien exemplaire, sans doute l'original : c'est celui qu'on garde.");
pub static GUI_DUP_TRASH: Tr = Tr::fr("Corbeille");
pub static GUI_DUP_TRASH_HINT: Tr =
    Tr::fr("Envoyer cet exemplaire à la corbeille (avec confirmation)");

// --- Analyses enregistrées et comparaison ------------------------------------------------

pub static SNAP_ERR_IO: Tr = Tr::fr("Lecture impossible");
pub static SNAP_ERR_NOT_SCANDISK: Tr = Tr::fr("Ce fichier n'est pas une analyse ScanDisk.");
pub static SNAP_ERR_VERSION: Tr =
    Tr::fr("Analyse enregistrée par une version incompatible de ScanDisk");
pub static SNAP_ERR_CORRUPT: Tr = Tr::fr("Fichier d'analyse endommagé");
pub static SNAP_ERR_VARINT: Tr = Tr::fr("nombre mal codé");
pub static SNAP_ERR_COUNTER: Tr = Tr::fr("compteur invalide");
pub static SNAP_ERR_NAME: Tr = Tr::fr("nom trop long");
pub static SNAP_ERR_END: Tr = Tr::fr("fin de fichier absente");
pub static SNAP_ERR_LIMIT: Tr = Tr::fr("L’analyse dépasse la limite de chargement.");
pub static SNAP_ERR_MEMORY: Tr = Tr::fr("Mémoire insuffisante pour charger l’analyse.");

// --- Rapport HTML ----------------------------------------------------------------------

pub static REPORT_TITLE: Tr = Tr::fr("Rapport d'occupation disque");
pub static REPORT_SCANNED_ON: Tr = Tr::fr("Analyse du");
pub static REPORT_VOLUME: Tr = Tr::fr("Occupation du disque");
pub static REPORT_USED_OF: Tr = Tr::fr("utilisés sur");
pub static REPORT_FREE: Tr = Tr::fr("libres");
pub static REPORT_FOLDERS: Tr = Tr::fr("Dossiers et fichiers les plus volumineux");
pub static REPORT_TREE: Tr = Tr::fr("Arborescence complète");
pub static REPORT_TREE_WHAT_DIRS: Tr = Tr::fr("Sous-dossiers");
pub static REPORT_TREE_WHAT_FILES: Tr = Tr::fr("Sous-dossiers et fichiers");
pub static REPORT_TREE_ALL_LEVELS: Tr = Tr::fr("à toutes les profondeurs");
pub static REPORT_TREE_ONE_LEVEL: Tr = Tr::fr("directs (un seul niveau)");
pub static REPORT_TREE_ON: Tr = Tr::fr("sur");
pub static REPORT_TREE_LEVELS: Tr = Tr::fr("niveaux");
pub static REPORT_TREE_SORTED: Tr = Tr::fr("triés par taille ; pourcentages du dossier parent.");
pub static REPORT_PAGE: Tr = Tr::fr("Page");
pub static REPORT_TYPES: Tr = Tr::fr("Répartition par type de fichiers");
pub static REPORT_MAIN_EXTENSIONS: Tr = Tr::fr("Principales extensions");
pub static REPORT_AGES: Tr = Tr::fr("Âge des fichiers (dernière modification)");
pub static REPORT_LARGEST: Tr = Tr::fr("Plus gros fichiers");
pub static REPORT_DUPLICATES: Tr = Tr::fr("Fichiers en double");
pub static REPORT_DUP_RECOVERABLE: Tr = Tr::fr("Récupérable (doublons)");
pub static REPORT_DUP_COPIES: Tr = Tr::fr("Exemplaires");
pub static REPORT_ERRORS: Tr = Tr::fr("Éléments inaccessibles");
pub static REPORT_ERRORS_NOTE: Tr = Tr::fr(
    "Ces dossiers n'ont pas pu être lus (droits insuffisants) : leur taille n'est pas comptée.",
);
pub static REPORT_FOOTER: Tr = Tr::fr("Rapport généré par ScanDisk");
pub static REPORT_GENERATED_ON: Tr = Tr::fr("le");
pub static CLI_ARG_SAVE: Tr = Tr::fr(
    "Enregistrer l'analyse dans ce fichier (.scandisk) pour la rouvrir ou la comparer plus tard",
);
pub static CLI_ARG_COMPARE: Tr =
    Tr::fr("Comparer avec une analyse enregistrée (.scandisk) : ce qui a grossi ou diminué");
pub static CLI_ARG_HTML: Tr =
    Tr::fr("Écrire un rapport HTML autonome dans ce fichier (doublons inclus avec --duplicates)");
pub static CLI_ARG_PDF: Tr =
    Tr::fr("Écrire un rapport PDF (A4) dans ce fichier (doublons inclus avec --duplicates)");
pub static CLI_ARG_FULL_TREE: Tr = Tr::fr(
    "Rapports HTML et PDF : arborescence complète (tous les sous-dossiers) au lieu des plus gros",
);
pub static CLI_ARG_WITH_FILES: Tr = Tr::fr("Avec --full-tree : lister aussi les fichiers");
pub static CLI_COMPARE_TITLE: Tr = Tr::fr("Évolution depuis l'analyse du");
pub static CLI_COMPARE_FAILED: Tr = Tr::fr("Impossible de lire l'analyse à comparer");
pub static DIFF_ADDED: Tr = Tr::fr("nouveau");
pub static DIFF_REMOVED: Tr = Tr::fr("supprimé");

// --- Interface : exports, analyses enregistrées, évolution -------------------------------

pub static GUI_MENU_EXPORT: Tr = Tr::fr("Exporter");
pub static GUI_EXPORT_HTML: Tr = Tr::fr("Rapport HTML (à remettre au client)…");
pub static GUI_EXPORT_CSV: Tr = Tr::fr("Tableau CSV (Excel)…");
pub static GUI_EXPORT_JSON: Tr = Tr::fr("Données JSON…");
pub static GUI_SAVE_SCAN: Tr = Tr::fr("Enregistrer l'analyse…");
pub static GUI_COMPARE_SCAN: Tr = Tr::fr("Comparer avec une analyse enregistrée…");
pub static GUI_OPEN_SCAN: Tr = Tr::fr("Ouvrir une analyse…");
pub static GUI_EXPORT_RUNNING: Tr = Tr::fr("Export en cours…");
pub static GUI_EXPORT_DONE: Tr = Tr::fr("Fichier écrit :");
pub static GUI_EXPORT_FAILED: Tr = Tr::fr("Échec de l'écriture");
pub static GUI_OPEN_FAILED: Tr = Tr::fr("Impossible d'ouvrir l'analyse");
pub static GUI_LOADED_FROM: Tr = Tr::fr("Analyse enregistrée du");
pub static GUI_FILTER_HTML: Tr = Tr::fr("Rapport HTML");
pub static GUI_FILTER_PDF: Tr = Tr::fr("Rapport PDF");
pub static GUI_EXPORT_PDF: Tr = Tr::fr("Rapport PDF (à imprimer ou envoyer)…");
pub static GUI_MENU_EXPORT_TREE: Tr = Tr::fr("Exporter cette arborescence");
pub static GUI_EXPORT_FORMAT_PDF: Tr = Tr::fr("PDF");
pub static GUI_EXPORT_FORMAT_HTML: Tr = Tr::fr("HTML");
pub static GUI_EXPORT_FORMAT_CSV: Tr = Tr::fr("CSV (Excel)");
pub static GUI_EXPORT_FORMAT_JSON: Tr = Tr::fr("JSON");
pub static GUI_FILTER_CSV: Tr = Tr::fr("Tableau CSV");
pub static GUI_FILTER_JSON: Tr = Tr::fr("Données JSON");
pub static GUI_FILTER_SCAN: Tr = Tr::fr("Analyse ScanDisk");
pub static GUI_CHANGES_TITLE: Tr = Tr::fr("Comparé à l'analyse du");
pub static GUI_CHANGES_OTHER_ROOT: Tr =
    Tr::fr("Attention : l'analyse enregistrée portait sur un autre dossier");
pub static GUI_CHANGES_NONE: Tr = Tr::fr("Aucun changement d'au moins 1 Mio");
pub static GUI_CHANGES_HINT: Tr = Tr::fr(
    "Seuls les écarts d'au moins 1 Mio sont listés · Double-clic : afficher dans l'arborescence",
);
pub static GUI_COL_BEFORE: Tr = Tr::fr("Avant");
pub static GUI_COL_AFTER: Tr = Tr::fr("Maintenant");
pub static GUI_COL_DELTA: Tr = Tr::fr("Écart");
pub static GUI_CHANGES_CLOSE: Tr = Tr::fr("Fermer la comparaison");
pub static CLI_ARG_NO_MFT: Tr = Tr::fr(
    "Windows : ne pas lire directement la MFT NTFS (parcours classique, même en administrateur)",
);
pub static CLI_FAST_NTFS: Tr = Tr::fr("lecture directe NTFS");
pub static GUI_OPT_FAST_NTFS: Tr =
    Tr::fr("Lecture directe NTFS en administrateur (Windows, beaucoup plus rapide)");

// --- Barre d'outils, réglages et rapports --------------------------------------------------------

pub static GUI_PORTABLE: Tr = Tr::fr("(portable)");
pub static GUI_RB_NEWS: Tr = Tr::fr("Nouveautés");
pub static GUI_NEWS_TITLE: Tr = Tr::fr("Nouveautés de ScanDisk");
pub static GUI_NEWS_SINCE: Tr = Tr::fr("Ce qui a changé depuis la version");
pub static GUI_NEWS_CLOSE: Tr = Tr::fr("Fermer");
pub static GUI_VERSION: Tr = Tr::fr("Version");
pub static GUI_GROUP_SIZES: Tr = Tr::fr("Tailles");
pub static GUI_GROUP_SCOPE: Tr = Tr::fr("Portée");
pub static GUI_GROUP_THEME: Tr = Tr::fr("Thème");
pub static GUI_GROUP_SCAN_OPTIONS: Tr = Tr::fr("Analyse (appliqué au prochain scan)");
pub static GUI_RB_RESCAN: Tr = Tr::fr("Réanalyser");
pub static GUI_RB_STOP: Tr = Tr::fr("Arrêter");
pub static GUI_RB_ELEVATE: Tr = Tr::fr("Mode rapide (admin)");
pub static GUI_RB_ELEVATE_HINT: Tr = Tr::fr(
    "Relancer ScanDisk en administrateur (invite refusée au lancement, ou compte sans droits) : il lit alors directement la table des fichiers NTFS (MFT), 10 à 20 fois plus vite, et compte aussi les dossiers protégés.",
);
pub static GUI_ELEVATE_CANCELLED: Tr = Tr::fr("Relance en administrateur annulée.");
pub static GUI_SLOW_SCAN_HINT: Tr = Tr::fr(
    "Analyse classique, sans droits administrateur. Pour un disque entier, « Mode rapide (admin) » lit directement la table NTFS : 10 à 20 fois plus vite.",
);
pub static GUI_RB_LOGICAL: Tr = Tr::fr("Taille");
pub static GUI_RB_ALLOCATED: Tr = Tr::fr("Taille allouée");
pub static GUI_RB_BINARY: Tr = Tr::fr("Kio, Mio, Gio");
pub static GUI_RB_DECIMAL: Tr = Tr::fr("Ko, Mo, Go");
pub static GUI_RB_PDF: Tr = Tr::fr("PDF");
pub static GUI_RB_HTML: Tr = Tr::fr("HTML");
pub static GUI_RB_CSV: Tr = Tr::fr("CSV (Excel)");
pub static GUI_RB_JSON: Tr = Tr::fr("JSON");
pub static GUI_RB_THEME_SYSTEM: Tr = Tr::fr("Système");
pub static GUI_RB_THEME_LIGHT: Tr = Tr::fr("Clair");
pub static GUI_RB_THEME_DARK: Tr = Tr::fr("Sombre");

// --- Barre latérale, barre d'outils et ligne de résumé (0.3.0) ----------------------------

pub static GUI_NAV_HOME: Tr = Tr::fr("Accueil");
pub static GUI_NAV_OVERVIEW: Tr = Tr::fr("Vue d'ensemble");
pub static GUI_NAV_TYPES: Tr = Tr::fr("Types");
pub static GUI_NAV_AGES: Tr = Tr::fr("Âge des fichiers");
pub static GUI_NAV_SEARCH: Tr = Tr::fr("Recherche");
pub static GUI_NAV_DUPLICATES: Tr = Tr::fr("Doublons");
pub static GUI_NAV_CHANGES: Tr = Tr::fr("Évolution");
pub static GUI_NAV_REPORTS: Tr = Tr::fr("Rapports");
pub static GUI_NAV_MIGRATION: Tr = Tr::fr("Migration");

// --- Migration : problèmes de copie ------------------------------------------------------

pub static GUI_COPY_TITLE: Tr = Tr::fr("Problèmes de copie");
pub static GUI_COPY_WAIT: Tr =
    Tr::fr("Les problèmes de copie seront cherchés à la fin de l'analyse.");
pub static GUI_COPY_NONE: Tr = Tr::fr("Aucun problème de copie");
pub static GUI_COPY_NONE_DETAIL: Tr =
    Tr::fr("Chemins, tailles et noms conviennent à Windows, à une clé en FAT32 et à OneDrive.");
pub static GUI_ESTIMATE_TITLE: Tr = Tr::fr("Durée de la copie");
pub static GUI_ESTIMATE_ALL: Tr = Tr::fr("Tout cocher");
pub static GUI_ESTIMATE_NONE: Tr = Tr::fr("Tout décocher");
pub static GUI_ESTIMATE_SELECTION: Tr = Tr::fr("Sélection");
pub static GUI_ESTIMATE_FILES: Tr = Tr::fr("fichiers");
pub static GUI_ESTIMATE_DIRS: Tr = Tr::fr("dossiers");
pub static GUI_ESTIMATE_USB: Tr = Tr::fr("Clé USB 3");
pub static GUI_ESTIMATE_NETWORK: Tr = Tr::fr("Réseau 1 Gbit/s");
pub static GUI_ESTIMATE_MB_S: Tr = Tr::fr("Mo/s");
pub static GUI_ESTIMATE_MS_FILE: Tr = Tr::fr("ms par fichier");
pub static GUI_ESTIMATE_HINT: Tr = Tr::fr(
    "Estimation : le volume au débit du support, plus un temps fixe par fichier. Débits réglables dans Réglages › Migration.",
);
pub static GUI_GROUP_MIGRATION: Tr = Tr::fr("Migration : débits de la durée estimée");
pub static GUI_COPY_PICK: Tr = Tr::fr("Sélectionnez un problème pour voir les éléments concernés.");
pub static GUI_COL_PROBLEM: Tr = Tr::fr("Problème");
pub static GUI_COL_ITEMS: Tr = Tr::fr("Éléments");
pub static COPY_LONG_PATHS: Tr = Tr::fr("Chemins de plus de 259 caractères");
pub static COPY_LONG_PATHS_HINT: Tr = Tr::fr(
    "L'Explorateur et beaucoup d'outils de copie s'arrêtent sur ces chemins (tout le contenu des dossiers listés est touché). Raccourcir un nom de dossier, ou copier avec robocopy.",
);
pub static COPY_LARGE_FILES: Tr = Tr::fr("Fichiers de plus de 4 Gio");
pub static COPY_LARGE_FILES_HINT: Tr =
    Tr::fr("Une clé ou un disque en FAT32 refuse ces fichiers : le formater en exFAT ou en NTFS.");
pub static COPY_BAD_NAMES: Tr = Tr::fr("Noms refusés par OneDrive");
pub static COPY_BAD_NAMES_HINT: Tr = Tr::fr(
    "OneDrive et SharePoint refusent ces noms : caractères \" * : < > ? / \\ |, espace au début ou à la fin, point à la fin, noms réservés (CON, NUL, COM1…), fichiers temporaires d'Office (~$).",
);
pub static COPY_UNREADABLE: Tr = Tr::fr("Éléments illisibles");
pub static COPY_TIME_UNDER_A_MINUTE: Tr = Tr::fr("moins d'une minute");

// --- Nettoyage : ce qui peut partir (D1) ---------------------------------------------------

pub static CLEAN_TEMP: Tr = Tr::fr("Fichiers temporaires");
pub static CLEAN_TEMP_HINT: Tr = Tr::fr(
    "Fichiers laissés par Windows et les programmes (dossiers Temp). Le Nettoyage de disque supprime les fichiers temporaires qui ne sont plus utilisés ; les fichiers encore ouverts restent en place.",
);
pub static CLEAN_BROWSERS: Tr = Tr::fr("Caches des navigateurs");
pub static CLEAN_BROWSERS_HINT: Tr = Tr::fr(
    "Copies de pages web gardées par Chrome, Edge, Brave et Firefox. Elles se vident dans chaque navigateur : Paramètres › Confidentialité › Effacer les données de navigation › Images et fichiers en cache. Les mots de passe et l'historique ne sont pas touchés.",
);
pub static CLEAN_TEAMS: Tr = Tr::fr("Cache de Teams");
pub static CLEAN_TEAMS_HINT: Tr = Tr::fr(
    "Fichiers temporaires de Microsoft Teams. Quitter Teams (y compris dans la zone de notification), puis supprimer ces dossiers ; Teams les recrée au démarrage. Pour le nouveau Teams : Paramètres de Windows › Applications › Teams › Options avancées › Réinitialiser.",
);
pub static CLEAN_RECYCLE_BIN: Tr = Tr::fr("Corbeille");
pub static CLEAN_RECYCLE_BIN_HINT: Tr = Tr::fr(
    "Fichiers supprimés mais encore récupérables. Vider la corbeille les efface définitivement : vérifiez d'abord avec l'utilisateur qu'il n'y a rien à récupérer.",
);
pub static CLEAN_WINDOWS_OLD: Tr = Tr::fr("Ancienne installation de Windows");
pub static CLEAN_WINDOWS_OLD_HINT: Tr = Tr::fr(
    "Windows.old garde la version précédente de Windows après une mise à jour majeure, pour revenir en arrière pendant 10 jours. Ensuite, le Nettoyage de disque l'enlève : « Nettoyer les fichiers système », puis « Installation(s) précédente(s) de Windows ».",
);
pub static CLEAN_UPDATES: Tr = Tr::fr("Fichiers de Windows Update");
pub static CLEAN_UPDATES_HINT: Tr = Tr::fr(
    "Mises à jour déjà téléchargées et installées. Le Nettoyage de disque les enlève : « Nettoyer les fichiers système », puis « Nettoyage de Windows Update ».",
);
pub static CLEAN_RESTORE_POINTS: Tr = Tr::fr("Points de restauration");
pub static CLEAN_RESTORE_POINTS_HINT: Tr = Tr::fr(
    "System Volume Information contient les points de restauration et les clichés instantanés. Le dernier point est utile en cas de panne : supprimer seulement les anciens (Protection du système › Configurer, ou Nettoyage de disque › Autres options). Sans droits administrateur, la taille n'est souvent pas lisible.",
);
pub static CLEAN_APP_CACHE: Tr = Tr::fr("Caches des applications");
pub static CLEAN_APP_CACHE_HINT: Tr = Tr::fr(
    "Dossier ~/.cache : vignettes, caches des navigateurs et des applications, qui se recréent au besoin. Fermer les applications, puis vider le dossier, ou utiliser BleachBit.",
);
pub static CLEAN_PACKAGES: Tr = Tr::fr("Cache des paquets");
pub static CLEAN_PACKAGES_HINT: Tr = Tr::fr(
    "Paquets déjà installés gardés par le gestionnaire de paquets. Arch : « paccache -rk1 » ; Debian, Ubuntu : « sudo apt clean » ; Fedora : « sudo dnf clean packages ».",
);
pub static CLEAN_JOURNAL: Tr = Tr::fr("Journal du système");
pub static CLEAN_JOURNAL_HINT: Tr = Tr::fr(
    "Journaux de systemd. « sudo journalctl --vacuum-size=200M » garde les 200 derniers Mo.",
);

pub static CLEAN_TEMP_ACTION: Tr = Tr::fr("Nettoyage de disque › Fichiers temporaires");
pub static CLEAN_BROWSERS_ACTION: Tr = Tr::fr(
    "Dans chaque navigateur : Effacer les données de navigation › Images et fichiers en cache",
);
pub static CLEAN_TEAMS_ACTION: Tr =
    Tr::fr("Quitter Teams, puis vider son cache (ou réinitialiser le nouveau Teams)");
pub static CLEAN_RECYCLE_BIN_ACTION: Tr =
    Tr::fr("Vider la corbeille, avec l'accord de l'utilisateur");
pub static CLEAN_WINDOWS_OLD_ACTION: Tr = Tr::fr(
    "Nettoyage de disque › Nettoyer les fichiers système › Installation(s) précédente(s) de Windows",
);
pub static CLEAN_UPDATES_ACTION: Tr =
    Tr::fr("Nettoyage de disque › Nettoyer les fichiers système › Nettoyage de Windows Update");
pub static CLEAN_RESTORE_POINTS_ACTION: Tr =
    Tr::fr("Protection du système : supprimer les anciens points de restauration");
pub static CLEAN_APP_CACHE_ACTION: Tr =
    Tr::fr("Vider ~/.cache, applications fermées (ou BleachBit)");
pub static CLEAN_PACKAGES_ACTION: Tr =
    Tr::fr("paccache -rk1, sudo apt clean ou sudo dnf clean packages");
pub static CLEAN_JOURNAL_ACTION: Tr = Tr::fr("sudo journalctl --vacuum-size=200M");
pub static SHORTCUT_UNINSTALL: Tr = Tr::fr("Désinstaller un programme");
pub static SHORTCUT_DISK_CLEANUP: Tr = Tr::fr("Nettoyage de disque");
pub static SHORTCUT_FREE_UP_SPACE: Tr = Tr::fr("Libérer de l'espace…");
pub static REPORT_RECO: Tr = Tr::fr("Recommandations");
pub static REPORT_RECO_CAN_FREE: Tr = Tr::fr("Vous pouvez libérer jusqu'à");
pub static REPORT_RECO_TO_CHECK: Tr = Tr::fr("à vérifier avant de supprimer");
pub static CLEAN_NO_GOING_BACK: Tr = Tr::fr(
    "Supprimer l'ancienne installation de Windows ou les points de restauration empêche de revenir en arrière.",
);
pub static REPORT_RECO_WHAT: Tr = Tr::fr("Ce qui peut partir");
pub static REPORT_RECO_HOW: Tr = Tr::fr("Comment");
pub static REPORT_RECO_DUPLICATES: Tr = Tr::fr("Doublons à trier avec l'utilisateur");
pub static GUI_NAV_CLEANUP: Tr = Tr::fr("Nettoyage");
pub static GUI_CLEAN_WAIT: Tr = Tr::fr("Ce qui peut partir sera chiffré à la fin de l'analyse.");
pub static GUI_CLEAN_NONE: Tr = Tr::fr("Rien à libérer ici");
pub static GUI_CLEAN_NONE_DETAIL: Tr = Tr::fr(
    "Aucun emplacement connu (fichiers temporaires, caches, corbeille, Windows.old…) dans le dossier analysé. Analysez le disque entier pour tout trouver.",
);
pub static GUI_CLEAN_TOTAL: Tr = Tr::fr("peuvent être libérés : des pistes à vérifier");
pub static GUI_CLEAN_INTRO: Tr = Tr::fr(
    "ScanDisk chiffre et explique ; il ne supprime rien lui-même, sauf la corbeille si vous le demandez. Suivez l'action indiquée pour chaque piste.",
);
pub static GUI_CLEAN_OPEN_CLEANMGR: Tr = Tr::fr("Ouvrir le Nettoyage de disque");
pub static GUI_CLEAN_OPEN_PROTECTION: Tr = Tr::fr("Ouvrir la Protection du système");
pub static GUI_CLEAN_COL_WHAT: Tr = Tr::fr("Ce qui peut partir");
pub static GUI_CLEAN_COL_SIZE: Tr = Tr::fr("Dossiers");
pub static GUI_CLEAN_EMPTY: Tr = Tr::fr("Vider la corbeille…");
#[cfg(not(windows))]
pub static GUI_CLEAN_EMPTY_CONFIRM: Tr =
    Tr::fr("Vider définitivement la corbeille de la session (dossier personnel et autres disques)");
#[cfg(windows)]
pub static GUI_CLEAN_EMPTY_CONFIRM: Tr = Tr::fr("Vider définitivement la corbeille de ce lecteur");
#[cfg(not(windows))]
pub static GUI_CLEAN_EMPTY_SCOPE: Tr = Tr::fr(
    "La corbeille est vidée en entier, sur tous les disques, y compris ce qui n'apparaît pas dans cette analyse.",
);
#[cfg(windows)]
pub static GUI_CLEAN_EMPTY_SCOPE: Tr = Tr::fr(
    "La corbeille de ce lecteur est vidée en entier, y compris ce qui n'apparaît pas dans cette analyse.",
);
pub static GUI_CLEAN_EMPTY_IN_SCAN: Tr = Tr::fr("Dans cette analyse :");
pub static GUI_CLEAN_ITEM: Tr = Tr::fr("élément");
pub static GUI_CLEAN_ITEMS: Tr = Tr::fr("éléments");
pub static GUI_CLEAN_MEASURING: Tr = Tr::fr("Mesure de la corbeille…");
pub static GUI_CLEAN_ALREADY_EMPTY: Tr = Tr::fr("La corbeille de la session est déjà vide.");
pub static GUI_CLEAN_MEASURE_FAILED: Tr = Tr::fr("La corbeille n'a pas pu être mesurée");
pub static GUI_CLEAN_BIN_CHANGED: Tr = Tr::fr(
    "La taille ou le nombre d'éléments de la corbeille a changé depuis la mesure. Voici son nouveau contenu : confirmez de nouveau pour la vider.",
);
pub static GUI_CLEAN_EMPTY_YES: Tr = Tr::fr("Vider");
pub static GUI_CLEAN_EMPTY_NO: Tr = Tr::fr("Annuler");
pub static GUI_CLEAN_EMPTYING: Tr = Tr::fr("Vidage de la corbeille…");
pub static GUI_CLEAN_EMPTIED: Tr = Tr::fr("Corbeille vidée.");
pub static GUI_CLEAN_EMPTY_FAILED: Tr = Tr::fr("La corbeille n'a pas pu être vidée");
pub static GUI_CLEAN_EMPTY_LIVE_ONLY: Tr =
    Tr::fr("Analyse rouverte : la corbeille se vide depuis une analyse en direct du disque.");
pub static GUI_FREE_UP_TITLE: Tr = Tr::fr("Libérer de l'espace ?");
pub static GUI_FREE_UP_CONFIRM: Tr = Tr::fr("Libérer de l'espace");
pub static GUI_FREE_UP_NOTE: Tr = Tr::fr(
    "OneDrive ne gardera plus ces fichiers qu'en ligne : ils restent visibles dans l'Explorateur et se téléchargent de nouveau à la première ouverture. Rien n'est supprimé, mais il faudra une connexion pour les rouvrir.",
);
pub static GUI_FREE_UP_DONE: Tr = Tr::fr("Libération demandée à OneDrive pour");
pub static GUI_FREE_UP_ITEMS: Tr = Tr::fr("éléments");
pub static GUI_FREE_UP_ITEMS_FAILED: Tr = Tr::fr("en échec");
pub static GUI_FREE_UP_RESCAN: Tr =
    Tr::fr("Relancez l'analyse du dossier pour voir la place gagnée.");
pub static GUI_FREE_UP_FAILED: Tr = Tr::fr("Impossible de libérer l'espace de");
pub static GUI_FREE_UP_ITEMS_SKIPPED: Tr = Tr::fr("hors synchronisation, laissés tels quels");
pub static FREE_UP_NOT_SYNCED: Tr = Tr::fr(
    "ce dossier n'est pas synchronisé par OneDrive (ni par un autre service en ligne). Rien n'y est gardé en ligne, il n'y a rien à libérer.",
);
pub static FREE_UP_THROUGH_LINK: Tr =
    Tr::fr("le chemin passe par un lien ou une jonction. Action refusée.");

// --- Migration : vérification d'une copie ------------------------------------------------

pub static CHECK_MISSING: Tr = Tr::fr("Absents de la copie");
pub static CHECK_MISSING_HINT: Tr = Tr::fr(
    "Ces éléments de la source ne sont pas dans la copie (un dossier absent est listé seul, avec ses fichiers). Les recopier avant d'éteindre l'ancien poste ou serveur.",
);
pub static CHECK_LINK: Tr = Tr::fr("Liens au lieu de copies");
pub static CHECK_LINK_HINT: Tr = Tr::fr(
    "Dans la copie, un lien (jonction ou lien symbolique) remplace un vrai dossier ou fichier de la source, renvoie ailleurs que le lien de la source, ou ne mène nulle part : les données ne sont pas copiées. Recopier ces éléments pour de vrai.",
);
pub static CHECK_EXTRA: Tr = Tr::fr("En plus dans la copie");
pub static CHECK_EXTRA_HINT: Tr = Tr::fr(
    "La copie contient ces éléments, absents de la source : fichiers ajoutés depuis, ou fichiers créés par le système (Thumbs.db, desktop.ini). Rien à faire en général.",
);
pub static CHECK_SIZE: Tr = Tr::fr("Taille différente");
pub static CHECK_SIZE_HINT: Tr = Tr::fr(
    "Même nom, mais pas la même taille : copie interrompue, ou fichier modifié d'un côté depuis la copie.",
);
pub static CHECK_DATE: Tr = Tr::fr("Date différente");
pub static CHECK_DATE_HINT: Tr = Tr::fr(
    "Même taille, mais une date de modification différente de plus de 2 secondes : fichier modifié depuis, ou outil de copie qui ne garde pas les dates. Le contenu peut être identique ; cocher « Vérifier aussi le contenu » pour le savoir.",
);
pub static CHECK_CONTENT: Tr = Tr::fr("Contenu différent");
pub static CHECK_CONTENT_HINT: Tr = Tr::fr(
    "Même taille et même date, mais un contenu différent : fichier abîmé pendant la copie. Le recopier.",
);
pub static CHECK_UNREADABLE: Tr = Tr::fr("Illisibles");
pub static CHECK_CASE: Tr = Tr::fr("Casse différente");
pub static CHECK_CASE_HINT: Tr = Tr::fr(
    "Retrouvés dans la copie sous un nom aux majuscules et minuscules différentes (copie vers Windows, un NAS ou OneDrive). Les données sont là, mais pour Linux et certains NAS ce sont deux noms différents : vérifier les raccourcis et scripts qui les citent.",
);
pub static CHECK_UNICODE: Tr = Tr::fr("Forme Unicode différente");
pub static CHECK_UNICODE_HINT: Tr = Tr::fr(
    "Même nom à l'écran, mais les lettres accentuées sont codées autrement (précomposées d'un côté, lettre et accent séparés de l'autre, comme sur un Mac ou certains NAS). Les données sont là ; certains logiciels peuvent pourtant ne pas reconnaître le nom.",
);
pub static CHECK_TOO_DEEP: Tr = Tr::fr("Non comparés (trop profonds)");
pub static CHECK_TOO_DEEP_HINT: Tr = Tr::fr(
    "Ces dossiers sont à plus de 512 niveaux de la racine : leur contenu n'a pas été comparé. Une telle profondeur vient souvent d'une boucle de dossiers ; les vérifier à la main.",
);
pub static GUI_MIGRATION_BEFORE: Tr = Tr::fr("Avant la copie");
pub static GUI_MIGRATION_AFTER: Tr = Tr::fr("Après la copie");
pub static GUI_CHECK_INTRO: Tr = Tr::fr(
    "Comparez la source analysée à sa copie (nouveau serveur, disque, clé) : ce qui manque, ce qui diffère, ce qui est en plus.",
);
pub static GUI_CHECK_PICK: Tr = Tr::fr("Choisir la copie…");
pub static GUI_CHECK_NO_COPY: Tr = Tr::fr("Aucune copie choisie");
pub static GUI_CHECK_CONTENT: Tr =
    Tr::fr("Vérifier aussi le contenu (plus lent : chaque fichier est relu des deux côtés)");
pub static GUI_CHECK_RUN: Tr = Tr::fr("Vérifier");
pub static GUI_CHECK_STOP: Tr = Tr::fr("Arrêter");
pub static GUI_CHECK_SCANNING: Tr = Tr::fr("Analyse de la copie");
pub static GUI_CHECK_ITEMS: Tr = Tr::fr("éléments");
pub static GUI_CHECK_READING: Tr = Tr::fr("Relecture du contenu");
pub static GUI_CHECK_FAILED: Tr = Tr::fr("Vérification impossible");
pub static GUI_CHECK_COMPLETE: Tr = Tr::fr("Copie complète");
pub static GUI_CHECK_INCOMPLETE: Tr = Tr::fr("Copie incomplète");
pub static GUI_CHECK_COMPARED: Tr = Tr::fr("fichiers comparés");
pub static GUI_CHECK_BY_CONTENT: Tr = Tr::fr("taille, date et contenu");
pub static GUI_CHECK_BY_SIZE_DATE: Tr = Tr::fr("taille et date seulement");
pub static GUI_CHECK_IDENTICAL: Tr = Tr::fr("La copie est identique à la source");
pub static GUI_COL_GAP: Tr = Tr::fr("Écart");
pub static GUI_CHECK_COL_PATH: Tr = Tr::fr("Chemin");
pub static GUI_CHECK_COL_SOURCE: Tr = Tr::fr("Source");
pub static GUI_CHECK_COL_COPY: Tr = Tr::fr("Copie");
pub static CHECK_UNREADABLE_HINT: Tr = Tr::fr(
    "ScanDisk n'a pas pu lire ces éléments d'un côté ou de l'autre : la vérification est incomplète pour eux.",
);
pub static COPY_UNREADABLE_HINT: Tr = Tr::fr(
    "ScanDisk n'a pas pu les lire : une copie avec les mêmes droits échouera aussi. Relancer en administrateur, ou vérifier les autorisations.",
);
pub static GUI_SIDE_DRIVES: Tr = Tr::fr("Lecteurs");
pub static GUI_SIDE_DRIVES_REFRESH: Tr = Tr::fr("Actualiser la liste des lecteurs");
pub static GUI_SIDE_HEALTH: Tr = Tr::fr("Santé");
pub static GUI_SIDE_SAVED: Tr = Tr::fr("Analyses enregistrées");
pub static GUI_SIDE_OPEN: Tr = Tr::fr("Ouvrir…");
pub static GUI_SIDE_SAVE: Tr = Tr::fr("Enregistrer…");
pub static GUI_SIDE_COMPARE: Tr = Tr::fr("Comparer…");
pub static GUI_SIDE_OPEN_HINT: Tr = Tr::fr("Rouvrir une analyse enregistrée (fichier .scandisk)");
pub static GUI_SIDE_SAVE_HINT: Tr =
    Tr::fr("Enregistrer cette analyse pour la rouvrir ou la comparer plus tard");
pub static GUI_SIDE_COMPARE_HINT: Tr =
    Tr::fr("Comparer cette analyse à une analyse enregistrée (onglet « Évolution »)");
pub static GUI_SIDE_OF: Tr = Tr::fr("sur");
pub static GUI_TB_REPORT: Tr = Tr::fr("Créer le rapport");
pub static GUI_TB_SETTINGS: Tr = Tr::fr("Réglages");
pub static GUI_TB_RING_HINT: Tr = Tr::fr("Afficher ou masquer l'anneau de répartition, à droite");
pub static GUI_TB_SIZE_MAP_HINT: Tr = Tr::fr("Afficher ou masquer la carte des tailles, en bas");
pub static GUI_TB_ZOOM: Tr = Tr::fr("Zoom");
pub static GUI_SUM_USED_OF: Tr = Tr::fr("utilisés sur");
pub static GUI_SUM_DISK: Tr = Tr::fr("Disque");
pub static GUI_SUM_SHARE: Tr = Tr::fr("Partage réseau");
pub static GUI_SUM_FREE_ON_SERVER: Tr = Tr::fr("libres sur le serveur");
pub static GUI_SUM_ALLOCATED_HINT: Tr = Tr::fr("Taille allouée sur le disque :");
pub static GUI_SUM_FILES_LOWER: Tr = Tr::fr("fichiers");
pub static GUI_SUM_DIRS_LOWER: Tr = Tr::fr("dossiers");
pub static GUI_SUM_ERROR_ONE: Tr = Tr::fr("élément inaccessible");
pub static GUI_SUM_ERROR_MANY: Tr = Tr::fr("éléments inaccessibles");
pub static GUI_SUM_UNSCANNED: Tr = Tr::fr("Non analysé (inaccessible ou hors de l'analyse)");
pub static GUI_SUM_REST_OF_DISK: Tr = Tr::fr("Reste du disque");
pub static GUI_SUM_FREE_LEGEND: Tr = Tr::fr("Libre");
pub static GUI_REPORT_CLIENT: Tr = Tr::fr("Client");
pub static GUI_REPORT_CLIENT_HINT: Tr = Tr::fr("Nom du client (facultatif)");
pub static GUI_REPORT_COMPUTER: Tr = Tr::fr("Ordinateur");
pub static GUI_REPORT_COMPUTER_NOTE: Tr =
    Tr::fr("Repris du nom du PC et de la session de l'analyse");
pub static GUI_REPORT_FORMAT: Tr = Tr::fr("Format");
pub static GUI_REPORT_GENERATE: Tr = Tr::fr("Générer le rapport…");
pub static GUI_REPORT_EXPORT_DATA: Tr = Tr::fr("Exporter les données…");
pub static GUI_REPORT_SAVED_IN: Tr = Tr::fr("Dernier enregistrement dans");
pub static GUI_REPORT_RECENT: Tr = Tr::fr("Rapports récents");
pub static GUI_REPORT_RECENT_EMPTY: Tr = Tr::fr(
    "Aucun rapport pour l'instant : chaque rapport produit s'affiche ici avec son emplacement.",
);
pub static GUI_REPORT_COL_NAME: Tr = Tr::fr("Fichier");
pub static GUI_REPORT_COL_FOLDER: Tr = Tr::fr("Dossier");
pub static GUI_REPORT_COL_DATE: Tr = Tr::fr("Créé");
pub static GUI_REPORT_OPEN_HINT: Tr = Tr::fr("Ouvrir avec l'application par défaut");
pub static GUI_REPORT_PREVIEW_EMPTY: Tr =
    Tr::fr("L'aperçu du rapport s'affiche après une analyse.");
pub static GUI_REPORT_PREVIEW_WAIT: Tr = Tr::fr("L'aperçu s'affiche à la fin de l'analyse.");
pub static GUI_REPORT_PREVIEW_CSV: Tr =
    Tr::fr("Tableau pour Excel : une ligne par élément, sur les niveaux de sous-dossiers choisis.");
pub static GUI_REPORT_PREVIEW_JSON: Tr = Tr::fr(
    "Données structurées : l'arborescence sur les niveaux choisis, avec le poste et la date.",
);
pub static GUI_REPORT_PREVIEW_FOLDERS: Tr = Tr::fr("Dossiers principaux");
pub static GUI_REPORT_PREVIEW_TYPES: Tr = Tr::fr("Types");
pub static GUI_REPORT_PREVIEW_DUPLICATES: Tr = Tr::fr("Doublons");
pub static GUI_REPORT_PREVIEW_NO_DUPLICATES: Tr =
    Tr::fr("Recherche non lancée : section absente du rapport");
pub static GUI_REPORT_ANALYSED: Tr = Tr::fr("analysés");
pub static GUI_REPORT_PREVIEW_ERRORS: Tr = Tr::fr("listés à la fin du rapport");
pub static GUI_EXPORT_SCOPE_ALL: Tr = Tr::fr("Toute l'analyse");
pub static GUI_EXPORT_SCOPE_SELECTION: Tr = Tr::fr("Dossier sélectionné");
pub static GUI_EXPORT_SCOPE_HINT: Tr = Tr::fr(
    "N'exporter que ce dossier et tout son contenu (clic droit sur un dossier : même chose)",
);

pub static GUI_EXPORT_WITH_FILES: Tr = Tr::fr("Avec les fichiers");
pub static GUI_EXPORT_LEVELS: Tr = Tr::fr("Sous-dossiers");
pub static GUI_EXPORT_LEVELS_HINT: Tr = Tr::fr(
    "Jusqu'où descendre dans l'arborescence exportée (PDF, HTML, CSV, JSON). « 1 niveau » : pour C:\\Users, la liste des comptes sans leur contenu.",
);
pub static GUI_EXPORT_LEVELS_TOP: Tr = Tr::fr("Les plus volumineux");
pub static GUI_EXPORT_LEVELS_ALL: Tr = Tr::fr("Tous les niveaux");
pub static GUI_EXPORT_LEVEL_ONE: Tr = Tr::fr("1 niveau");
pub static GUI_EXPORT_LEVELS_N: Tr = Tr::fr("niveaux");
pub static CLI_ARG_TREE_DEPTH: Tr =
    Tr::fr("Avec --full-tree : nombre de niveaux de sous-dossiers (1 = sous-dossiers directs)");

// Santé du disque (SMART, D10).
pub static HEALTH_TITLE: Tr = Tr::fr("Santé du disque");
pub static HEALTH_GOOD: Tr = Tr::fr("bonne");
pub static HEALTH_WATCH: Tr = Tr::fr("à surveiller");
pub static HEALTH_FAILING: Tr = Tr::fr("mauvaise");
pub static HEALTH_UNAVAILABLE: Tr = Tr::fr("non disponible");
pub static HEALTH_WEAR: Tr = Tr::fr("usure");
pub static HEALTH_HOURS: Tr = Tr::fr("h de fonctionnement");
pub static HEALTH_BAD_SECTOR: Tr = Tr::fr("secteur défectueux");
pub static HEALTH_BAD_SECTORS: Tr = Tr::fr("secteurs défectueux");
pub static HEALTH_WATCH_HINT: Tr =
    Tr::fr("Secteurs défectueux ou SSD très usé : sauvegarder les données et suivre l'évolution.");
pub static HEALTH_FAILING_HINT: Tr = Tr::fr(
    "Le disque annonce lui-même une défaillance : sauvegarder tout de suite et le remplacer.",
);
pub static HEALTH_NEEDS_ADMIN_WINDOWS: Tr =
    Tr::fr("lancer ScanDisk en administrateur pour la lire");
pub static HEALTH_NEEDS_ROOT: Tr = Tr::fr("smartctl demande les droits root (sudo smartctl -a)");
pub static HEALTH_TOOL_MISSING: Tr = Tr::fr("installer smartmontools (smartctl) pour la lire");
pub static HEALTH_ASLEEP: Tr = Tr::fr("disque en veille, non réveillé pour la lire");
pub static HEALTH_UNSUPPORTED: Tr =
    Tr::fr("le disque ne la donne pas (clé ou boîtier USB, disque virtuel)");
pub static HEALTH_NO_ANSWER: Tr = Tr::fr("le disque n'a pas répondu en 10 s (smartctl arrêté)");
pub static HEALTH_NOT_A_DISK: Tr = Tr::fr(
    "pas de disque physique derrière ce dossier (partage réseau, système de fichiers virtuel)",
);
pub static CLI_ARG_HEALTH: Tr = Tr::fr(
    "Afficher la santé du disque qui contient le dossier (SMART : usure, heures, secteurs défectueux)",
);

// --- Lecture directe de la MFT : raisons d'un retour au parcours classique ---------------

pub static MFT_NO_VOLUME_ROOT: Tr = Tr::fr("racine du volume introuvable");
pub static MFT_NO_DRIVE_LETTER: Tr = Tr::fr("volume sans lettre de lecteur");
pub static MFT_NOT_NTFS: Tr = Tr::fr("système de fichiers autre que NTFS");
pub static MFT_BAD_GEOMETRY: Tr = Tr::fr("géométrie NTFS inattendue");
pub static MFT_BAD_START: Tr = Tr::fr("début de MFT");
pub static MFT_BAD_RECORD: Tr = Tr::fr("enregistrement $MFT illisible");
pub static MFT_BAD_RUNS: Tr = Tr::fr("fragments de la MFT");
pub static MFT_BAD_SIZE: Tr = Tr::fr("taille de MFT");
pub static MFT_BAD_RUN: Tr = Tr::fr("fragment de MFT");
pub static MFT_TREE_TOO_LARGE: Tr = Tr::fr("arbre trop grand");

// --- Divers : doublons, rapports, noms de fichiers proposés ------------------------------

pub static DUP_ERR_SIZE_CHANGED: Tr = Tr::fr("taille modifiée depuis le scan");
/// Date et heure dans les rapports (format de chrono).
pub static REPORT_DATE_FORMAT: Tr = Tr::fr("%d/%m/%Y à %H:%M");
pub static GUI_FILE_PREFIX_REPORT: Tr = Tr::fr("rapport-scandisk");
pub static GUI_FILE_PREFIX_SNAPSHOT: Tr = Tr::fr("analyse");
pub static GUI_MS_PER_FILE_SUFFIX: Tr = Tr::fr(" ms/fichier");

// --- Démarrage et plantages : journal crash.log et boîte d'erreur -----------------------

pub static CRASH_FALLBACK: Tr = Tr::fr("repli sur le rendu logiciel");
pub static CRASH_PANIC: Tr = Tr::fr("panique");
pub static CRASH_STOP: Tr = Tr::fr("arrêt sur erreur");
pub static CRASH_UNNAMED_THREAD: Tr = Tr::fr("sans nom");
pub static CRASH_NO_SOFTWARE_ADAPTER: Tr = Tr::fr("aucun adaptateur logiciel DirectX 12");
pub static CRASH_CANNOT_CONTINUE: Tr = Tr::fr("ScanDisk n'a pas pu continuer.");
pub static CRASH_DETAILS_SAVED: Tr = Tr::fr("Détails enregistrés dans :");

/// Fil d'une panique, en tête de son entrée dans le journal.
pub fn crash_thread(name: &str) -> String {
    format!("fil « {name} »")
}

/// Erreur de la première tentative de démarrage, notée avant le repli.
pub fn crash_first_attempt(error: &dyn std::fmt::Display) -> String {
    format!("première tentative : {error}")
}

/// Erreur écrite sur la sortie d'erreur.
pub fn error_line(error: &dyn std::fmt::Display) -> String {
    format!("Erreur : {error}")
}

/// Journal des plantages impossible à écrire.
pub fn crash_log_failed(path: &std::path::Path, error: &dyn std::fmt::Display) -> String {
    format!("journal des plantages {} : {error}", path.display())
}
