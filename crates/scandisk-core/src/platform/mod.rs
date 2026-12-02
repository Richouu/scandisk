//! Code spécifique au système d'exploitation, isolé derrière `#[cfg]`.
//!
//! Chaque implémentation expose la même interface :
//! - [`VolumeCtx`] : informations sur le volume scanné (taille de cluster…) ;
//! - `file_info` : tailles logique/allouée et identité d'un fichier ;
//! - `dir_id` : identité d'un dossier (détection des boucles quand on suit les liens) ;
//! - `device_id` : identifiant du système de fichiers d'un élément ;
//! - `mount_table` : points de montage connus et montages réseau ;
//! - `default_excluded` : dossiers ignorés par défaut ;
//! - `modified_secs` : date de modification en secondes Unix ;
//! - `list_volumes` : volumes montés / lecteurs, avec leur espace total et libre ;
//! - `machine` : nom de l'ordinateur et session de l'utilisateur ;
//! - `work_area` : écran d'une fenêtre (Windows ; inconnu ailleurs).

#[cfg(unix)]
mod unix;
#[cfg(unix)]
pub use unix::*;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::*;

use std::collections::HashSet;
use std::path::PathBuf;

/// Identité stable d'un fichier sur la machine : `(dev, ino)` sous Unix,
/// `(numéro de série du volume, index de fichier)` sous Windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FileId {
    pub volume: u64,
    pub index: u64,
}

/// Résultat de la lecture des métadonnées d'un fichier.
#[derive(Debug, Clone, Copy, Default)]
pub struct FileInfo {
    /// Taille logique (contenu du fichier).
    pub logical: u64,
    /// Taille réellement allouée sur le disque.
    pub allocated: u64,
    /// Identité du fichier, si on a pu l'obtenir.
    pub id: Option<FileId>,
    /// Nombre de liens durs vers ce fichier (1 si inconnu).
    pub links: u32,
    /// Fichier « à la demande » dont le contenu n'est pas présent localement.
    pub cloud: bool,
}

/// Table des montages lue au démarrage du scan.
#[derive(Debug, Clone, Default)]
pub struct MountTable {
    /// Tous les points de montage connus. `None` si la table est indisponible : on se
    /// rabat alors sur la comparaison des identifiants de périphérique.
    pub mount_points: Option<HashSet<PathBuf>>,
    /// Points de montage de systèmes de fichiers réseau (jamais traversés par défaut).
    pub network: HashSet<PathBuf>,
}

/// Nature d'un volume.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VolumeKind {
    Fixed,
    Removable,
    Network,
    Optical,
    Other,
}

/// Espace d'un volume, en octets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Space {
    pub total: u64,
    /// Espace disponible pour l'utilisateur courant.
    pub free: u64,
}

/// Volume monté (Linux) ou lecteur (Windows) proposé à l'analyse.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Volume {
    pub mount_point: PathBuf,
    /// Nom du volume (Windows) ou périphérique source (Linux).
    pub label: String,
    pub fs_type: String,
    pub kind: VolumeKind,
    /// `None` si l'espace n'a pas pu être lu (ou volume réseau non interrogé).
    pub space: Option<Space>,
}

/// Rectangle du bureau en pixels physiques : gauche, haut, largeur, hauteur.
pub type ScreenRect = [i32; 4];

/// Arrondit `size` au multiple supérieur de `unit` (unit = 0 : inchangé).
pub fn round_up(size: u64, unit: u64) -> u64 {
    if unit == 0 {
        return size;
    }
    size.div_ceil(unit).saturating_mul(unit)
}

#[cfg(test)]
mod tests {
    use super::round_up;

    #[test]
    fn rounding() {
        assert_eq!(round_up(0, 4096), 0);
        assert_eq!(round_up(1, 4096), 4096);
        assert_eq!(round_up(4096, 4096), 4096);
        assert_eq!(round_up(4097, 4096), 8192);
        assert_eq!(round_up(7, 0), 7);
    }
}
