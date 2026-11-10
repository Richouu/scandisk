//! Implémentation Unix (Linux en priorité).

use std::collections::HashSet;
use std::fs::{DirEntry, Metadata};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use super::{FileId, FileInfo, MountTable};

/// Taille d'un bloc pour `st_blocks` (toujours 512 octets, quelle que soit la taille de
/// bloc du système de fichiers).
const ST_BLOCK_SIZE: u64 = 512;

/// Rien de spécifique au volume sous Unix : `st_blocks` donne directement l'allocation.
#[derive(Debug, Clone, Copy, Default)]
pub struct VolumeCtx;

impl VolumeCtx {
    pub fn for_root(_root: &Path) -> VolumeCtx {
        VolumeCtx
    }
}

fn id_of(meta: &Metadata) -> FileId {
    FileId {
        volume: meta.dev(),
        index: meta.ino(),
    }
}

/// Tailles et identité d'un fichier à partir de ses métadonnées (`lstat` ou `stat`).
/// `meta` vient déjà de `stat` si le lien est suivi (`_follow`), de `lstat` sinon.
pub fn file_info(_ctx: &VolumeCtx, _entry: &DirEntry, meta: &Metadata, _follow: bool) -> FileInfo {
    FileInfo {
        logical: meta.len(),
        allocated: meta.blocks().saturating_mul(ST_BLOCK_SIZE),
        id: Some(id_of(meta)),
        links: u32::try_from(meta.nlink()).unwrap_or(u32::MAX),
        cloud: false,
    }
}

/// Identité d'un dossier (métadonnées déjà obtenues en suivant le lien).
pub fn dir_id(_path: &Path, meta: &Metadata) -> Option<FileId> {
    Some(id_of(meta))
}

/// Identifiant du système de fichiers contenant l'élément.
pub fn device_id(_path: &Path, meta: &Metadata) -> Option<u64> {
    Some(meta.dev())
}

/// Date de modification en secondes Unix.
pub fn modified_secs(meta: &Metadata) -> Option<i64> {
    Some(meta.mtime())
}

/// Pseudo-systèmes de fichiers ignorés par défaut sous Linux.
pub fn default_excluded() -> Vec<PathBuf> {
    if cfg!(target_os = "linux") {
        ["/proc", "/sys", "/dev", "/run"]
            .iter()
            .map(PathBuf::from)
            .collect()
    } else {
        Vec::new()
    }
}

/// Types de systèmes de fichiers considérés comme réseau.
const NETWORK_FS: &[&str] = &[
    "nfs",
    "nfs4",
    "cifs",
    "smb3",
    "smbfs",
    "ncpfs",
    "afs",
    "9p",
    "ceph",
    "glusterfs",
    "lustre",
    "davfs",
    "fuse.sshfs",
    "fuse.rclone",
    "fuse.davfs2",
    "fuse.glusterfs",
    "fuse.s3fs",
    "fuse.gcsfuse",
];

/// Lit la table des montages (`/proc/self/mountinfo`). Hors Linux ou en cas d'échec,
/// renvoie une table vide qui fait retomber sur la comparaison `st_dev`.
pub fn mount_table() -> MountTable {
    match std::fs::read("/proc/self/mountinfo") {
        Ok(content) => parse_mountinfo(&content),
        Err(_) => MountTable::default(),
    }
}

/// Analyse le contenu de `mountinfo` (format décrit dans `proc(5)`).
pub fn parse_mountinfo(content: &[u8]) -> MountTable {
    let mut mount_points = HashSet::new();
    let mut network = HashSet::new();
    for line in content.split(|&b| b == b'\n') {
        let fields: Vec<&[u8]> = line.split(|&b| b == b' ').collect();
        let (Some(mount_point), Some(sep)) =
            (fields.get(4), fields.iter().position(|f| *f == b"-"))
        else {
            continue;
        };
        let path = unescape_mount_path(mount_point);
        let fs_type = fields.get(sep + 1).copied().unwrap_or_default();
        if NETWORK_FS.iter().any(|t| t.as_bytes() == fs_type) {
            network.insert(path.clone());
        }
        mount_points.insert(path);
    }
    MountTable {
        mount_points: Some(mount_points),
        network,
    }
}

/// Décode les échappements octaux de `mountinfo` (`\040` pour l'espace…).
fn unescape_mount_path(raw: &[u8]) -> PathBuf {
    use std::os::unix::ffi::OsStringExt;
    let mut out = Vec::with_capacity(raw.len());
    let mut i = 0;
    while i < raw.len() {
        let octal = raw
            .get(i + 1..i + 4)
            .filter(|d| raw[i] == b'\\' && d.iter().all(|c| (b'0'..=b'7').contains(c)));
        match octal {
            Some(d) => {
                let value = d.iter().fold(0u32, |acc, c| acc * 8 + u32::from(c - b'0'));
                out.push(u8::try_from(value).unwrap_or(b'?'));
                i += 4;
            }
            None => {
                out.push(raw[i]);
                i += 1;
            }
        }
    }
    PathBuf::from(std::ffi::OsString::from_vec(out))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &[u8] = b"22 1 0:21 / / rw,relatime shared:1 - btrfs /dev/nvme0n1p2 rw\n\
23 22 0:22 / /proc rw,nosuid - proc proc rw\n\
40 22 0:40 / /mnt/nas rw - nfs4 nas:/export rw\n\
41 22 0:41 / /mnt/mon\\040disque rw - ext4 /dev/sdb1 rw\n\
42 22 0:42 / /home/x/remote rw,nosuid shared:5 - fuse.sshfs user@h: rw\n";

    #[test]
    fn mountinfo_parsing() {
        let table = parse_mountinfo(SAMPLE);
        let mounts = table.mount_points.unwrap();
        assert!(mounts.contains(Path::new("/")));
        assert!(mounts.contains(Path::new("/proc")));
        assert!(mounts.contains(Path::new("/mnt/mon disque")));
        assert_eq!(mounts.len(), 5);
        assert!(table.network.contains(Path::new("/mnt/nas")));
        assert!(table.network.contains(Path::new("/home/x/remote")));
        assert_eq!(table.network.len(), 2);
    }
}
