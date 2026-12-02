//! Disque qui contient le dossier analysé : capacité, espace utilisé et libre, affichés
//! dans la ligne de résumé (barre d'occupation) et dans l'anneau (espace libre).

use std::path::{Path, PathBuf};

use scandisk_core::platform::{self, Space, Volume};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiskInfo {
    /// Point de montage (Linux) ou lecteur (Windows), par exemple `C:\`.
    pub mount: PathBuf,
    pub space: Space,
    /// L'analyse porte sur le disque entier (et pas sur un de ses dossiers).
    pub whole: bool,
}

impl DiskInfo {
    /// Disque contenant `root` : le volume dont le point de montage est le plus long
    /// préfixe de `root`. `None` si l'espace du disque n'a pas pu être lu.
    pub fn of(root: &Path) -> Option<DiskInfo> {
        let space = platform::space_of_path(root)?;
        let volumes = platform::list_volumes();
        let mount = containing_mount(&volumes, root)
            .unwrap_or_else(|| root.ancestors().last().unwrap_or(root).to_path_buf());
        Some(DiskInfo {
            whole: mount == root,
            mount,
            space,
        })
    }

    pub fn used(&self) -> u64 {
        self.space.total.saturating_sub(self.space.free)
    }
}

/// Point de montage le plus long qui contient `root`.
fn containing_mount(volumes: &[Volume], root: &Path) -> Option<PathBuf> {
    volumes
        .iter()
        .map(|v| &v.mount_point)
        .filter(|m| root.starts_with(m))
        .max_by_key(|m| m.components().count())
        .cloned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use scandisk_core::platform::VolumeKind;

    fn volume(mount: &str) -> Volume {
        Volume {
            mount_point: PathBuf::from(mount),
            label: String::new(),
            fs_type: String::new(),
            kind: VolumeKind::Fixed,
            space: None,
        }
    }

    #[test]
    fn longest_mount_point_wins() {
        let volumes = [volume("/"), volume("/home"), volume("/mnt/data")];
        let mount = |p: &str| containing_mount(&volumes, Path::new(p));
        assert_eq!(mount("/home/moi/Documents"), Some(PathBuf::from("/home")));
        assert_eq!(mount("/home"), Some(PathBuf::from("/home")));
        assert_eq!(mount("/usr"), Some(PathBuf::from("/")));
        // « /homes » n'est pas sous « /home » : comparaison par composants.
        assert_eq!(mount("/homes"), Some(PathBuf::from("/")));
    }
}
