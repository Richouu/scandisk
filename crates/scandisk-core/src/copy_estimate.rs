//! Durée estimée d'une copie (écran « Migration », D4) : le volume au débit du support,
//! plus un coût fixe par fichier (ouverture, création, métadonnées), qui l'emporte pour
//! les petits fichiers.

use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::model::{NodeId, Tree};
use crate::text;

/// Débit d'un support de copie : mégaoctets (10⁶ octets) par seconde, et coût fixe par
/// fichier en millisecondes.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CopyRate {
    pub mb_per_s: f64,
    pub ms_per_file: f64,
}

impl CopyRate {
    /// Clé USB 3 : 100 Mo/s, et 10 ms par fichier (une clé crée lentement ses fichiers).
    pub const USB3: CopyRate = CopyRate {
        mb_per_s: 100.0,
        ms_per_file: 10.0,
    };
    /// Réseau à 1 Gbit/s : 100 Mo/s utiles, et 5 ms par fichier (échanges SMB).
    pub const NETWORK_1G: CopyRate = CopyRate {
        mb_per_s: 100.0,
        ms_per_file: 5.0,
    };

    /// Bornes des réglages, en Mo/s et en ms par fichier (fenêtre et lecture des
    /// préférences).
    pub const MB_PER_S: std::ops::RangeInclusive<f64> = 1.0..=10_000.0;
    pub const MS_PER_FILE: std::ops::RangeInclusive<f64> = 0.0..=1000.0;

    /// Valeurs ramenées dans les bornes ; une valeur non finie reprend celle de `default`.
    pub fn clamped(self, default: CopyRate) -> CopyRate {
        let clamp = |value: f64, fallback: f64, range: &std::ops::RangeInclusive<f64>| {
            let value = if value.is_finite() { value } else { fallback };
            value.clamp(*range.start(), *range.end())
        };
        CopyRate {
            mb_per_s: clamp(self.mb_per_s, default.mb_per_s, &Self::MB_PER_S),
            ms_per_file: clamp(self.ms_per_file, default.ms_per_file, &Self::MS_PER_FILE),
        }
    }

    /// Durée de copie de `volume`. Un débit nul ou négatif compte pour 0,1 Mo/s ; une durée
    /// hors de portée (valeurs aberrantes) vaut `Duration::MAX` au lieu de paniquer.
    pub fn duration(self, volume: Volume) -> Duration {
        let bytes_per_s = self.mb_per_s.max(0.1) * 1e6;
        let secs = volume.bytes as f64 / bytes_per_s
            + volume.files as f64 * self.ms_per_file.max(0.0) / 1000.0;
        Duration::try_from_secs_f64(secs).unwrap_or(Duration::MAX)
    }
}

/// Volume à copier : octets (taille logique, celle que la copie transfère), fichiers et
/// dossiers.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Volume {
    pub bytes: u64,
    pub files: u64,
    pub dirs: u64,
}

/// Volume des éléments `ids` et de tout leur contenu. Les doublons de liens durs ne
/// comptent pas, comme dans les totaux affichés.
pub fn volume(tree: &Tree, ids: impl IntoIterator<Item = NodeId>) -> Volume {
    ids.into_iter()
        .map(|id| tree.get(id))
        .filter(|node| node.counts_toward_totals())
        .fold(Volume::default(), |total, node| {
            let (files, dirs) = if node.is_dir() {
                (u64::from(node.files), 1 + u64::from(node.dirs))
            } else {
                (1, 0)
            };
            Volume {
                bytes: total.bytes + node.logical,
                files: total.files + files,
                dirs: total.dirs + dirs,
            }
        })
}

/// Durée d'une copie, arrondie à la minute supérieure : « moins d'une minute »,
/// « 12 min », « 2 h 05 », « 3 j 4 h ».
pub fn format_copy_time(duration: Duration) -> String {
    let secs = duration.as_secs_f64();
    if secs < 60.0 {
        return text::COPY_TIME_UNDER_A_MINUTE.get().to_string();
    }
    let minutes = (secs / 60.0).ceil() as u64;
    match (minutes / 60, minutes % 60) {
        (0, m) => format!("{m} min"),
        (h, m) if h < 24 => format!("{h} h {m:02}"),
        (h, m) => {
            let hours = h + u64::from(m > 0);
            match hours % 24 {
                0 => format!("{} j", hours / 24),
                rest => format!("{} j {rest} h", hours / 24),
            }
        }
    }
}

/// Nombre d'un réglage de débit : « 100 », « 12,5 ».
pub fn format_number(value: f64) -> String {
    if value.fract() == 0.0 {
        format!("{value:.0}")
    } else {
        crate::units::decimal_point(format!("{value:.1}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CancelToken, Progress, ScanOptions, scan};
    use std::fs;

    #[test]
    fn copy_time_adds_the_cost_of_each_file_to_the_transfer() {
        let ten_gb = Volume {
            bytes: 10_000_000_000,
            files: 0,
            dirs: 0,
        };
        assert_eq!(CopyRate::USB3.duration(ten_gb), Duration::from_secs(100));
        let many_small = Volume {
            bytes: 0,
            files: 100_000,
            dirs: 0,
        };
        assert_eq!(
            CopyRate::USB3.duration(many_small),
            Duration::from_secs(1000)
        );
        assert_eq!(
            CopyRate::NETWORK_1G.duration(many_small),
            Duration::from_secs(500)
        );
        let stalled = CopyRate {
            mb_per_s: 0.0,
            ms_per_file: -3.0,
        };
        assert_eq!(
            stalled.duration(Volume {
                bytes: 100_000,
                files: 5,
                dirs: 0
            }),
            Duration::from_secs(1)
        );
    }

    #[test]
    fn absurd_rates_never_panic() {
        let volume = Volume {
            bytes: u64::MAX,
            files: u64::MAX,
            dirs: 0,
        };
        let absurd = CopyRate {
            mb_per_s: 0.0,
            ms_per_file: 1e300,
        };
        assert_eq!(absurd.duration(volume), Duration::MAX);
        let nan = CopyRate {
            mb_per_s: f64::NAN,
            ms_per_file: f64::NAN,
        };
        let _ = nan.duration(volume);
        assert_eq!(
            CopyRate {
                mb_per_s: 0.0,
                ms_per_file: 1e13
            }
            .clamped(CopyRate::USB3),
            CopyRate {
                mb_per_s: 1.0,
                ms_per_file: 1000.0
            }
        );
        assert_eq!(nan.clamped(CopyRate::USB3), CopyRate::USB3);
    }

    #[test]
    fn copy_times_read_like_a_schedule() {
        let t = |secs| format_copy_time(Duration::from_secs(secs));
        assert_eq!(t(59), text::COPY_TIME_UNDER_A_MINUTE.get());
        assert_eq!(t(60), "1 min");
        assert_eq!(t(61), "2 min");
        assert_eq!(t(3_599), "1 h 00");
        assert_eq!(t(7_500), "2 h 05");
        assert_eq!(t(86_400), "1 j");
        assert_eq!(t(86_400 * 3 + 3_600 * 4), "3 j 4 h");
        assert_eq!(t(86_400 + 60), "1 j 1 h");
        assert_eq!(format_number(100.0), "100");
        assert_eq!(format_number(12.5), "12,5");
    }

    #[test]
    fn volume_counts_files_and_folders_of_the_chosen_items() {
        let dir = std::env::temp_dir().join(format!("scandisk-volume-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("Photos/2024")).expect("création");
        fs::write(dir.join("Photos/2024/a.jpg"), vec![1u8; 3000]).expect("écriture");
        fs::write(dir.join("Photos/b.jpg"), vec![1u8; 2000]).expect("écriture");
        fs::write(dir.join("notes.txt"), vec![1u8; 100]).expect("écriture");
        let tree = scan(
            &dir,
            &ScanOptions::default(),
            &CancelToken::default(),
            &Progress::default(),
        )
        .expect("analyse")
        .tree;
        let child = |name: &str| {
            tree.children(NodeId::ROOT)
                .find(|&id| tree.get(id).name() == name)
                .expect("élément")
        };
        assert_eq!(
            volume(&tree, [child("Photos")]),
            Volume {
                bytes: 5000,
                files: 2,
                dirs: 2
            }
        );
        assert_eq!(
            volume(&tree, [child("Photos"), child("notes.txt")]),
            Volume {
                bytes: 5100,
                files: 3,
                dirs: 2
            }
        );
        assert_eq!(volume(&tree, []), Volume::default());
        let _ = fs::remove_dir_all(&dir);
    }
}
