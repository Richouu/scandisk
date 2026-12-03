//! Disque qui contient le dossier analysé : capacité, espace utilisé et libre, affichés
//! dans la ligne de résumé (barre d'occupation) et dans l'anneau (espace libre).

use std::path::{Path, PathBuf};

use scandisk_core::platform::{self, Space, Volume, VolumeKind};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiskInfo {
    /// Point de montage (Linux) ou lecteur (Windows), par exemple `C:\`.
    pub mount: PathBuf,
    pub space: Space,
    /// L'analyse porte sur le disque entier (et pas sur un de ses dossiers).
    pub whole: bool,
    /// Partage réseau : `mount` est la racine du partage, et seul l'espace libre annoncé
    /// par le serveur a un sens (son volume contient bien d'autres choses).
    pub network: bool,
}

impl DiskInfo {
    /// Disque contenant `root` : le volume dont le point de montage est le plus long
    /// préfixe de `root`, ou le partage réseau. `None` si l'espace n'a pas pu être lu.
    pub fn of(root: &Path) -> Option<DiskInfo> {
        let space = platform::space_of_path(root)?;
        Some(DiskInfo::describe(root, &platform::list_volumes(), space))
    }

    fn describe(root: &Path, volumes: &[Volume], space: Space) -> DiskInfo {
        let volume = containing_volume(volumes, root);
        let network = on_network(root, volumes);
        let mount = platform::network_root(root)
            .or_else(|| volume.map(|v| v.mount_point.clone()))
            .unwrap_or_else(|| root.ancestors().last().unwrap_or(root).to_path_buf());
        DiskInfo {
            whole: mount == root,
            mount,
            space,
            network,
        }
    }

    pub fn used(&self) -> u64 {
        self.space.total.saturating_sub(self.space.free)
    }
}

/// `root` est sur un partage réseau : reconnu à son chemin (`\\serveur\partage`, gvfs,
/// kio-fuse) ou à son volume (lecteur réseau, montage NFS ou CIFS).
pub fn is_network(root: &Path) -> bool {
    on_network(root, &platform::list_volumes())
}

fn on_network(root: &Path, volumes: &[Volume]) -> bool {
    platform::network_root(root).is_some()
        || containing_volume(volumes, root).is_some_and(|v| v.kind == VolumeKind::Network)
}

/// Volume au point de montage le plus long qui contient `root`.
fn containing_volume<'a>(volumes: &'a [Volume], root: &Path) -> Option<&'a Volume> {
    volumes
        .iter()
        .filter(|v| root.starts_with(&v.mount_point))
        .max_by_key(|v| v.mount_point.components().count())
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn network_shares_are_described_as_such() {
        let mut nas = volume("/mnt/nas");
        nas.kind = VolumeKind::Network;
        let volumes = [volume("/"), nas];
        let space = Space {
            total: 1000,
            free: 400,
        };
        let describe = |p: &str| DiskInfo::describe(Path::new(p), &volumes, space);
        let local = describe("/home/moi");
        assert!(!local.network && !local.whole);
        assert_eq!(local.mount, PathBuf::from("/"));
        let mounted = describe("/mnt/nas/photos");
        assert!(mounted.network && !mounted.whole);
        assert_eq!(mounted.mount, PathBuf::from("/mnt/nas"));
        let gvfs = describe("/run/user/1000/gvfs/smb-share:server=nas,share=photos");
        assert!(gvfs.network && gvfs.whole, "partage entier");
        let unc = describe(r"\\serveur\Partage\Compta");
        assert!(unc.network && !unc.whole);
        assert_eq!(unc.mount, PathBuf::from(r"\\serveur\Partage"));
    }

    #[test]
    fn longest_mount_point_wins() {
        let volumes = [volume("/"), volume("/home"), volume("/mnt/data")];
        let mount =
            |p: &str| containing_volume(&volumes, Path::new(p)).map(|v| v.mount_point.clone());
        assert_eq!(mount("/home/moi/Documents"), Some(PathBuf::from("/home")));
        assert_eq!(mount("/home"), Some(PathBuf::from("/home")));
        assert_eq!(mount("/usr"), Some(PathBuf::from("/")));
        // « /homes » n'est pas sous « /home » : comparaison par composants.
        assert_eq!(mount("/homes"), Some(PathBuf::from("/")));
    }
}
