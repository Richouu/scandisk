//! Préférences mémorisées entre deux lancements, dans le dossier de configuration
//! standard du système :
//! - Linux : `$XDG_CONFIG_HOME/scandisk/preferences.json` (par défaut `~/.config/…`) ;
//! - Windows : `%APPDATA%\ScanDisk\preferences.json` ;
//! - **mode portable**, par défaut : un exécutable copié seul (clé USB, dossier de
//!   téléchargement) range ses préférences à côté de lui, dans
//!   `scandisk-preferences.json`, et n'écrit rien d'autre sur l'ordinateur. Seule une
//!   copie *installée* utilise le dossier du système : installateur Windows (qui dépose
//!   `scandisk-installe.txt` à côté de l'exécutable) ou paquet Linux (`/usr`, `/opt`).
//!   Si le dossier de l'exécutable n'est pas modifiable, repli sur le dossier du système.
//!
//! Le journal des plantages (`crash.log`, ou `scandisk-crash.log` en mode portable) est
//! rangé au même endroit.
//!
//! Format JSON lisible. Un fichier absent, illisible ou incomplet ne bloque jamais le
//! démarrage : les valeurs manquantes reprennent leur valeur par défaut.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

use scandisk_core::copy_estimate::CopyRate;
use scandisk_core::lang::{self, Lang};
use serde::{Deserialize, Deserializer, Serialize};

/// Nom du fichier de préférences.
const FILE_NAME: &str = "preferences.json";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ThemeChoice {
    #[default]
    System,
    Light,
    Dark,
}

/// Langue choisie dans Réglages : celle du système, ou une langue imposée.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LanguageChoice {
    System,
    Fr,
    En,
}

impl LanguageChoice {
    pub const ALL: [LanguageChoice; 3] = [
        LanguageChoice::System,
        LanguageChoice::Fr,
        LanguageChoice::En,
    ];

    pub fn resolve(self) -> Lang {
        match self {
            LanguageChoice::System => lang::system(),
            LanguageChoice::Fr => Lang::Fr,
            LanguageChoice::En => Lang::En,
        }
    }
}

/// Langue des préférences : une valeur inconnue (fichier retouché, version future) est
/// ignorée sans faire perdre les autres préférences.
fn lenient_language<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<LanguageChoice>, D::Error> {
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(serde_json::from_value(value).ok())
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    /// Langue choisie dans Réglages ; absente tant que personne n'a choisi (langue du
    /// système).
    #[serde(deserialize_with = "lenient_language")]
    pub language: Option<LanguageChoice>,
    pub theme: ThemeChoice,
    pub zoom: f32,
    /// Unités décimales (Ko, Mo…) plutôt que binaires (Kio, Mio…).
    pub decimal_units: bool,
    /// Pourcentages et tris selon la taille allouée plutôt que logique.
    pub allocated_basis: bool,
    pub follow_links: bool,
    pub cross_mounts: bool,
    pub fast_ntfs: bool,
    /// Carte des tailles sous l'arborescence (masquée par défaut). Nommée
    /// `show_treemap` jusqu'à la 0.1.0, quand elle était affichée par défaut : l'ancienne
    /// clé est ignorée, pour que la carte disparaisse aussi chez qui l'avait.
    pub show_size_map: bool,
    /// Noms affichés dans la barre latérale ; absent tant que personne n'a choisi (selon la
    /// largeur de la fenêtre).
    pub sidebar_names: Option<bool>,
    /// Diagramme circulaire à droite de l'arborescence, et son mode (types de fichiers
    /// plutôt que dossiers).
    pub show_chart: bool,
    pub chart_types: bool,
    pub treemap_ratio: f32,
    /// Taille minimale des doublons, en octets : la même valeur quelle que soit la langue
    /// (le champ de saisie l'affiche dans la langue courante).
    pub duplicates_min_bytes: u64,
    /// Même réglage avant la 0.5.0, en texte français (« 1 Mio ») : lu une fois et
    /// converti en octets, jamais réécrit.
    #[serde(rename = "duplicates_min_size", skip_serializing)]
    pub legacy_duplicates_min_size: Option<String>,
    /// Rapports HTML et PDF : arborescence complète, et avec les fichiers.
    pub export_full_tree: bool,
    pub export_with_files: bool,
    /// Niveaux de sous-dossiers exportés (0 : tous).
    pub export_levels: u32,
    /// Taille du contenu et position de la fenêtre, en pixels logiques (absentes au
    /// premier lancement). Pas mises à jour quand la fenêtre est agrandie au maximum.
    pub window_size: Option<[f32; 2]>,
    pub window_position: Option<[f32; 2]>,
    /// Dernière version dont les nouveautés ont été vues (absente avant la 0.2.1).
    pub seen_version: Option<String>,
    /// Analyses enregistrées ou rouvertes récemment, la plus récente d'abord.
    pub recent_scans: Vec<PathBuf>,
    /// Rapports et exports produits récemment (écran « Rapports »), le plus récent
    /// d'abord.
    pub recent_reports: Vec<PathBuf>,
    /// Débits de l'estimation de copie (écran « Migration ») : clé USB 3 et réseau.
    pub copy_usb: CopyRate,
    pub copy_network: CopyRate,
    /// Cherche une fois par jour si une version plus récente est annoncée, sur internet.
    pub update_check: bool,
}

impl Default for Prefs {
    fn default() -> Prefs {
        Prefs {
            language: None,
            theme: ThemeChoice::System,
            zoom: 1.0,
            decimal_units: false,
            allocated_basis: false,
            follow_links: false,
            cross_mounts: false,
            fast_ntfs: true,
            show_size_map: false,
            sidebar_names: None,
            show_chart: true,
            chart_types: false,
            treemap_ratio: 0.5,
            duplicates_min_bytes: 1 << 20,
            legacy_duplicates_min_size: None,
            export_full_tree: true,
            export_with_files: false,
            export_levels: 1,
            window_size: None,
            window_position: None,
            seen_version: None,
            recent_scans: Vec::new(),
            recent_reports: Vec::new(),
            copy_usb: CopyRate::USB3,
            copy_network: CopyRate::NETWORK_1G,
            update_check: true,
        }
    }
}

/// Nombre d'analyses récentes gardées dans la barre latérale (et de rapports récents).
pub const RECENT_SCANS: usize = 5;

impl Prefs {
    /// Choix de langue en vigueur : celui fait dans Réglages, sinon celui fait dans
    /// l'installateur Windows, sinon la langue du système.
    pub fn language_choice(&self) -> LanguageChoice {
        self.language
            .or_else(installer_language)
            .unwrap_or(LanguageChoice::System)
    }

    /// Langue de l'interface (voir [`Prefs::language_choice`]).
    pub fn ui_language(&self) -> Lang {
        self.language_choice().resolve()
    }

    /// Place `path` en tête des analyses récentes (sans doublon, au plus [`RECENT_SCANS`]).
    pub fn remember_scan(&mut self, path: &Path) {
        push_recent(&mut self.recent_scans, path);
    }

    /// Place `path` en tête des rapports récents (même règle que les analyses).
    pub fn remember_report(&mut self, path: &Path) {
        push_recent(&mut self.recent_reports, path);
    }
}

fn push_recent(list: &mut Vec<PathBuf>, path: &Path) {
    list.retain(|p| p != path);
    list.insert(0, path.to_path_buf());
    list.truncate(RECENT_SCANS);
}

/// Fichier déposé par l'installateur Windows à côté de l'exécutable : copie installée.
pub const INSTALLED_MARKER: &str = "scandisk-installe.txt";
/// Fichier de préférences en mode portable, à côté de l'exécutable.
const PORTABLE_FILE_NAME: &str = "scandisk-preferences.json";
const LEGACY_PORTABLE_MARKER: &str = "portable.txt";

/// Copie installée (installateur Windows ou paquet Linux) plutôt que portable.
fn is_installed(exe: &Path) -> bool {
    exe.parent()
        .is_some_and(|dir| dir.join(INSTALLED_MARKER).is_file())
        || (cfg!(unix)
            && ["/usr", "/opt", "/app", "/nix/store"]
                .iter()
                .any(|p| exe.starts_with(p)))
}

/// Langue choisie dans l'installateur Windows : dernière ligne `langue=fr` ou
/// `langue=en` du marqueur posé à côté de `exe`.
fn installer_language_of(exe: &Path) -> Option<LanguageChoice> {
    let marker = std::fs::read(exe.parent()?.join(INSTALLED_MARKER)).ok()?;
    String::from_utf8_lossy(&marker)
        .lines()
        .rev()
        .find_map(|line| match line.trim().strip_prefix("langue=")?.trim() {
            "fr" => Some(LanguageChoice::Fr),
            "en" => Some(LanguageChoice::En),
            _ => None,
        })
}

/// Langue de l'installateur pour l'exécutable en cours, lue une fois.
fn installer_language() -> Option<LanguageChoice> {
    static LANGUAGE: OnceLock<Option<LanguageChoice>> = OnceLock::new();
    *LANGUAGE.get_or_init(|| installer_language_of(&std::env::current_exe().ok()?))
}

/// Le dossier `dir` accepte-t-il l'écriture ? (essai avec un fichier aussitôt effacé)
fn writable(dir: &Path) -> bool {
    static NEXT_PROBE: AtomicUsize = AtomicUsize::new(0);
    for _ in 0..16 {
        let id = NEXT_PROBE.fetch_add(1, Ordering::Relaxed);
        let probe = dir.join(format!(".scandisk-essai-{}-{id}", std::process::id()));
        match std::fs::File::create_new(&probe) {
            Ok(file) => {
                drop(file);
                return std::fs::remove_file(probe).is_ok();
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(_) => return false,
        }
    }
    false
}

/// Fichier de préférences en mode portable : à côté de l'exécutable, si celui-ci n'est pas
/// installé et que son dossier est modifiable.
fn portable_file() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    if is_installed(&exe) {
        return None;
    }
    let dir = exe.parent()?;
    let file = dir.join(PORTABLE_FILE_NAME);
    (file.is_file() || writable(dir)).then_some(file)
}

/// Emplacement des préférences, décidé une fois au lancement : (fichier, portable).
fn location() -> &'static (Option<PathBuf>, bool) {
    static LOCATION: OnceLock<(Option<PathBuf>, bool)> = OnceLock::new();
    LOCATION.get_or_init(|| match portable_file() {
        Some(file) => (Some(file), true),
        None => (standard_config_dir().map(|dir| dir.join(FILE_NAME)), false),
    })
}

/// Mode portable actif (préférences à côté de l'exécutable).
pub fn is_portable() -> bool {
    location().1
}

/// Fichier de préférences en vigueur.
fn prefs_file() -> Option<PathBuf> {
    location().0.clone()
}

/// Journal des plantages, à côté des préférences : `crash.log` dans le dossier du système,
/// `scandisk-crash.log` à côté de l'exécutable en mode portable.
pub fn crash_log() -> Option<PathBuf> {
    let name = if is_portable() {
        "scandisk-crash.log"
    } else {
        "crash.log"
    };
    prefs_file().map(|file| file.with_file_name(name))
}

/// Mémoire des annonces de nouvelles versions, à côté des préférences.
pub fn updates_file() -> Option<PathBuf> {
    prefs_file().map(|file| updates_beside(&file))
}

fn updates_beside(prefs: &Path) -> PathBuf {
    let portable = prefs
        .file_name()
        .is_some_and(|name| name == PORTABLE_FILE_NAME);
    prefs.with_file_name(if portable {
        "scandisk-avis.json"
    } else {
        "avis.json"
    })
}

/// Attend son tour entre les fenêtres de ScanDisk, avec le verrou de la mémoire des annonces.
/// Rendu quand le fichier est fermé.
// File::lock (Rust 1.89) : déjà nécessaire à update-notice.
#[allow(clippy::incompatible_msrv)]
fn lock(prefs: &Path) -> std::io::Result<std::fs::File> {
    if let Some(dir) = prefs.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let file = std::fs::File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(updates_beside(prefs).with_extension("lock"))?;
    file.lock()?;
    Ok(file)
}

/// Des préférences existent déjà (celles-ci, ou celles d'une ancienne version portable) :
/// ScanDisk a déjà servi ici. À lire avant le premier enregistrement.
pub fn stored() -> bool {
    prefs_file().is_some_and(|file| {
        file.is_file()
            || (file.with_file_name(LEGACY_PORTABLE_MARKER).is_file()
                && file.with_file_name(FILE_NAME).is_file())
    })
}

fn standard_config_dir() -> Option<PathBuf> {
    if cfg!(windows) {
        std::env::var_os("APPDATA").map(|d| PathBuf::from(d).join("ScanDisk"))
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .filter(|d| !d.is_empty())
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
            .map(|d| d.join("scandisk"))
    }
}

impl Prefs {
    /// Préférences enregistrées, ou valeurs par défaut.
    pub fn load() -> Prefs {
        prefs_file()
            .map(|file| Prefs::load_from(&file))
            .unwrap_or_default()
    }

    /// Fichier illisible : valeurs par défaut, mais sans recherche de nouvelle version, car le
    /// choix de l'utilisateur n'est plus connu.
    pub fn load_from(path: &Path) -> Prefs {
        let bytes = std::fs::read(path).or_else(|error| {
            if error.kind() == std::io::ErrorKind::NotFound
                && path
                    .file_name()
                    .is_some_and(|name| name == PORTABLE_FILE_NAME)
                && path.with_file_name(LEGACY_PORTABLE_MARKER).is_file()
            {
                std::fs::read(path.with_file_name(FILE_NAME))
            } else {
                Err(error)
            }
        });
        if matches!(&bytes, Err(error) if error.kind() == std::io::ErrorKind::NotFound) {
            return Prefs::default();
        }
        bytes
            .ok()
            .and_then(|bytes| {
                // Un fichier retouché sous Windows (Bloc-notes, PowerShell 5) peut commencer
                // par la marque d'ordre des octets UTF-8, que serde_json refuse.
                let json = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes);
                serde_json::from_slice::<Prefs>(json).ok()
            })
            .map(Prefs::sanitized)
            .unwrap_or_else(|| Prefs {
                update_check: false,
                ..Prefs::default()
            })
    }

    /// Enregistre dans le dossier de configuration. `update_choice` : la vérification automatique
    /// a été cochée ou décochée dans cette fenêtre.
    pub fn save(&mut self, update_choice: bool) -> std::io::Result<()> {
        match prefs_file() {
            Some(file) => self.save_choice(&file, update_choice),
            None => Ok(()),
        }
    }

    /// Vérification automatique enregistrée ; `None` sans fichier.
    pub fn stored_update_check() -> Option<bool> {
        let file = prefs_file().filter(|file| file.is_file())?;
        Some(Prefs::load_from(&file).update_check)
    }

    /// Sans choix fait ici, celui du fichier l'emporte : une autre fenêtre a pu l'enregistrer
    /// depuis le démarrage de celle-ci. Un verrou sépare les fenêtres, de la lecture au
    /// remplacement. Verrou inutilisable (partage réseau qui n'en a pas, fichier refusé) : les
    /// autres préférences sont enregistrées quand même ; un choix fait ici reste à réessayer.
    fn save_choice(&mut self, path: &Path, update_choice: bool) -> std::io::Result<()> {
        let lock = lock(path);
        let mut saved = self.clone();
        if (!update_choice || lock.is_err()) && path.is_file() {
            saved.update_check = Prefs::load_from(path).update_check;
        }
        saved.save_to(path)?;
        if update_choice {
            lock?;
        } else {
            self.update_check = saved.update_check;
        }
        Ok(())
    }

    /// Écriture atomique : fichier temporaire puis renommage.
    pub fn save_to(&self, path: &Path) -> std::io::Result<()> {
        let dir = path
            .parent()
            .filter(|dir| !dir.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        std::fs::create_dir_all(dir)?;
        let json = serde_json::to_vec_pretty(self).map_err(std::io::Error::other)?;
        let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
        tmp.write_all(&json)?;
        tmp.as_file().sync_all()?;
        tmp.persist(path).map_err(|error| error.error)?;
        Ok(())
    }

    /// Ramène des valeurs aberrantes (fichier modifié à la main) dans des bornes sûres.
    fn sanitized(mut self) -> Prefs {
        if !self.zoom.is_finite() {
            self.zoom = 1.0;
        }
        self.zoom = self
            .zoom
            .clamp(crate::style::ZOOM_MIN, crate::style::ZOOM_MAX);
        if !self.treemap_ratio.is_finite() {
            self.treemap_ratio = 0.5;
        }
        self.treemap_ratio = self.treemap_ratio.clamp(0.15, 0.85);
        self.copy_usb = self.copy_usb.clamped(CopyRate::USB3);
        self.copy_network = self.copy_network.clamped(CopyRate::NETWORK_1G);
        // Préférences d'avant la 0.5.0 : l'interface n'existait qu'en français.
        if let Some(old) = self.legacy_duplicates_min_size.take()
            && let Some(bytes) = scandisk_core::units::parse_size_in(&old, Lang::Fr)
        {
            self.duplicates_min_bytes = bytes;
        }
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use scandisk_core::lang::scoped;

    fn temp_file(tag: &str) -> PathBuf {
        std::env::temp_dir()
            .join(format!("scandisk-prefs-{tag}-{}", std::process::id()))
            .join(FILE_NAME)
    }

    #[test]
    fn installed_or_portable() {
        let dir = temp_file("installe");
        let dir = dir.parent().expect("dossier").to_path_buf();
        std::fs::create_dir_all(&dir).expect("création");
        let exe = dir.join("scandisk.exe");
        assert!(!is_installed(&exe), "exécutable seul : portable");
        assert!(writable(&dir));
        assert!(
            !dir.join(".scandisk-essai-ecriture").exists(),
            "essai effacé"
        );
        std::fs::write(dir.join(INSTALLED_MARKER), b"").expect("écriture");
        assert!(is_installed(&exe), "marqueur de l'installateur");
        assert_eq!(installer_language_of(&exe), None, "marqueur sans langue");
        if cfg!(unix) {
            assert!(is_installed(Path::new("/usr/bin/scandisk")));
            assert!(!is_installed(Path::new("/srv/moi/scandisk")));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn installer_language_is_read_from_the_marker() {
        let dir = temp_file("installe-langue");
        let dir = dir.parent().expect("dossier").to_path_buf();
        std::fs::create_dir_all(&dir).expect("création");
        let exe = dir.join("scandisk.exe");
        assert_eq!(installer_language_of(&exe), None, "pas de marqueur");
        let marker = dir.join(INSTALLED_MARKER);
        let text = "Ce fichier est déposé par l'installateur.\r\n";
        for (content, expected) in [
            (format!("{text}\r\nlangue=en\r\n"), Some(LanguageChoice::En)),
            (format!("{text}langue=fr"), Some(LanguageChoice::Fr)),
            (
                format!("{text}langue=fr\r\n langue=en \r\n"),
                Some(LanguageChoice::En),
            ),
            (format!("{text}langue=de\r\n"), None),
            (format!("{text}langue=EN\r\nlangue=xx\r\n"), None),
        ] {
            std::fs::write(&marker, &content).expect("écriture");
            assert_eq!(installer_language_of(&exe), expected, "{content:?}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_choice_made_in_settings_wins_over_the_installer() {
        let prefs = Prefs {
            language: Some(LanguageChoice::Fr),
            ..Prefs::default()
        };
        assert_eq!(prefs.language_choice(), LanguageChoice::Fr);
        assert_eq!(prefs.ui_language(), Lang::Fr);
        let prefs = Prefs {
            language: Some(LanguageChoice::En),
            ..Prefs::default()
        };
        assert_eq!(prefs.ui_language(), Lang::En);
    }

    #[test]
    fn write_probe_preserves_existing_file() {
        let path = temp_file("sonde");
        let dir = path.parent().expect("dossier");
        std::fs::create_dir_all(dir).expect("création");
        let existing = dir.join(".scandisk-essai-ecriture");
        std::fs::write(&existing, b"ne pas effacer").expect("écriture");
        let can_write = writable(dir);
        let contents = std::fs::read(&existing);
        let remaining = std::fs::read_dir(dir).expect("dossier").count();
        std::fs::remove_dir_all(dir).expect("nettoyage");
        assert!(can_write);
        assert_eq!(contents.expect("fichier conservé"), b"ne pas effacer");
        assert_eq!(remaining, 1);
    }

    #[test]
    fn portable_update_reads_old_preferences_without_removing_them() {
        let legacy = temp_file("migration");
        let dir = legacy.parent().expect("dossier");
        let portable = dir.join(PORTABLE_FILE_NAME);
        let legacy_prefs = Prefs {
            theme: ThemeChoice::Dark,
            ..Prefs::default()
        };
        legacy_prefs
            .save_to(&legacy)
            .expect("anciennes préférences");
        assert_eq!(Prefs::load_from(&portable), Prefs::default());
        std::fs::write(dir.join(LEGACY_PORTABLE_MARKER), b"ancien marqueur").expect("marqueur");
        let migrated = Prefs::load_from(&portable);
        let current_prefs = Prefs {
            theme: ThemeChoice::Light,
            ..Prefs::default()
        };
        current_prefs
            .save_to(&portable)
            .expect("nouvelles préférences");
        let preferred = Prefs::load_from(&portable);
        let original = Prefs::load_from(&legacy);
        std::fs::remove_dir_all(dir).expect("nettoyage");
        assert_eq!(migrated, legacy_prefs);
        assert_eq!(preferred, current_prefs);
        assert_eq!(original, legacy_prefs);
    }

    #[test]
    fn recent_scans_keep_the_latest_first_without_duplicates() {
        let mut prefs = Prefs::default();
        for name in ["a", "b", "c", "b", "d", "e", "f"] {
            prefs.remember_scan(Path::new(name));
        }
        let names: Vec<_> = prefs
            .recent_scans
            .iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, ["f", "e", "d", "b", "c"]);
    }

    #[test]
    fn language_choice_is_saved_and_unknown_values_are_ignored() {
        let path = temp_file("langue");
        std::fs::create_dir_all(path.parent().expect("dossier")).expect("création");
        let prefs = Prefs {
            language: Some(LanguageChoice::En),
            zoom: 1.5,
            ..Prefs::default()
        };
        prefs.save_to(&path).expect("écriture");
        let saved = std::fs::read_to_string(&path).expect("lecture");
        assert!(saved.contains(r#""language": "en""#), "{saved}");
        let read = Prefs::load_from(&path);
        assert_eq!(read.language, Some(LanguageChoice::En));
        assert_eq!(read.ui_language(), Lang::En);
        std::fs::write(&path, r#"{"language": "de", "zoom": 1.5}"#).expect("écriture");
        let read = Prefs::load_from(&path);
        assert_eq!(read.language, None, "langue inconnue ignorée");
        assert_eq!(read.zoom, 1.5, "les autres préférences restent");
        std::fs::write(&path, r#"{"zoom": 1.5}"#).expect("écriture");
        assert_eq!(
            Prefs::load_from(&path).language,
            None,
            "préférences d'avant la 0.5.0"
        );
        assert_eq!(LanguageChoice::Fr.resolve(), Lang::Fr);
        std::fs::remove_dir_all(path.parent().expect("dossier")).expect("nettoyage");
    }

    #[test]
    fn duplicate_threshold_is_stored_in_bytes_and_old_text_is_migrated() {
        let path = temp_file("seuil");
        std::fs::create_dir_all(path.parent().expect("dossier")).expect("création");
        let _en = scoped(Lang::En);
        for (old, bytes) in [
            ("10 Mio", 10 << 20),
            ("1,5 Go", 1_500_000_000),
            ("1 000 Ko", 1_000_000),
            ("douze", 1 << 20),
        ] {
            let json = format!(r#"{{"duplicates_min_size": "{old}", "zoom": 1.5}}"#);
            std::fs::write(&path, json).expect("écriture");
            let read = Prefs::load_from(&path);
            assert_eq!(read.duplicates_min_bytes, bytes, "{old}");
            assert_eq!(read.legacy_duplicates_min_size, None);
            read.save_to(&path).expect("écriture");
            let saved = std::fs::read_to_string(&path).expect("lecture");
            assert!(!saved.contains("duplicates_min_size"), "{saved}");
            assert_eq!(Prefs::load_from(&path).duplicates_min_bytes, bytes);
        }
        std::fs::remove_dir_all(path.parent().expect("dossier")).expect("nettoyage");
    }

    #[test]
    fn round_trip_and_defaults() {
        let path = temp_file("roundtrip");
        assert_eq!(Prefs::load_from(&path), Prefs::default(), "fichier absent");
        let prefs = Prefs {
            theme: ThemeChoice::Light,
            zoom: 1.4,
            decimal_units: true,
            show_size_map: true,
            show_chart: false,
            duplicates_min_bytes: 10 << 20,
            seen_version: Some("0.2.1".into()),
            ..Prefs::default()
        };
        prefs.save_to(&path).expect("écriture");
        assert_eq!(Prefs::load_from(&path), prefs);
        let _ = std::fs::remove_dir_all(path.parent().expect("dossier"));
    }

    /// Deux fenêtres ouvertes : la case décochée dans l'une n'est pas recochée par l'autre.
    #[test]
    fn a_second_window_never_restores_the_update_check() {
        let path = temp_file("deux-fenetres");
        Prefs::default().save_to(&path).expect("écriture");
        let (mut first, mut second) = (Prefs::load_from(&path), Prefs::load_from(&path));
        first.update_check = false;
        first.save_choice(&path, true).expect("écriture");
        second.zoom = 1.5;
        second.save_choice(&path, false).expect("écriture");
        let stored = Prefs::load_from(&path);
        assert!(!stored.update_check && !second.update_check);
        assert_eq!(stored.zoom, 1.5);
        second.update_check = true;
        second.save_choice(&path, true).expect("écriture");
        assert!(Prefs::load_from(&path).update_check, "choix fait ici");
        // Enregistrements simultanés : quel que soit l'ordre, le choix fait dans une fenêtre reste.
        for _ in 0..50 {
            Prefs::default().save_to(&path).expect("écriture");
            let (mut first, mut second) = (Prefs::load_from(&path), Prefs::load_from(&path));
            first.update_check = false;
            std::thread::scope(|scope| {
                scope.spawn(|| first.save_choice(&path, true).expect("écriture"));
                scope.spawn(|| second.save_choice(&path, false).expect("écriture"));
            });
            assert!(!Prefs::load_from(&path).update_check);
        }
        std::fs::remove_dir_all(path.parent().expect("dossier")).expect("nettoyage");
    }

    /// Un dossier à la place du verrou : seul le choix de la vérification automatique échoue.
    #[test]
    fn an_unusable_lock_only_blocks_the_update_choice() {
        let path = temp_file("verrou-inutilisable");
        let mut prefs = Prefs::default();
        prefs.save_to(&path).expect("écriture");
        std::fs::create_dir(updates_beside(&path).with_extension("lock")).expect("dossier");
        prefs.zoom = 1.5;
        prefs.save_choice(&path, false).expect("écriture");
        assert_eq!(Prefs::load_from(&path).zoom, 1.5);
        prefs.zoom = 1.7;
        prefs.update_check = false;
        prefs
            .save_choice(&path, true)
            .expect_err("choix non enregistré");
        let stored = Prefs::load_from(&path);
        assert_eq!(stored.zoom, 1.7);
        assert!(stored.update_check, "choix du fichier gardé");
        assert!(!prefs.update_check, "choix d'ici gardé, à réessayer");
        std::fs::remove_dir_all(path.parent().expect("dossier")).expect("nettoyage");
    }

    #[test]
    fn save_replaces_preferences_without_touching_an_existing_temporary_file() {
        let path = temp_file("ecriture-exclusive");
        let dir = path.parent().expect("dossier");
        Prefs::default()
            .save_to(&path)
            .expect("première sauvegarde");
        let existing = path.with_extension("json.tmp");
        let original = b"fichier d'une autre instance";
        std::fs::write(&existing, original).expect("écriture");

        let updated = Prefs {
            theme: ThemeChoice::Dark,
            ..Prefs::default()
        };
        updated.save_to(&path).expect("seconde sauvegarde");

        let current = Prefs::load_from(&path);
        let preserved = std::fs::read(&existing);
        let remaining = std::fs::read_dir(dir).expect("dossier").count();
        std::fs::remove_dir_all(dir).expect("nettoyage");
        assert_eq!(current, updated);
        assert_eq!(preserved.expect("temporaire conservé"), original);
        assert_eq!(remaining, 2);
    }

    #[test]
    fn preferences_saved_with_a_utf8_bom_are_read() {
        let path = temp_file("bom");
        std::fs::create_dir_all(path.parent().expect("dossier")).expect("création");
        std::fs::write(
            &path,
            b"\xEF\xBB\xBF{\"theme\":\"dark\",\"seen_version\":\"9.9.9\"}",
        )
        .expect("écriture");
        let prefs = Prefs::load_from(&path);
        assert_eq!(prefs.theme, ThemeChoice::Dark);
        assert_eq!(prefs.seen_version.as_deref(), Some("9.9.9"));
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn broken_or_partial_files_fall_back_to_defaults() {
        let path = temp_file("broken");
        std::fs::create_dir_all(path.parent().expect("dossier")).expect("création");
        std::fs::write(&path, b"{ pas du json").expect("écriture");
        let unreadable = Prefs {
            update_check: false,
            ..Prefs::default()
        };
        assert_eq!(Prefs::load_from(&path), unreadable);
        std::fs::write(&path, br#"{ "theme": "dark", "zoom": 99.0 }"#).expect("écriture");
        let prefs = Prefs::load_from(&path);
        assert_eq!(prefs.theme, ThemeChoice::Dark);
        assert_eq!(
            prefs.zoom,
            crate::style::ZOOM_MAX,
            "zoom ramené dans les bornes"
        );
        assert!(!prefs.show_size_map, "valeur manquante : défaut");
        assert!(prefs.show_chart, "valeur manquante : défaut");
        assert!(prefs.update_check, "valeur manquante : défaut");
        std::fs::write(
            &path,
            br#"{ "copy_usb": { "mb_per_s": 0.0, "ms_per_file": 1e13 }, "copy_network": { "mb_per_s": 1e9, "ms_per_file": -5.0 } }"#,
        )
        .expect("écriture");
        let prefs = Prefs::load_from(&path);
        assert_eq!(
            (prefs.copy_usb.mb_per_s, prefs.copy_usb.ms_per_file),
            (1.0, 1000.0)
        );
        assert_eq!(
            (prefs.copy_network.mb_per_s, prefs.copy_network.ms_per_file),
            (10_000.0, 0.0),
            "débits ramenés dans les bornes"
        );
        std::fs::write(&path, br#"{ "show_treemap": true }"#).expect("écriture");
        assert!(
            !Prefs::load_from(&path).show_size_map,
            "ancienne clé ignorée : carte masquée"
        );
        let _ = std::fs::remove_dir_all(path.parent().expect("dossier"));
    }
}
