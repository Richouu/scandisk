//! Préférences mémorisées entre deux lancements, dans le dossier de configuration
//! standard du système :
//! - Linux : `$XDG_CONFIG_HOME/scandisk/preferences.json` (par défaut `~/.config/…`) ;
//! - Windows : `%APPDATA%\ScanDisk\preferences.json` ;
//! - **mode portable** : si un fichier `portable.txt` se trouve à côté de l'exécutable
//!   (archive portable, clé USB), les préférences sont enregistrées dans ce même dossier
//!   et rien n'est écrit sur l'ordinateur.
//!
//! Format JSON lisible. Un fichier absent, illisible ou incomplet ne bloque jamais le
//! démarrage : les valeurs manquantes reprennent leur valeur par défaut.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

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

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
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
    /// Diagramme circulaire à droite de l'arborescence, et son mode (types de fichiers
    /// plutôt que dossiers).
    pub show_chart: bool,
    pub chart_types: bool,
    pub treemap_ratio: f32,
    pub duplicates_min_size: String,
    /// Rapports HTML et PDF : arborescence complète, et avec les fichiers.
    pub export_full_tree: bool,
    pub export_with_files: bool,
}

impl Default for Prefs {
    fn default() -> Prefs {
        Prefs {
            theme: ThemeChoice::System,
            zoom: 1.0,
            decimal_units: false,
            allocated_basis: false,
            follow_links: false,
            cross_mounts: false,
            fast_ntfs: true,
            show_size_map: false,
            show_chart: true,
            chart_types: false,
            treemap_ratio: 0.5,
            duplicates_min_size: "1 Mio".to_string(),
            export_full_tree: true,
            export_with_files: false,
        }
    }
}

/// Fichier qui active le mode portable quand il est à côté de l'exécutable.
pub const PORTABLE_MARKER: &str = "portable.txt";

/// Dossier de l'exécutable s'il contient le marqueur du mode portable.
pub fn portable_dir() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    dir.join(PORTABLE_MARKER)
        .is_file()
        .then(|| dir.to_path_buf())
}

/// Dossier de configuration de ScanDisk (sans le créer) : celui de l'exécutable en mode
/// portable, sinon le dossier standard du système.
pub fn config_dir() -> Option<PathBuf> {
    portable_dir().or_else(standard_config_dir)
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
        config_dir()
            .map(|dir| Prefs::load_from(&dir.join(FILE_NAME)))
            .unwrap_or_default()
    }

    pub fn load_from(path: &Path) -> Prefs {
        std::fs::read(path)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Prefs>(&bytes).ok())
            .map(Prefs::sanitized)
            .unwrap_or_default()
    }

    /// Enregistre dans le dossier de configuration (erreurs ignorées : les préférences
    /// ne doivent jamais gêner l'utilisation).
    pub fn save(&self) {
        if let Some(dir) = config_dir() {
            let _ = self.save_to(&dir.join(FILE_NAME));
        }
    }

    /// Écriture atomique : fichier temporaire puis renommage.
    pub fn save_to(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let json = serde_json::to_vec_pretty(self).map_err(std::io::Error::other)?;
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, json)?;
        std::fs::rename(&tmp, path)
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
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_file(tag: &str) -> PathBuf {
        std::env::temp_dir()
            .join(format!("scandisk-prefs-{tag}-{}", std::process::id()))
            .join(FILE_NAME)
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
            duplicates_min_size: "10 Mio".into(),
            ..Prefs::default()
        };
        prefs.save_to(&path).expect("écriture");
        assert_eq!(Prefs::load_from(&path), prefs);
        let _ = std::fs::remove_dir_all(path.parent().expect("dossier"));
    }

    #[test]
    fn broken_or_partial_files_fall_back_to_defaults() {
        let path = temp_file("broken");
        std::fs::create_dir_all(path.parent().expect("dossier")).expect("création");
        std::fs::write(&path, b"{ pas du json").expect("écriture");
        assert_eq!(Prefs::load_from(&path), Prefs::default());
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
        std::fs::write(&path, br#"{ "show_treemap": true }"#).expect("écriture");
        assert!(
            !Prefs::load_from(&path).show_size_map,
            "ancienne clé ignorée : carte masquée"
        );
        let _ = std::fs::remove_dir_all(path.parent().expect("dossier"));
    }
}
