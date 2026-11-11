//! Implémentation Windows : tailles allouées réelles (compression NTFS, fichiers creux,
//! WOF/CompactOS, placeholders OneDrive) et identité des fichiers pour les liens durs.
//!
//! Seul module autorisé à contenir de l'`unsafe` (appels FFI Win32).
#![allow(unsafe_code)]

use std::fs::{DirEntry, Metadata};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::ptr;

use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, HANDLE, INVALID_HANDLE_VALUE, NO_ERROR,
};
use windows_sys::Win32::Storage::FileSystem::{
    BY_HANDLE_FILE_INFORMATION, CreateFileW, FILE_COMPRESSION_INFO, FILE_FLAG_BACKUP_SEMANTICS,
    FILE_FLAG_OPEN_REPARSE_POINT, FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE, FILE_SHARE_READ,
    FILE_SHARE_WRITE, FileCompressionInfo, GetCompressedFileSizeW, GetDiskFreeSpaceExW,
    GetDiskFreeSpaceW, GetDriveTypeW, GetFileInformationByHandle, GetFileInformationByHandleEx,
    GetLogicalDriveStringsW, GetVolumeInformationW, GetVolumePathNameW, INVALID_FILE_SIZE,
    OPEN_EXISTING,
};

use super::{FileId, FileInfo, MountTable, Space, Volume, VolumeKind, round_up};

// Attributs de fichier utiles (valeurs documentées par Microsoft, `winnt.h`).
const ATTR_OFFLINE: u32 = 0x0000_1000;
const ATTR_RECALL_ON_OPEN: u32 = 0x0004_0000;
const ATTR_RECALL_ON_DATA_ACCESS: u32 = 0x0040_0000;

/// Attributs signalant un fichier dont le contenu n'est pas local (OneDrive, HSM…).
const CLOUD_ATTRS: u32 = ATTR_OFFLINE | ATTR_RECALL_ON_OPEN | ATTR_RECALL_ON_DATA_ACCESS;

/// Taille de cluster utilisée si on ne peut pas l'interroger.
const DEFAULT_CLUSTER: u64 = 4096;

/// Écart entre l'époque Windows (1601) et l'époque Unix (1970), en secondes.
const EPOCH_DIFF_SECS: i64 = 11_644_473_600;

/// Informations sur le volume du dossier scanné.
#[derive(Debug, Clone, Copy)]
pub struct VolumeCtx {
    cluster: u64,
}

impl VolumeCtx {
    /// Interroge la taille de cluster du volume contenant `root`.
    pub fn for_root(root: &Path) -> VolumeCtx {
        VolumeCtx {
            cluster: cluster_size(root).unwrap_or(DEFAULT_CLUSTER),
        }
    }
}

/// Convertit un chemin en UTF-16 terminé par NUL, avec le préfixe `\\?\` pour lever la
/// limite de 260 caractères (`\\?\UNC\` pour les partages réseau).
pub fn to_wide(path: &Path) -> Vec<u16> {
    let raw: Vec<u16> = path.as_os_str().encode_wide().collect();
    let bs = u16::from(b'\\');
    let starts = |prefix: &str| {
        raw.len() >= prefix.len() && prefix.encode_utf16().zip(&raw).all(|(a, &b)| a == b)
    };
    let mut wide: Vec<u16> = Vec::with_capacity(raw.len() + 9);
    if starts(r"\\?\") || starts(r"\\.\") || !path.is_absolute() {
        wide.extend_from_slice(&raw);
    } else if raw.len() >= 2 && raw[0] == bs && raw[1] == bs {
        wide.extend(r"\\?\UNC".encode_utf16());
        wide.extend_from_slice(&raw[1..]);
    } else {
        wide.extend(r"\\?\".encode_utf16());
        wide.extend_from_slice(&raw);
    }
    wide.push(0);
    wide
}

fn cluster_size(root: &Path) -> Option<u64> {
    let wide = to_wide(root);
    let mut volume = vec![0u16; wide.len() + 64];
    let len = u32::try_from(volume.len()).ok()?;
    // SAFETY: `wide` est terminé par NUL ; `volume` est un tampon inscriptible de `len`
    // unités UTF-16, longueur passée exactement à l'API.
    let ok = unsafe { GetVolumePathNameW(wide.as_ptr(), volume.as_mut_ptr(), len) };
    if ok == 0 {
        return None;
    }
    let (mut sectors, mut bytes, mut free, mut total) = (0u32, 0u32, 0u32, 0u32);
    // SAFETY: `volume` a été rempli par l'API avec une chaîne terminée par NUL ; les
    // quatre pointeurs de sortie désignent des variables locales valides.
    let ok = unsafe {
        GetDiskFreeSpaceW(
            volume.as_ptr(),
            &mut sectors,
            &mut bytes,
            &mut free,
            &mut total,
        )
    };
    let cluster = u64::from(sectors) * u64::from(bytes);
    (ok != 0 && cluster > 0).then_some(cluster)
}

/// Taille allouée renvoyée par `GetCompressedFileSizeW` (compression, creux, WOF, cloud).
fn compressed_size(wide: &[u16]) -> Option<u64> {
    let mut high = 0u32;
    // SAFETY: `wide` est un chemin UTF-16 terminé par NUL ; `high` est une variable locale.
    // L'API n'ouvre pas le contenu du fichier : pas de rappel des placeholders OneDrive.
    let low = unsafe { GetCompressedFileSizeW(wide.as_ptr(), &mut high) };
    // SAFETY: simple lecture du code d'erreur du thread courant.
    if low == INVALID_FILE_SIZE && unsafe { GetLastError() } != NO_ERROR {
        return None;
    }
    Some((u64::from(high) << 32) | u64::from(low))
}

/// Poignée fermée automatiquement.
struct OwnedHandle(HANDLE);

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        // SAFETY: la poignée provient de `CreateFileW`, est valide et n'est fermée qu'ici.
        unsafe {
            CloseHandle(self.0);
        }
    }
}

/// Résultat d'une interrogation par poignée.
struct HandleInfo {
    id: FileId,
    links: u32,
    /// Taille compressée lue sur la poignée (si demandée et disponible).
    compressed: Option<u64>,
}

/// Ouvre la cible avec le seul droit « lire les attributs » (aucun accès au contenu,
/// donc aucun téléchargement de placeholder) et lit identité, nombre de liens et,
/// si `want_compressed`, la taille compressée. `open_reparse` : ouvrir le point
/// d'analyse lui-même plutôt que sa cible.
fn query_handle(wide: &[u16], open_reparse: bool, want_compressed: bool) -> Option<HandleInfo> {
    let mut flags = FILE_FLAG_BACKUP_SEMANTICS;
    if open_reparse {
        flags |= FILE_FLAG_OPEN_REPARSE_POINT;
    }
    // SAFETY: `wide` est terminé par NUL ; pas d'attributs de sécurité ni de modèle.
    let raw = unsafe {
        CreateFileW(
            wide.as_ptr(),
            FILE_READ_ATTRIBUTES,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            ptr::null(),
            OPEN_EXISTING,
            flags,
            ptr::null_mut(),
        )
    };
    if raw == INVALID_HANDLE_VALUE || raw.is_null() {
        return None;
    }
    let handle = OwnedHandle(raw);
    // SAFETY: structure POD entièrement initialisable à zéro.
    let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: poignée valide (vérifiée ci-dessus), `info` est une sortie locale valide.
    let ok = unsafe { GetFileInformationByHandle(handle.0, &mut info) };
    if ok == 0 {
        return None;
    }
    let compressed = if want_compressed {
        let mut comp = FILE_COMPRESSION_INFO::default();
        let size = u32::try_from(std::mem::size_of::<FILE_COMPRESSION_INFO>()).ok()?;
        // SAFETY: poignée valide ; `comp` est une sortie locale de la taille annoncée.
        let ok = unsafe {
            GetFileInformationByHandleEx(
                handle.0,
                FileCompressionInfo,
                (&mut comp as *mut FILE_COMPRESSION_INFO).cast(),
                size,
            )
        };
        (ok != 0).then(|| u64::try_from(comp.CompressedFileSize).unwrap_or(0))
    } else {
        None
    };
    Some(HandleInfo {
        id: FileId {
            volume: u64::from(info.dwVolumeSerialNumber),
            index: (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow),
        },
        links: info.nNumberOfLinks,
        compressed,
    })
}

/// Tailles et identité d'un fichier.
///
/// Une seule ouverture par fichier donne l'identité, le nombre de liens et la taille
/// compressée (`FileCompressionInfo`), arrondie au cluster. Elle est lue pour **chaque**
/// fichier : les fichiers compressés par WOF/CompactOS n'exposent ni l'attribut
/// « compressé » ni l'attribut « point d'analyse » (le pilote WOF les masque).
/// Repli sur `GetCompressedFileSizeW` si la poignée ne donne rien.
/// Vérifié sur Windows Server 2025 contre `GetCompressedFileSizeW` (voir DECISIONS.md).
/// `follow` : identité de la cible d'un lien plutôt que du lien.
pub fn file_info(ctx: &VolumeCtx, entry: &DirEntry, meta: &Metadata, follow: bool) -> FileInfo {
    let attrs = meta.file_attributes();
    let logical = meta.len();
    let wide = to_wide(&entry.path());
    let cloud = attrs & CLOUD_ATTRS != 0;
    let handle = query_handle(&wide, !follow, true);
    let raw_alloc = match handle.as_ref().and_then(|h| h.compressed) {
        Some(size) => size,
        None => compressed_size(&wide).unwrap_or(logical),
    };
    let (id, links) = match handle {
        Some(h) => (Some(h.id), h.links),
        None => (None, 1),
    };
    FileInfo {
        logical,
        allocated: round_up(raw_alloc, ctx.cluster),
        id,
        links,
        cloud,
    }
}

/// Identité d'un dossier atteint en suivant un lien (détection de boucles).
pub fn dir_id(path: &Path, _meta: &Metadata) -> Option<FileId> {
    query_handle(&to_wide(path), false, false).map(|h| h.id)
}

/// Sous Windows, les autres volumes ne sont atteignables que par des jonctions ou
/// dossiers de montage (points d'analyse), jamais suivis par défaut : pas besoin de
/// comparer les volumes.
pub fn device_id(_path: &Path, _meta: &Metadata) -> Option<u64> {
    None
}

/// Date de modification en secondes Unix.
pub fn modified_secs(meta: &Metadata) -> Option<i64> {
    let ticks = meta.last_write_time();
    if ticks == 0 {
        return None;
    }
    let secs = i64::try_from(ticks / 10_000_000).ok()?;
    Some(secs - EPOCH_DIFF_SECS)
}

/// Aucun dossier exclu par défaut sous Windows.
pub fn default_excluded() -> Vec<PathBuf> {
    Vec::new()
}

/// Pas de table de montage à lire : voir [`device_id`].
pub fn mount_table() -> MountTable {
    MountTable::default()
}

// Types de lecteurs renvoyés par `GetDriveTypeW` (valeurs documentées, `winbase.h`).
const DRIVE_REMOVABLE: u32 = 2;
const DRIVE_FIXED: u32 = 3;
const DRIVE_REMOTE: u32 = 4;
const DRIVE_CDROM: u32 = 5;

/// Chaîne UTF-16 terminée par NUL (pour les racines courtes du type `C:\`).
fn wide_str(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Racines des lecteurs (`C:\`, `D:\`…).
fn drive_roots() -> Vec<String> {
    let mut buf = vec![0u16; 512];
    let len = u32::try_from(buf.len()).unwrap_or(0);
    // SAFETY: `buf` est un tampon inscriptible de `len` unités UTF-16.
    let written = unsafe { GetLogicalDriveStringsW(len, buf.as_mut_ptr()) } as usize;
    if written == 0 || written > buf.len() {
        return Vec::new();
    }
    buf[..written]
        .split(|&c| c == 0)
        .filter(|s| !s.is_empty())
        .map(String::from_utf16_lossy)
        .collect()
}

fn volume_info(root: &[u16]) -> (String, String) {
    let mut label = vec![0u16; 261];
    let mut fs = vec![0u16; 261];
    // SAFETY: `root` est terminé par NUL ; les tampons font 261 unités comme annoncé ;
    // les sorties facultatives sont nulles.
    let ok = unsafe {
        GetVolumeInformationW(
            root.as_ptr(),
            label.as_mut_ptr(),
            261,
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null_mut(),
            fs.as_mut_ptr(),
            261,
        )
    };
    if ok == 0 {
        return (String::new(), String::new());
    }
    let text = |b: &[u16]| {
        String::from_utf16_lossy(&b[..b.iter().position(|&c| c == 0).unwrap_or(b.len())])
    };
    (text(&label), text(&fs))
}

/// Espace total et libre du volume qui contient `path`.
pub fn space_of_path(path: &Path) -> Option<Space> {
    space_of(&to_wide(path))
}

fn space_of(root: &[u16]) -> Option<Space> {
    let (mut avail, mut total, mut free) = (0u64, 0u64, 0u64);
    // SAFETY: `root` est terminé par NUL ; les trois sorties sont des variables locales.
    let ok = unsafe { GetDiskFreeSpaceExW(root.as_ptr(), &mut avail, &mut total, &mut free) };
    (ok != 0).then_some(Space { total, free: avail })
}

/// Lecteurs présents. Les lecteurs optiques sans disque sont ignorés. Appeler hors du
/// thread de l'interface : un lecteur réseau déconnecté peut faire attendre.
pub fn list_volumes() -> Vec<Volume> {
    let mut volumes = Vec::new();
    for root in drive_roots() {
        let wide = wide_str(&root);
        // SAFETY: `wide` est une chaîne UTF-16 terminée par NUL.
        let kind = match unsafe { GetDriveTypeW(wide.as_ptr()) } {
            DRIVE_FIXED => VolumeKind::Fixed,
            DRIVE_REMOVABLE => VolumeKind::Removable,
            DRIVE_REMOTE => VolumeKind::Network,
            DRIVE_CDROM => VolumeKind::Optical,
            _ => VolumeKind::Other,
        };
        let space = space_of(&wide);
        if kind == VolumeKind::Optical && space.is_none() {
            continue;
        }
        let (label, fs_type) = volume_info(&wide);
        volumes.push(Volume {
            mount_point: PathBuf::from(root),
            label,
            fs_type,
            kind,
            space,
        });
    }
    volumes
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(wide: &[u16]) -> String {
        String::from_utf16_lossy(&wide[..wide.len() - 1])
    }

    #[test]
    fn system_drive_is_listed() {
        let volumes = list_volumes();
        let c = volumes
            .iter()
            .find(|v| v.mount_point.to_string_lossy().eq_ignore_ascii_case("C:\\"));
        let c = c.expect("lecteur C: absent");
        assert!(c.space.is_some_and(|s| s.total > 0 && s.free <= s.total));
    }

    #[test]
    fn long_path_prefix() {
        assert_eq!(s(&to_wide(Path::new(r"C:\Windows"))), r"\\?\C:\Windows");
        assert_eq!(
            s(&to_wide(Path::new(r"\\srv\share\x"))),
            r"\\?\UNC\srv\share\x"
        );
        assert_eq!(s(&to_wide(Path::new(r"\\?\C:\x"))), r"\\?\C:\x");
    }
}
