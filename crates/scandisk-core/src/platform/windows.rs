//! Implémentation Windows : tailles allouées réelles (compression NTFS, fichiers creux,
//! WOF/CompactOS, placeholders OneDrive) et identité des fichiers pour les liens durs.
//!
//! Avec [`super::registry`] et [`super::launch`], seul module autorisé à contenir de
//! l'`unsafe` (appels FFI Win32).
#![allow(unsafe_code)]

use std::ffi::c_void;
use std::fs::{DirEntry, Metadata};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::MetadataExt;
use std::path::{Component, Path, PathBuf, Prefix};
use std::ptr;
use std::sync::OnceLock;

use windows_sys::Win32::Foundation::{
    CloseHandle, E_UNEXPECTED, ERROR_ACCESS_DENIED, ERROR_MORE_DATA, GENERIC_READ, GENERIC_WRITE,
    GetLastError, HANDLE, HMODULE, INVALID_HANDLE_VALUE, LocalFree, NO_ERROR,
};
use windows_sys::Win32::Security::Authorization::ConvertSidToStringSidW;
use windows_sys::Win32::Storage::CloudFilters::{
    CF_PLACEHOLDER_INFO_BASIC, CF_PLACEHOLDER_INFO_CLASS, CF_PLACEHOLDER_STATE,
    CF_PLACEHOLDER_STATE_PLACEHOLDER, CF_SYNC_ROOT_BASIC_INFO, CF_SYNC_ROOT_INFO_BASIC,
    CF_SYNC_ROOT_INFO_CLASS,
};
use windows_sys::Win32::Storage::FileSystem::{
    BY_HANDLE_FILE_INFORMATION, CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_ATTRIBUTE_PINNED,
    FILE_ATTRIBUTE_TAG_INFO, FILE_ATTRIBUTE_UNPINNED, FILE_COMPRESSION_INFO,
    FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_READ_ATTRIBUTES,
    FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, FILE_STANDARD_INFO, FileAttributeTagInfo,
    FileCompressionInfo, FileStandardInfo, GetCompressedFileSizeW, GetDiskFreeSpaceExW,
    GetDiskFreeSpaceW, GetDriveTypeW, GetFileInformationByHandle, GetFileInformationByHandleEx,
    GetLogicalDriveStringsW, GetVolumeInformationW, GetVolumePathNameW, INVALID_FILE_SIZE,
    OPEN_EXISTING, SetFileAttributesW,
};
use windows_sys::Win32::Storage::FileSystem::{BusTypeAta, BusTypeNvme, BusTypeSata};
use windows_sys::Win32::System::Ioctl::{
    IOCTL_STORAGE_GET_DEVICE_NUMBER, IOCTL_STORAGE_QUERY_PROPERTY, NVMeDataTypeLogPage,
    PropertyStandardQuery, ProtocolTypeNvme, READ_ATTRIBUTES, RETURN_SMART_STATUS, SMART_CMD,
    SMART_CYL_HI, SMART_CYL_LOW, SMART_RCV_DRIVE_DATA, SMART_SEND_DRIVE_COMMAND,
    StorageDeviceProperty, StorageDeviceProtocolSpecificProperty,
};

use super::{
    BinContents, FileId, FileInfo, FreeUpCount, FreeUpRefusal, MountPlace, MountTable,
    NoRecycleBin, Place, Places, ScreenRect, Space, TrashError, Volume, VolumeKind,
    no_recycle_reason, round_up,
};
use crate::health::{self, Health, Unavailable};
use crate::machine::Machine;
use crate::mft::{self, MftEntry, MftError, apply_fixups, parse_record};
use windows_sys::Win32::Foundation::{POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTONULL, MONITORINFO,
    MonitorFromPoint, MonitorFromRect,
};
use windows_sys::Win32::NetworkManagement::NetManagement::{
    NetApiBufferFree, NetUserGetInfo, USER_INFO_10,
};
use windows_sys::Win32::Security::{
    GetTokenInformation, TOKEN_ELEVATION, TOKEN_ELEVATION_TYPE, TOKEN_QUERY, TOKEN_USER,
    TokenElevation, TokenElevationType, TokenElevationTypeLimited, TokenUser,
};
use windows_sys::Win32::System::IO::DeviceIoControl;
use windows_sys::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};
use windows_sys::Win32::System::RemoteDesktop::{
    ProcessIdToSessionId, WTS_CURRENT_SERVER_HANDLE, WTS_INFO_CLASS, WTSDomainName, WTSFreeMemory,
    WTSGetActiveConsoleSessionId, WTSQuerySessionInformationW, WTSUserName,
};
use windows_sys::Win32::System::SystemInformation::{
    COMPUTER_NAME_FORMAT, ComputerNameDnsHostname, ComputerNameNetBIOS, GetComputerNameExW,
};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentProcessId, OpenProcess, OpenProcessToken,
    PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows_sys::Win32::System::WindowsProgramming::GetUserNameW;
use windows_sys::Win32::UI::Shell::{
    SHERB_NOCONFIRMATION, SHEmptyRecycleBinW, SHQUERYRBINFO, SHQueryRecycleBinW, ShellExecuteW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetShellWindow, GetWindowThreadProcessId, SW_SHOWNORMAL,
};
use windows_sys::core::{HRESULT, PCWSTR, s};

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
pub(super) struct OwnedHandle(pub(super) HANDLE);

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
    /// AllocationSize (`FileStandardInfo`), lue seulement pour un petit fichier : sous un
    /// cluster, c'est un fichier résident dans la MFT.
    allocation: Option<u64>,
}

/// Ouvre la cible avec le seul droit « lire les attributs » (aucun accès au contenu,
/// donc aucun téléchargement de placeholder) et lit identité, nombre de liens et,
/// si `want_compressed`, la taille compressée, et sous `small` octets, AllocationSize.
/// `open_reparse` : ouvrir le point d'analyse lui-même plutôt que sa cible.
fn query_handle(
    wide: &[u16],
    open_reparse: bool,
    want_compressed: bool,
    small: u64,
) -> Option<HandleInfo> {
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
    let allocation = match compressed {
        Some(size) if size > 0 && size < small => {
            let mut standard = FILE_STANDARD_INFO::default();
            let size = u32::try_from(std::mem::size_of::<FILE_STANDARD_INFO>()).ok()?;
            // SAFETY: poignée valide ; `standard` est une sortie locale de la taille annoncée.
            let ok = unsafe {
                GetFileInformationByHandleEx(
                    handle.0,
                    FileStandardInfo,
                    (&mut standard as *mut FILE_STANDARD_INFO).cast(),
                    size,
                )
            };
            (ok != 0).then(|| u64::try_from(standard.AllocationSize).unwrap_or(0))
        }
        _ => None,
    };
    Some(HandleInfo {
        id: FileId {
            volume: u64::from(info.dwVolumeSerialNumber),
            index: (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow),
        },
        links: info.nNumberOfLinks,
        compressed,
        allocation,
    })
}

/// Tailles et identité d'un fichier.
///
/// Une seule ouverture par fichier donne l'identité, le nombre de liens et la taille
/// compressée (`FileCompressionInfo`), arrondie au cluster. Elle est lue pour **chaque**
/// fichier : les fichiers compressés par WOF/CompactOS n'exposent ni l'attribut
/// « compressé » ni l'attribut « point d'analyse » (le pilote WOF les masque).
/// Repli sur `GetCompressedFileSizeW` si la poignée ne donne rien. Si rien ne s'ouvre, la
/// taille allouée vaut la taille logique, sauf pour un fichier en ligne uniquement : 0, comme
/// la lecture de la MFT (espace réservé OneDrive dont le fournisseur est arrêté, Windows
/// refuse alors de l'ouvrir).
/// Vérifié sur Windows Server 2025 contre `GetCompressedFileSizeW` (voir DECISIONS.md).
/// `follow` : identité de la cible d'un lien plutôt que du lien.
pub fn file_info(ctx: &VolumeCtx, entry: &DirEntry, meta: &Metadata, follow: bool) -> FileInfo {
    let attrs = meta.file_attributes();
    let logical = meta.len();
    let wide = to_wide(&entry.path());
    let cloud = attrs & CLOUD_ATTRS != 0;
    let handle = query_handle(&wide, !follow, true, ctx.cluster);
    let raw_alloc = match handle.as_ref().and_then(|h| h.compressed) {
        Some(size) => size,
        None => compressed_size(&wide).unwrap_or(if cloud { 0 } else { logical }),
    };
    // Fichier résident dans la MFT : AllocationSize (taille arrondie à 8 octets), comme la
    // lecture directe de la MFT, au lieu d'un cluster entier.
    let allocated = match handle.as_ref().and_then(|h| h.allocation) {
        Some(size) if size < ctx.cluster => size,
        _ => round_up(raw_alloc, ctx.cluster),
    };
    let (id, links) = match handle {
        Some(h) => (Some(h.id), h.links),
        None => (None, 1),
    };
    FileInfo {
        logical,
        allocated,
        id,
        links,
        cloud,
    }
}

/// Identité d'un dossier atteint en suivant un lien (détection de boucles).
pub fn dir_id(path: &Path, _meta: &Metadata) -> Option<FileId> {
    query_handle(&to_wide(path), false, false, 0).map(|h| h.id)
}

/// Identité de l'élément lui-même (point d'analyse ouvert, pas sa cible).
pub fn entry_id(path: &Path) -> Option<FileId> {
    query_handle(&to_wide(path), true, false, 0).map(|h| h.id)
}

/// Sous Windows, les autres volumes ne sont atteignables que par des jonctions ou
/// dossiers de montage (points d'analyse), jamais suivis par défaut : pas besoin de
/// comparer les volumes.
pub fn device_id(_path: &Path, _meta: &Metadata) -> Option<u64> {
    None
}

/// Le contenu de ce fichier n'est-il qu'en ligne ? Le lire le téléchargerait.
pub fn online_only(meta: &Metadata) -> bool {
    meta.file_attributes() & CLOUD_ATTRS != 0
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

/// Un dossier de montage est un point d'analyse, traité comme un lien : voir [`device_id`].
pub fn is_mounted(_path: &Path) -> bool {
    false
}

/// Aucun, pour la même raison.
pub fn mounts_inside(_path: &Path) -> std::io::Result<Vec<MountPlace>> {
    Ok(Vec::new())
}

/// Pas de table de montage à lire : voir [`device_id`].
pub fn mount_table() -> MountTable {
    MountTable::default()
}

/// Sous-volumes btrfs : sans objet sous Windows.
pub fn shared_places(
    _whole: &Path,
    _walk: &Path,
    _excluded: &[PathBuf],
    _cross: bool,
) -> (Places, Place) {
    Default::default()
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

/// Chemin final de `path` (jonctions, liens et noms courts résolus), sans préfixe `\\?\`, s'il
/// est sur un disque fixe à lettre. `None` pour un partage, un lecteur réseau ou amovible, un
/// chemin relatif et un élément absent. Le lecteur est contrôlé avant tout accès : un partage
/// déconnecté ferait attendre.
pub fn final_local_path(path: &Path) -> Option<PathBuf> {
    resolve_local(path).ok()
}

/// Comme [`final_local_path`], avec la raison du refus : `NotFound` pour un élément absent.
pub(super) fn resolve_local(path: &Path) -> std::io::Result<PathBuf> {
    let unsuitable = || std::io::Error::from(std::io::ErrorKind::Unsupported);
    let fixed = |path: &Path| {
        let (letter, _) = crate::system_items::local_parts(path)?;
        let root = wide_str(&format!("{letter}:\\"));
        // SAFETY: `root` est une chaîne UTF-16 terminée par NUL.
        (unsafe { GetDriveTypeW(root.as_ptr()) } == DRIVE_FIXED).then_some(())
    };
    fixed(path)
        .filter(|()| path.is_absolute())
        .ok_or_else(unsuitable)?;
    let real = std::fs::canonicalize(path)?;
    fixed(&real).ok_or_else(unsuitable)?;
    let text = real.to_str().ok_or_else(unsuitable)?;
    Ok(PathBuf::from(text.strip_prefix(r"\\?\").unwrap_or(text)))
}

/// Emplacement réel d'un dossier connu de Windows, même déplacé par l'utilisateur.
fn known_folder(id: &windows::core::GUID) -> Option<PathBuf> {
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::UI::Shell::{KF_FLAG_DEFAULT, SHGetKnownFolderPath};
    // SAFETY: identifiant de dossier constant, sans jeton : le compte courant.
    let raw = unsafe { SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None) }.ok()?;
    // SAFETY: chaîne terminée par NUL, copiée puis libérée une seule fois.
    let text = unsafe {
        let text = raw.to_string();
        CoTaskMemFree(Some(raw.as_ptr().cast()));
        text
    };
    text.ok().map(PathBuf::from)
}

/// Sans objet sous Windows : chaque disque a sa lettre.
pub fn mount_points() -> Vec<PathBuf> {
    Vec::new()
}

/// Sans objet sous Windows (voir [`personal_dirs`]).
pub fn homes() -> Vec<PathBuf> {
    Vec::new()
}

/// Bureau, Documents, Images, OneDrive… du compte qui exécute ScanDisk. Ceux des autres
/// comptes se reconnaissent à leur nom sous `Users`.
pub fn personal_dirs(_homes: &[PathBuf]) -> Vec<PathBuf> {
    use windows::Win32::UI::Shell::{
        FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads, FOLDERID_Music,
        FOLDERID_Pictures, FOLDERID_SkyDrive, FOLDERID_Videos,
    };
    [
        FOLDERID_Desktop,
        FOLDERID_Documents,
        FOLDERID_Downloads,
        FOLDERID_Music,
        FOLDERID_Pictures,
        FOLDERID_SkyDrive,
        FOLDERID_Videos,
    ]
    .iter()
    .filter_map(known_folder)
    .collect()
}

/// Dossiers où les programmes rangent leurs données : Local, Local\Programs, LocalLow et
/// Roaming du compte qui exécute ScanDisk, puis ProgramData.
pub fn app_data_dirs() -> Vec<PathBuf> {
    use windows::Win32::UI::Shell::{
        FOLDERID_LocalAppData, FOLDERID_LocalAppDataLow, FOLDERID_ProgramData,
        FOLDERID_RoamingAppData,
    };
    let local = known_folder(&FOLDERID_LocalAppData);
    let programs = local.as_ref().map(|dir| dir.join("Programs"));
    [
        local,
        programs,
        known_folder(&FOLDERID_LocalAppDataLow),
        known_folder(&FOLDERID_RoamingAppData),
        known_folder(&FOLDERID_ProgramData),
    ]
    .into_iter()
    .flatten()
    .collect()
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

// --- Lecture directe de la MFT (administrateur) ------------------------------------------

/// `FSCTL_GET_NTFS_VOLUME_DATA` (winioctl.h).
const FSCTL_GET_NTFS_VOLUME_DATA: u32 = 0x0009_0064;
/// Taille des lectures de la MFT.
const MFT_CHUNK: usize = 4 * 1024 * 1024;

/// `NTFS_VOLUME_DATA_BUFFER` (winioctl.h), tel que renvoyé par le pilote NTFS.
#[repr(C)]
#[derive(Default, Clone, Copy)]
struct NtfsVolumeData {
    volume_serial_number: i64,
    number_sectors: i64,
    total_clusters: i64,
    free_clusters: i64,
    total_reserved: i64,
    bytes_per_sector: u32,
    bytes_per_cluster: u32,
    bytes_per_file_record_segment: u32,
    clusters_per_file_record_segment: u32,
    mft_valid_data_length: i64,
    mft_start_lcn: i64,
    mft2_start_lcn: i64,
    mft_zone_start: i64,
    mft_zone_end: i64,
}

fn unavailable(reason: impl std::fmt::Display) -> MftError {
    MftError::Unavailable(reason.to_string())
}

/// Géométrie NTFS du volume ouvert.
fn ntfs_volume_data(volume: &std::fs::File) -> Result<NtfsVolumeData, MftError> {
    use std::os::windows::io::AsRawHandle;
    let mut data = NtfsVolumeData::default();
    let mut returned = 0u32;
    let size = u32::try_from(std::mem::size_of::<NtfsVolumeData>()).map_err(unavailable)?;
    // SAFETY: la poignée vient d'un `File` ouvert et vivant pendant l'appel ; `data` est
    // une sortie locale de la taille annoncée ; pas d'entrée ni d'opération asynchrone.
    let ok = unsafe {
        DeviceIoControl(
            volume.as_raw_handle(),
            FSCTL_GET_NTFS_VOLUME_DATA,
            ptr::null(),
            0,
            (&mut data as *mut NtfsVolumeData).cast(),
            size,
            &mut returned,
            ptr::null_mut(),
        )
    };
    if ok == 0 {
        return Err(unavailable(std::io::Error::last_os_error()));
    }
    Ok(data)
}

/// Lit la MFT du volume qui contient `root` et renvoie (racine du volume, entrées).
/// Échoue sans dommage si le volume n'est pas NTFS, n'a pas de lettre de lecteur, ou si
/// le programme n'est pas administrateur : l'appelant revient au parcours classique.
pub fn read_mft(
    root: &Path,
    cancel: &crate::progress::CancelToken,
) -> Result<(PathBuf, Vec<MftEntry>), MftError> {
    use std::os::windows::fs::FileExt;
    // Racine du volume : seules les lettres de lecteur sont gérées (« C:\ »).
    let wide = to_wide(root);
    let mut buf = vec![0u16; wide.len() + 64];
    let len = u32::try_from(buf.len()).map_err(unavailable)?;
    // SAFETY: `wide` est terminé par NUL ; `buf` est inscriptible sur `len` unités.
    if unsafe { GetVolumePathNameW(wide.as_ptr(), buf.as_mut_ptr(), len) } == 0 {
        return Err(unavailable(&crate::text::MFT_NO_VOLUME_ROOT));
    }
    let volume_root =
        String::from_utf16_lossy(&buf[..buf.iter().position(|&c| c == 0).unwrap_or(0)]);
    let volume_root = volume_root.trim_start_matches(r"\\?\").to_string();
    let letter = match volume_root.as_bytes() {
        [l, b':', b'\\'] if l.is_ascii_alphabetic() => char::from(*l),
        _ => return Err(unavailable(&crate::text::MFT_NO_DRIVE_LETTER)),
    };
    let (_, fs) = volume_info(&wide_str(&volume_root));
    if !fs.eq_ignore_ascii_case("NTFS") {
        return Err(unavailable(&crate::text::MFT_NOT_NTFS));
    }
    // Ouvrir le volume brut demande les droits administrateur.
    let volume = std::fs::File::open(format!(r"\\.\{letter}:")).map_err(unavailable)?;
    let geo = ntfs_volume_data(&volume)?;
    let sector = geo.bytes_per_sector as usize;
    let cluster = u64::from(geo.bytes_per_cluster);
    let record_size = geo.bytes_per_file_record_segment as usize;
    if sector == 0
        || cluster == 0
        || record_size == 0
        || record_size % sector != 0 && sector % record_size != 0
    {
        return Err(MftError::Corrupt(crate::text::MFT_BAD_GEOMETRY.get()));
    }
    let read_size = record_size.max(sector);
    let start = u64::try_from(geo.mft_start_lcn)
        .map_err(|_| MftError::Corrupt(crate::text::MFT_BAD_START.get()))?
        * cluster;

    // Enregistrement 0 ($MFT) : ses fragments disent où lire toute la MFT.
    let mut first = vec![0u8; read_size];
    volume.seek_read(&mut first, start).map_err(unavailable)?;
    let mut record0 = first[..record_size].to_vec();
    if !apply_fixups(&mut record0, sector) {
        return Err(MftError::Corrupt(crate::text::MFT_BAD_RECORD.get()));
    }
    let runs =
        mft::data_runs(&record0).ok_or(MftError::Corrupt(crate::text::MFT_BAD_RUNS.get()))?;

    let total = usize::try_from(geo.mft_valid_data_length)
        .map_err(|_| MftError::Corrupt(crate::text::MFT_BAD_SIZE.get()))?
        / record_size;
    let mut entries: Vec<MftEntry> = vec![MftEntry::default(); total];
    let mut index = 0usize;
    let mut chunk = vec![0u8; MFT_CHUNK - MFT_CHUNK % record_size.max(sector)];
    'runs: for (lcn, clusters) in runs {
        let Some(lcn) = lcn else {
            index += (clusters * cluster) as usize / record_size;
            continue;
        };
        let mut offset = u64::try_from(lcn)
            .map_err(|_| MftError::Corrupt(crate::text::MFT_BAD_RUN.get()))?
            * cluster;
        let mut remaining = clusters * cluster;
        while remaining > 0 && index < total {
            if cancel.is_cancelled() {
                return Err(MftError::Cancelled);
            }
            let want = (chunk.len() as u64).min(remaining) as usize;
            volume
                .seek_read(&mut chunk[..want], offset)
                .map_err(unavailable)?;
            for raw in chunk[..want].chunks_exact_mut(record_size) {
                if index >= total {
                    break 'runs;
                }
                if apply_fixups(raw, sector) {
                    if let Some(parsed) = parse_record(raw) {
                        store(&mut entries, index, parsed);
                    }
                }
                index += 1;
            }
            offset += want as u64;
            remaining -= want as u64;
        }
    }
    Ok((PathBuf::from(volume_root), entries))
}

/// Range un enregistrement décodé : base, ou extension fusionnée dans sa base (qui peut
/// apparaître avant ou après elle dans la MFT).
fn store(entries: &mut [MftEntry], index: usize, parsed: mft::ParsedRecord) {
    let target = if parsed.base == 0 {
        index
    } else {
        parsed.base as usize
    };
    let Some(slot) = entries.get_mut(target) else {
        return;
    };
    if parsed.base == 0 {
        let earlier = std::mem::replace(slot, parsed.entry);
        mft::merge_into(slot, earlier);
    } else {
        mft::merge_into(slot, parsed.entry);
    }
}

// --- Écrans -------------------------------------------------------------------------

/// Zone de travail (l'écran sans la barre des tâches) de l'écran le plus proche de
/// `window`, et si `title` (un point de la barre de titre) est sur un écran : sinon, la
/// fenêtre ne peut plus être attrapée. Pixels physiques du bureau.
pub fn work_area(window: ScreenRect, title: [i32; 2]) -> Option<(ScreenRect, bool)> {
    let rect = RECT {
        left: window[0],
        top: window[1],
        right: window[0].saturating_add(window[2]),
        bottom: window[1].saturating_add(window[3]),
    };
    // SAFETY: rectangle local, lu pendant l'appel ; un écran n'a pas de poignée à fermer.
    let monitor = unsafe { MonitorFromRect(&rect, MONITOR_DEFAULTTONEAREST) };
    if monitor.is_null() {
        return None;
    }
    let empty = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    let mut info = MONITORINFO {
        cbSize: u32::try_from(std::mem::size_of::<MONITORINFO>()).ok()?,
        rcMonitor: empty,
        rcWork: empty,
        dwFlags: 0,
    };
    // SAFETY: poignée d'écran valide ; `info` est une sortie locale, `cbSize` renseigné.
    if unsafe { GetMonitorInfoW(monitor, &mut info) } == 0 {
        return None;
    }
    let point = POINT {
        x: title[0],
        y: title[1],
    };
    // SAFETY: simple question au système, sur un point passé par valeur.
    let reachable = !unsafe { MonitorFromPoint(point, MONITOR_DEFAULTTONULL) }.is_null();
    let work = info.rcWork;
    Some((
        [
            work.left,
            work.top,
            work.right - work.left,
            work.bottom - work.top,
        ],
        reachable,
    ))
}

// --- Poste et session ----------------------------------------------------------------

/// Texte d'un tampon UTF-16, arrêté au premier NUL.
fn from_wide(wide: &[u16]) -> String {
    String::from_utf16_lossy(&wide[..wide.iter().position(|&c| c == 0).unwrap_or(wide.len())])
}

/// Nom de l'ordinateur au format demandé (nom DNS avec sa casse, ou nom NetBIOS).
fn computer_name(format: COMPUTER_NAME_FORMAT) -> Option<String> {
    let mut buf = vec![0u16; 256];
    let mut len = u32::try_from(buf.len()).ok()?;
    // SAFETY: `buf` est un tampon inscriptible de `len` unités UTF-16 ; `len` reçoit le
    // nombre d'unités écrites, NUL exclu.
    let ok = unsafe { GetComputerNameExW(format, buf.as_mut_ptr(), &mut len) };
    if ok == 0 {
        return None;
    }
    Some(from_wide(&buf[..(len as usize).min(buf.len())])).filter(|n| !n.is_empty())
}

/// Compte sous lequel tourne le processus (`SYSTEM` pour un service).
fn process_user() -> Option<String> {
    let mut buf = vec![0u16; 257];
    let mut len = u32::try_from(buf.len()).ok()?;
    // SAFETY: `buf` est un tampon inscriptible de `len` unités UTF-16.
    let ok = unsafe { GetUserNameW(buf.as_mut_ptr(), &mut len) };
    (ok != 0).then(|| from_wide(&buf)).filter(|n| !n.is_empty())
}

/// Une information texte d'une session Windows.
fn session_string(session: u32, class: WTS_INFO_CLASS) -> Option<String> {
    let mut buf: *mut u16 = ptr::null_mut();
    let mut bytes = 0u32;
    // SAFETY: serveur local ; `buf` reçoit un tampon alloué par le système, libéré par
    // `WTSFreeMemory` plus bas ; `bytes` est une variable locale.
    let ok = unsafe {
        WTSQuerySessionInformationW(
            WTS_CURRENT_SERVER_HANDLE,
            session,
            class,
            &mut buf,
            &mut bytes,
        )
    };
    if ok == 0 || buf.is_null() {
        return None;
    }
    // SAFETY: le tampon renvoyé contient `bytes` octets, soit `bytes / 2` unités UTF-16.
    let text = from_wide(unsafe { std::slice::from_raw_parts(buf, bytes as usize / 2) });
    // SAFETY: tampon alloué par `WTSQuerySessionInformationW`, libéré une seule fois.
    unsafe { WTSFreeMemory(buf.cast()) };
    Some(text)
}

/// Utilisateur connecté à la session Windows du processus, avec son domaine. Pour un
/// processus de la session 0 (service, SYSTEM), la session ouverte sur la console.
fn session_user() -> Option<(String, String)> {
    let mut session = 0u32;
    // SAFETY: identifiant du processus courant ; `session` est une variable locale.
    let ok = unsafe { ProcessIdToSessionId(GetCurrentProcessId(), &mut session) };
    if ok == 0 {
        return None;
    }
    if session == 0 {
        // SAFETY: fonction sans argument.
        session = unsafe { WTSGetActiveConsoleSessionId() };
        if session == u32::MAX {
            return None;
        }
    }
    let user = session_string(session, WTSUserName).filter(|u| !u.is_empty())?;
    Some((
        user,
        session_string(session, WTSDomainName).unwrap_or_default(),
    ))
}

/// Nom complet d'un compte local (base SAM de l'ordinateur), s'il est renseigné. Les
/// comptes de domaine ne sont pas interrogés : il faudrait joindre le contrôleur.
fn local_full_name(user: &str) -> Option<String> {
    let name = wide_str(user);
    let mut buf: *mut u8 = ptr::null_mut();
    // SAFETY: nom terminé par NUL ; serveur local (pointeur nul) ; `buf` reçoit un
    // tampon alloué par le système, libéré par `NetApiBufferFree` plus bas.
    let status = unsafe { NetUserGetInfo(ptr::null(), name.as_ptr(), 10, &mut buf) };
    if status != 0 || buf.is_null() {
        return None;
    }
    // SAFETY: au niveau 10, le tampon est un `USER_INFO_10` dont les chaînes sont
    // terminées par NUL et vivent jusqu'à `NetApiBufferFree`.
    let full = unsafe {
        let info = &*buf.cast::<USER_INFO_10>();
        let text = info.usri10_full_name;
        if text.is_null() {
            String::new()
        } else {
            let len = (0..).take_while(|&i| *text.add(i) != 0).count();
            String::from_utf16_lossy(std::slice::from_raw_parts(text, len))
        }
    };
    // SAFETY: tampon alloué par `NetUserGetInfo`, libéré une seule fois.
    unsafe { NetApiBufferFree(buf.cast()) };
    Some(full).filter(|f| !f.trim().is_empty())
}

/// Poste et session : nom de l'ordinateur, utilisateur connecté à la session (même si
/// ScanDisk tourne sous un autre compte administrateur ou sous SYSTEM), son nom complet
/// pour un compte local, et le compte effectif s'il diffère.
pub fn machine() -> Machine {
    let env = |key: &str| std::env::var(key).ok().filter(|v| !v.is_empty());
    let netbios = computer_name(ComputerNameNetBIOS).or_else(|| env("COMPUTERNAME"));
    let computer = computer_name(ComputerNameDnsHostname).or_else(|| netbios.clone());
    let effective = process_user().or_else(|| env("USERNAME"));
    let (login, domain) = match session_user() {
        Some(found) => found,
        None => (effective.clone().unwrap_or_default(), String::new()),
    };
    // Compte local : domaine vide ou égal au nom NetBIOS de l'ordinateur.
    let local = domain.is_empty()
        || netbios
            .as_ref()
            .is_some_and(|n| n.eq_ignore_ascii_case(&domain));
    let user = if local {
        login.clone()
    } else {
        format!("{domain}\\{login}")
    };
    Machine {
        computer,
        full_name: local.then(|| local_full_name(&login)).flatten(),
        run_as: effective.filter(|e| !e.eq_ignore_ascii_case(&login)),
        user: Some(user),
    }
}

/// Chemin UNC d'un partage SMB : Windows l'ouvre lui-même, avec les identifiants de la
/// session.
pub fn smb_share_path(server: &str, share: &str) -> Option<PathBuf> {
    Some(PathBuf::from(format!(r"\\{server}\{share}")))
}

/// Racine du lecteur de `root` pour les fonctions de la corbeille (`C:\`), ou `None` :
/// toutes les corbeilles.
fn recycle_drive(root: &Path) -> Option<Vec<u16>> {
    let text = root.to_string_lossy();
    text.trim_start_matches(r"\\?\")
        .get(..2)
        .filter(|d| d.ends_with(':'))
        .map(|d| wide_str(&format!("{d}\\")))
}

/// Contenu de la corbeille du lecteur de `root` pour cette session, tel que Windows
/// l'annonce (`SHQueryRecycleBinW`) : ce que [`empty_recycle_bin`] videra, quel que soit
/// le dossier analysé.
pub fn recycle_bin_contents(root: &Path) -> std::io::Result<BinContents> {
    let wide = recycle_drive(root);
    let target = wide.as_ref().map_or(ptr::null(), |w| w.as_ptr());
    let mut info = SHQUERYRBINFO {
        cbSize: u32::try_from(std::mem::size_of::<SHQUERYRBINFO>()).unwrap_or(0),
        i64Size: 0,
        i64NumItems: 0,
    };
    // SAFETY: chaîne UTF-16 terminée par NUL vivante pendant l'appel (ou nulle) ; `info`
    // est une sortie locale dont la taille est annoncée dans `cbSize`.
    let result = unsafe { SHQueryRecycleBinW(target, &mut info) };
    if result < 0 {
        return Err(std::io::Error::from_raw_os_error(result));
    }
    let bytes = u64::try_from(info.i64Size).unwrap_or(0);
    let items = u64::try_from(info.i64NumItems).unwrap_or(0);
    Ok(BinContents {
        bytes,
        items,
        listing: bytes.rotate_left(32) ^ items,
        mounted: false,
    })
}

/// Empreinte de la corbeille relue juste avant le vidage : Windows ne donne que la taille
/// et le nombre d'éléments (`SHQueryRecycleBinW`, immédiat).
pub fn recycle_bin_listing(root: &Path) -> std::io::Result<u64> {
    recycle_bin_contents(root).map(|contents| contents.listing)
}

/// Vide la corbeille du lecteur de `root` (`SHEmptyRecycleBinW`, sans la confirmation
/// de Windows : ScanDisk a déjà demandé la sienne). Une corbeille déjà vide n'est pas
/// une erreur.
pub fn empty_recycle_bin(root: &Path) -> std::io::Result<()> {
    let wide = recycle_drive(root);
    let target = wide.as_ref().map_or(ptr::null(), |w| w.as_ptr());
    // SAFETY: chaîne UTF-16 terminée par NUL vivante pendant l'appel (ou nulle : toutes
    // les corbeilles) ; pas de fenêtre parente.
    let result = unsafe { SHEmptyRecycleBinW(ptr::null_mut(), target, SHERB_NOCONFIRMATION) };
    // E_UNEXPECTED : corbeille déjà vide.
    if result >= 0 || result == E_UNEXPECTED {
        Ok(())
    } else {
        Err(std::io::Error::from_raw_os_error(result))
    }
}

/// « Libérer de l'espace » de OneDrive (D9) sur `path` et tout son contenu : chaque
/// fichier du service de synchronisation (placeholder Cloud Files) est marqué « non
/// épinglé » (`FILE_ATTRIBUTE_UNPINNED`, sans `FILE_ATTRIBUTE_PINNED`), comme le fait
/// l'Explorateur, et OneDrive ne le garde plus qu'en ligne. Réversible : un fichier
/// ouvert se télécharge de nouveau.
///
/// Refusé hors d'une racine de synchronisation et à travers un lien (`free_up_check`).
/// Seuls les placeholders sont marqués, et la racine de synchronisation elle-même si
/// c'est elle qui est demandée. Les autres éléments (pas de copie en ligne connue) sont
/// laissés tels quels, et les dossiers ordinaires sont parcourus sans être marqués ; les
/// liens et jonctions ne sont ni marqués ni suivis. Une erreur
/// seulement quand `path` lui-même est illisible ou refusé.
pub fn free_up_space(path: &Path) -> std::io::Result<FreeUpCount> {
    use std::os::windows::fs::MetadataExt;
    std::fs::symlink_metadata(path)?;
    free_up_check(path).map_err(std::io::Error::other)?;
    let registered_root = sync_root_id(path).is_some_and(|root| {
        entry_id(path).is_some_and(|id| id.index == u64::from_ne_bytes(root.to_ne_bytes()))
    });
    let mut count = FreeUpCount::default();
    let mut stack = vec![path.to_path_buf()];
    while let Some(item) = stack.pop() {
        let Ok(meta) = std::fs::symlink_metadata(&item) else {
            count.failed += 1;
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        let eligible = is_placeholder(&item) || (item == path && registered_root);
        if !eligible {
            count.skipped += 1;
        } else {
            let attributes = (meta.file_attributes() | FILE_ATTRIBUTE_UNPINNED)
                & !(FILE_ATTRIBUTE_PINNED | FILE_ATTRIBUTE_NORMAL);
            let wide = to_wide(&item);
            // SAFETY: chemin UTF-16 terminé par NUL, vivant pendant l'appel.
            if unsafe { SetFileAttributesW(wide.as_ptr(), attributes) } == 0 {
                count.failed += 1;
            } else {
                count.marked += 1;
            }
        }
        if meta.is_dir() {
            match std::fs::read_dir(&item) {
                Ok(entries) => stack.extend(entries.flatten().map(|entry| entry.path())),
                Err(_) => count.failed += 1,
            }
        }
    }
    Ok(count)
}

/// Envoie `path` à la corbeille, sans jamais le supprimer définitivement (voir
/// [`recycle`]), s'il est toujours l'élément `expected` juste avant l'opération.
pub fn recycle_only(path: &Path, expected: FileId) -> Result<(), TrashError> {
    recycle::recycle_only(path, expected)
}

/// Mise à la corbeille par `IFileOperation`, avec un suivi qui arrête la suppression d'un
/// élément que Windows ne recyclerait pas (`TSF_DELETE_RECYCLE_IF_POSSIBLE` absent de
/// `PreDeleteItem`) : sans cela, `FOF_NO_UI` le supprime définitivement sans rien dire.
mod recycle {
    use crate::platform::{FileId, RecycleReport, TrashError, recycle_outcome};
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;
    use std::sync::{Arc, Mutex};
    use windows::Win32::Foundation::E_ABORT;
    use windows::Win32::System::Com::{
        CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
    };
    use windows::Win32::UI::Shell::{
        FOF_ALLOWUNDO, FOF_NO_UI, FOFX_EARLYFAILURE, FileOperation, IFileOperation,
        IFileOperationProgressSink, IFileOperationProgressSink_Impl, IShellItem,
        SHCreateItemFromParsingName, TSF_DELETE_RECYCLE_IF_POSSIBLE,
    };
    use windows::core::{HRESULT, PCWSTR, Ref, implement};

    #[implement(IFileOperationProgressSink)]
    struct RecycleOnly {
        report: Arc<Mutex<RecycleReport>>,
    }

    impl RecycleOnly {
        fn note(&self, change: impl FnOnce(&mut RecycleReport)) {
            if let Ok(mut report) = self.report.lock() {
                change(&mut report);
            }
        }
    }

    impl IFileOperationProgressSink_Impl for RecycleOnly_Impl {
        fn StartOperations(&self) -> windows::core::Result<()> {
            Ok(())
        }
        fn FinishOperations(&self, _: HRESULT) -> windows::core::Result<()> {
            Ok(())
        }
        fn PreRenameItem(
            &self,
            _: u32,
            _: Ref<IShellItem>,
            _: &PCWSTR,
        ) -> windows::core::Result<()> {
            Ok(())
        }
        fn PostRenameItem(
            &self,
            _: u32,
            _: Ref<IShellItem>,
            _: &PCWSTR,
            _: HRESULT,
            _: Ref<IShellItem>,
        ) -> windows::core::Result<()> {
            Ok(())
        }
        fn PreMoveItem(
            &self,
            _: u32,
            _: Ref<IShellItem>,
            _: Ref<IShellItem>,
            _: &PCWSTR,
        ) -> windows::core::Result<()> {
            Ok(())
        }
        fn PostMoveItem(
            &self,
            _: u32,
            _: Ref<IShellItem>,
            _: Ref<IShellItem>,
            _: &PCWSTR,
            _: HRESULT,
            _: Ref<IShellItem>,
        ) -> windows::core::Result<()> {
            Ok(())
        }
        fn PreCopyItem(
            &self,
            _: u32,
            _: Ref<IShellItem>,
            _: Ref<IShellItem>,
            _: &PCWSTR,
        ) -> windows::core::Result<()> {
            Ok(())
        }
        fn PostCopyItem(
            &self,
            _: u32,
            _: Ref<IShellItem>,
            _: Ref<IShellItem>,
            _: &PCWSTR,
            _: HRESULT,
            _: Ref<IShellItem>,
        ) -> windows::core::Result<()> {
            Ok(())
        }
        fn PreDeleteItem(&self, flags: u32, _: Ref<IShellItem>) -> windows::core::Result<()> {
            if flags & (TSF_DELETE_RECYCLE_IF_POSSIBLE.0 as u32) == 0 {
                self.note(|r| r.would_delete = true);
                return Err(E_ABORT.into());
            }
            Ok(())
        }
        fn PostDeleteItem(
            &self,
            _: u32,
            _: Ref<IShellItem>,
            result: HRESULT,
            in_bin: Ref<IShellItem>,
        ) -> windows::core::Result<()> {
            self.note(|r| {
                if result.is_err() {
                    r.item_error
                        .get_or_insert_with(|| error_text(&windows::core::Error::from(result)));
                } else if in_bin.is_null() {
                    r.deleted += 1;
                } else {
                    r.recycled += 1;
                }
            });
            Ok(())
        }
        fn PreNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> windows::core::Result<()> {
            Ok(())
        }
        fn PostNewItem(
            &self,
            _: u32,
            _: Ref<IShellItem>,
            _: &PCWSTR,
            _: &PCWSTR,
            _: u32,
            _: HRESULT,
            _: Ref<IShellItem>,
        ) -> windows::core::Result<()> {
            Ok(())
        }
        fn UpdateProgress(&self, _: u32, _: u32) -> windows::core::Result<()> {
            Ok(())
        }
        fn ResetTimer(&self) -> windows::core::Result<()> {
            Ok(())
        }
        fn PauseTimer(&self) -> windows::core::Result<()> {
            Ok(())
        }
        fn ResumeTimer(&self) -> windows::core::Result<()> {
            Ok(())
        }
    }

    /// Message du système, ou le code d'erreur quand il n'en a pas (codes du moteur de
    /// copie du shell, par exemple) : jamais de raison vide.
    fn error_text(error: &windows::core::Error) -> String {
        let message = error.message();
        let message = message.trim();
        if message.is_empty() {
            crate::text::WINDOWS_ERROR_CODE.fill(format!("0x{:08X}", error.code().0 as u32))
        } else {
            message.to_string()
        }
    }

    /// Équilibre un `CoInitializeEx` réussi (y compris `S_FALSE`) par `CoUninitialize`.
    struct ComScope(bool);

    impl Drop for ComScope {
        fn drop(&mut self) {
            if self.0 {
                // SAFETY: appelé sur le thread qui a réussi `CoInitializeEx`.
                unsafe { CoUninitialize() };
            }
        }
    }

    /// Nom accepté par le shell : sans le préfixe `\\?\` (ni `\\?\UNC\`, qui redevient `\\`).
    fn parsing_name(path: &Path) -> Vec<u16> {
        let text = path.as_os_str().to_string_lossy();
        let plain = match text.strip_prefix(r"\\?\UNC\") {
            Some(rest) => format!(r"\\{rest}"),
            None => text.strip_prefix(r"\\?\").unwrap_or(&text).to_string(),
        };
        std::ffi::OsStr::new(&plain)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    }

    pub(super) fn recycle_only(path: &Path, expected: FileId) -> Result<(), TrashError> {
        let failed = |e: windows::core::Error| TrashError::Failed(error_text(&e));
        let report = Arc::new(Mutex::new(RecycleReport::default()));
        let name = parsing_name(path);
        // SAFETY: appels COM sur ce thread après son initialisation (déjà faite par la
        // fenêtre, ou faite ici et défaite par `_com` après la libération des objets COM,
        // déclarés après lui) ; `name` est terminé par NUL et vit jusqu'à la fin.
        let result = unsafe {
            let _com = ComScope(CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok());
            let op: IFileOperation =
                CoCreateInstance(&FileOperation, None, CLSCTX_ALL).map_err(failed)?;
            op.SetOperationFlags(FOF_NO_UI | FOF_ALLOWUNDO | FOFX_EARLYFAILURE)
                .map_err(failed)?;
            let item: IShellItem =
                SHCreateItemFromParsingName(PCWSTR(name.as_ptr()), None).map_err(failed)?;
            let sink: IFileOperationProgressSink = RecycleOnly {
                report: Arc::clone(&report),
            }
            .into();
            op.DeleteItem(&item, &sink).map_err(failed)?;
            // Identité relue juste avant l'action : un autre élément mis à la place depuis
            // la confirmation n'est pas touché.
            if super::entry_id(path) != Some(expected) {
                return Err(TrashError::Changed);
            }
            let done = op.PerformOperations();
            let aborted = op.GetAnyOperationsAborted().map(|a| a.as_bool());
            (done, aborted)
        };
        let mut seen = report.lock().map(|r| r.clone()).unwrap_or_default();
        seen.error = result.0.err().map(|e| error_text(&e));
        seen.aborted = result.1.as_ref().is_ok_and(|a| *a);
        seen.aborted_unknown = result.1.is_err();
        recycle_outcome(&seen, crate::text::GUI_TRASH_ABORTED.get())
    }
}

/// Windows mettrait-il `path` (`size` octets) à la corbeille ? Sinon, pourquoi : partage
/// ou lecteur réseau, lecteur amovible, corbeille désactivée ou trop petite pour ce volume
/// (réglages du compte, `HKCU\…\BitBucket\Volume\{GUID}`). Une raison que cette
/// lecture ne voit pas (stratégie de groupe…) est rattrapée au moment de l'opération.
pub fn recycle_check(path: &Path, size: u64) -> Result<(), NoRecycleBin> {
    use windows_sys::Win32::Storage::FileSystem::GetVolumeNameForVolumeMountPointW;
    let text = path.to_string_lossy();
    let unc =
        text.starts_with(r"\\?\UNC\") || (text.starts_with(r"\\") && !text.starts_with(r"\\?\"));
    let wide = to_wide(path);
    let mut root = vec![0u16; wide.len() + 64];
    let Ok(len) = u32::try_from(root.len()) else {
        return Ok(());
    };
    // SAFETY: `wide` est terminé par NUL ; `root` est un tampon inscriptible de `len` unités.
    let found = unsafe { GetVolumePathNameW(wide.as_ptr(), root.as_mut_ptr(), len) } != 0;
    // SAFETY: `root` est rempli par l'API (chaîne terminée par NUL) quand `found`.
    let drive_type = if found {
        unsafe { GetDriveTypeW(root.as_ptr()) }
    } else {
        0
    };
    let mut volume = [0u16; 64];
    // SAFETY: `root` est terminé par NUL ; `volume` est un tampon de 64 unités, longueur
    // passée exactement (un nom de volume en compte 50).
    let named = found
        && unsafe { GetVolumeNameForVolumeMountPointW(root.as_ptr(), volume.as_mut_ptr(), 64) }
            != 0;
    let (nuke, max) = if named {
        let name =
            String::from_utf16_lossy(&volume[..volume.iter().position(|&c| c == 0).unwrap_or(0)]);
        let guid = name
            .trim_start_matches(r"\\?\Volume")
            .trim_end_matches('\\');
        let key =
            format!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\BitBucket\Volume\{guid}");
        (
            user_dword(&key, "NukeOnDelete"),
            user_dword(&key, "MaxCapacity"),
        )
    } else {
        (None, None)
    };
    match no_recycle_reason(unc, drive_type, nuke, max, size) {
        Some(reason) => Err(reason),
        None => Ok(()),
    }
}

/// Valeur DWORD de `HKEY_CURRENT_USER\key`, `None` si absente.
fn user_dword(key: &str, value: &str) -> Option<u32> {
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
    let (key, value) = (wide_str(key), wide_str(value));
    let mut data = 0u32;
    let mut size = 4u32;
    // SAFETY: `key` et `value` sont terminées par NUL ; `data` reçoit au plus `size` (4)
    // octets, type imposé (DWORD) ; le type renvoyé n'est pas demandé.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            (&raw mut data).cast(),
            &mut size,
        )
    };
    (status == 0).then_some(data)
}

/// « Libérer de l'espace » est-il possible sur `path` ? Il faut que `path` soit dans
/// une racine de synchronisation Cloud Files (OneDrive ou un autre service) : le nom
/// du dossier ne suffit pas, un ancien dossier « OneDrive » garde son nom après la
/// dissociation du compte. Ni `path` ni un de ses dossiers parents ne doit être un lien
/// ou une jonction, qui mènerait ailleurs que le chemin affiché.
pub fn free_up_check(path: &Path) -> Result<(), FreeUpRefusal> {
    let linked = path
        .ancestors()
        .any(|p| std::fs::symlink_metadata(p).is_ok_and(|meta| meta.file_type().is_symlink()));
    if linked {
        return Err(FreeUpRefusal::ThroughLink);
    }
    if !in_sync_root(path) {
        return Err(FreeUpRefusal::NotSynced);
    }
    Ok(())
}

/// Fonctions de `cldapi.dll` (API Cloud Files). Cette bibliothèque manque avant Windows 10
/// 1709, donc sur Windows Server 2016 : importée à la compilation, elle empêcherait ScanDisk
/// d'y démarrer.
struct CloudFiles {
    sync_root_info: SyncRootInfo,
    placeholder_info: PlaceholderInfo,
    placeholder_state: PlaceholderState,
}

/// Fonction rendue par `GetProcAddress`, avant d'avoir sa vraie signature.
type Function = unsafe extern "system" fn() -> isize;
/// `CfGetSyncRootInfoByPath`.
type SyncRootInfo = unsafe extern "system" fn(
    PCWSTR,
    CF_SYNC_ROOT_INFO_CLASS,
    *mut c_void,
    u32,
    *mut u32,
) -> HRESULT;
/// `CfGetPlaceholderInfo`.
type PlaceholderInfo = unsafe extern "system" fn(
    HANDLE,
    CF_PLACEHOLDER_INFO_CLASS,
    *mut c_void,
    u32,
    *mut u32,
) -> HRESULT;
/// `CfGetPlaceholderStateFromAttributeTag`.
type PlaceholderState = unsafe extern "system" fn(u32, u32) -> CF_PLACEHOLDER_STATE;

impl CloudFiles {
    /// Chargée une fois ; `None` si ce Windows ne l'a pas : aucun dossier n'est alors
    /// synchronisé.
    fn get() -> Option<&'static CloudFiles> {
        static API: OnceLock<Option<CloudFiles>> = OnceLock::new();
        API.get_or_init(|| CloudFiles::load("cldapi.dll")).as_ref()
    }

    fn load(library: &str) -> Option<CloudFiles> {
        let module = system_library(library)?;
        // SAFETY: `module` est valide, les noms sont terminés par NUL et les signatures sont
        // celles de windows-sys (cfapi.h).
        unsafe {
            let root = GetProcAddress(module, s!("CfGetSyncRootInfoByPath"))?;
            let info = GetProcAddress(module, s!("CfGetPlaceholderInfo"))?;
            let state = GetProcAddress(module, s!("CfGetPlaceholderStateFromAttributeTag"))?;
            Some(CloudFiles {
                sync_root_info: std::mem::transmute::<Function, SyncRootInfo>(root),
                placeholder_info: std::mem::transmute::<Function, PlaceholderInfo>(info),
                placeholder_state: std::mem::transmute::<Function, PlaceholderState>(state),
            })
        }
    }
}

/// Charge une bibliothèque de System32, jamais du dossier de ScanDisk. Elle reste chargée
/// jusqu'à la fin du processus, comme les fonctions prises dedans.
fn system_library(name: &str) -> Option<HMODULE> {
    let name = to_wide(Path::new(name));
    // SAFETY: nom UTF-16 terminé par NUL, vivant pendant l'appel.
    let module =
        unsafe { LoadLibraryExW(name.as_ptr(), ptr::null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32) };
    (!module.is_null()).then_some(module)
}

/// `path` est-il dans une racine de synchronisation enregistrée (`CfGetSyncRootInfoByPath`) ?
fn in_sync_root(path: &Path) -> bool {
    sync_root_id(path).is_some()
}

/// Identifiant de fichier de la racine de synchronisation qui contient `path`, si elle
/// existe (`CfGetSyncRootInfoByPath`).
fn sync_root_id(path: &Path) -> Option<i64> {
    let cloud = CloudFiles::get()?;
    let wide = to_wide(path);
    let mut info = CF_SYNC_ROOT_BASIC_INFO { SyncRootFileId: 0 };
    let size = u32::try_from(std::mem::size_of::<CF_SYNC_ROOT_BASIC_INFO>()).ok()?;
    let mut returned = 0u32;
    // SAFETY: chemin UTF-16 terminé par NUL, vivant pendant l'appel ; `info` est une
    // sortie locale de la taille annoncée.
    let result = unsafe {
        (cloud.sync_root_info)(
            wide.as_ptr(),
            CF_SYNC_ROOT_INFO_BASIC,
            (&mut info as *mut CF_SYNC_ROOT_BASIC_INFO).cast(),
            size,
            &mut returned,
        )
    };
    (result >= 0).then_some(info.SyncRootFileId)
}

/// `path` est-il un placeholder du service de synchronisation ? Lu sur le point
/// d'analyse lui-même, avec le seul droit « lire les attributs » : rien n'est téléchargé.
fn is_placeholder(path: &Path) -> bool {
    let Some(cloud) = CloudFiles::get() else {
        return false;
    };
    let wide = to_wide(path);
    // SAFETY: `wide` est terminé par NUL ; pas d'attributs de sécurité ni de modèle.
    let raw = unsafe {
        CreateFileW(
            wide.as_ptr(),
            FILE_READ_ATTRIBUTES,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            ptr::null(),
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT,
            ptr::null_mut(),
        )
    };
    if raw == INVALID_HANDLE_VALUE || raw.is_null() {
        return false;
    }
    let handle = OwnedHandle(raw);
    let mut tag = FILE_ATTRIBUTE_TAG_INFO {
        FileAttributes: 0,
        ReparseTag: 0,
    };
    let Ok(size) = u32::try_from(std::mem::size_of::<FILE_ATTRIBUTE_TAG_INFO>()) else {
        return false;
    };
    // SAFETY: poignée valide (vérifiée ci-dessus) ; `tag` est une sortie locale de la
    // taille annoncée.
    let ok = unsafe {
        GetFileInformationByHandleEx(
            handle.0,
            FileAttributeTagInfo,
            (&mut tag as *mut FILE_ATTRIBUTE_TAG_INFO).cast(),
            size,
        )
    };
    // SAFETY: fonction pure sur deux entiers.
    let tagged = ok != 0
        && unsafe { (cloud.placeholder_state)(tag.FileAttributes, tag.ReparseTag) }
            & CF_PLACEHOLDER_STATE_PLACEHOLDER
            != 0;
    // Par défaut, Windows déguise les placeholders aux yeux des processus (pas de point
    // d'analyse visible) : seul le filtre Cloud Files sait les reconnaître.
    tagged || filter_knows_placeholder(cloud, &handle)
}

/// Le filtre Cloud Files connaît-il cette poignée comme un placeholder
/// (`CfGetPlaceholderInfo`, qui échoue avec `ERROR_NOT_A_CLOUD_FILE` sinon) ?
fn filter_knows_placeholder(cloud: &CloudFiles, handle: &OwnedHandle) -> bool {
    // Assez pour l'identité de fichier la plus longue (4 Kio) ; aligné sur 8 octets.
    let mut info = vec![0u64; 520];
    let Ok(size) = u32::try_from(info.len() * std::mem::size_of::<u64>()) else {
        return false;
    };
    let mut returned = 0u32;
    // SAFETY: poignée valide ; `info` est une sortie locale, alignée, de la taille annoncée.
    let result = unsafe {
        (cloud.placeholder_info)(
            handle.0,
            CF_PLACEHOLDER_INFO_BASIC,
            info.as_mut_ptr().cast(),
            size,
            &mut returned,
        )
    };
    let more_data = i32::from_ne_bytes((0x8007_0000_u32 | ERROR_MORE_DATA).to_ne_bytes());
    result >= 0 || result == more_data
}

// --- Droits administrateur ------------------------------------------------------------

/// Le processus a-t-il les droits administrateur (jeton élevé) ? Sans eux, la lecture
/// directe de la MFT est impossible et l'analyse passe par le parcours classique.
pub fn is_elevated() -> bool {
    elevation().unwrap_or(false)
}

/// Le jeton du processus est-il élevé ? `None` s'il est illisible.
pub(super) fn elevation() -> Option<bool> {
    token_elevation(&current_token()?)
}

/// Jeton du processus courant.
fn current_token() -> Option<OwnedHandle> {
    // SAFETY: pseudo-poignée du processus courant, pas à fermer.
    process_token(unsafe { GetCurrentProcess() })
}

/// Jeton d'un processus, dont `process` est une poignée valide.
fn process_token(process: HANDLE) -> Option<OwnedHandle> {
    let mut token: HANDLE = ptr::null_mut();
    // SAFETY: `token` reçoit une poignée valide en cas de succès, fermée par `OwnedHandle`.
    let opened = unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut token) };
    (opened != 0).then(|| OwnedHandle(token))
}

/// Compte et élévation de l'Explorateur qui tient le bureau de la session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SessionShell {
    Absent,
    /// Le compte qui exécute ScanDisk.
    SameAccount {
        elevated: bool,
    },
    /// Un autre compte, ou un compte illisible : celui qui exécute ScanDisk lirait le sien.
    OtherAccount,
}

/// Compte et élévation de l'Explorateur de la session.
pub(super) fn session_shell() -> SessionShell {
    match shell_process(PROCESS_QUERY_LIMITED_INFORMATION) {
        Ok(process) => account_of(process.0),
        Err(shell) => shell,
    }
}

/// Ouvre le processus de l'Explorateur qui tient le bureau de la session, avec les droits
/// `access`. Tant que la poignée existe, elle désigne ce processus et aucun autre.
pub(super) fn shell_process(access: u32) -> Result<OwnedHandle, SessionShell> {
    let shell_pid = || {
        let mut pid = 0u32;
        // SAFETY: fenêtre nulle si aucun Explorateur ne tient le bureau ; l'appel échoue alors,
        // et `pid` reste nul.
        unsafe { GetWindowThreadProcessId(GetShellWindow(), &mut pid) };
        pid
    };
    let pid = shell_pid();
    if pid == 0 {
        return Err(SessionShell::Absent);
    }
    // SAFETY: la poignée est fermée par `OwnedHandle`.
    let process = unsafe { OpenProcess(access, 0, pid) };
    if process.is_null() {
        return Err(SessionShell::OtherAccount);
    }
    let process = OwnedHandle(process);
    // Le numéro a pu être repris par un autre processus avant l'ouverture.
    if shell_pid() == pid {
        Ok(process)
    } else {
        Err(SessionShell::Absent)
    }
}

/// Compte et élévation d'un processus, dont `process` est une poignée valide.
pub(super) fn account_of(process: HANDLE) -> SessionShell {
    let account = process_token(process)
        .and_then(|token| Some((token_sid(&token)?, token_elevation(&token)?)));
    match (account, current_user_sid()) {
        (Some((sid, elevated)), Some(own)) if sid == own => SessionShell::SameAccount { elevated },
        _ => SessionShell::OtherAccount,
    }
}

/// La session est celle d'un autre compte que celui qui exécute ScanDisk (invite validée avec
/// le compte d'un administrateur), ou ScanDisk est administrateur et on ne peut pas le savoir :
/// le registre et les dossiers du compte courant ne sont pas forcément ceux de l'utilisateur.
pub fn other_account() -> bool {
    match session_shell() {
        SessionShell::SameAccount { .. } => false,
        SessionShell::OtherAccount => true,
        SessionShell::Absent => elevation() != Some(false),
    }
}

/// Ce jeton est-il élevé ?
fn token_elevation(token: &OwnedHandle) -> Option<bool> {
    let mut elevation = TOKEN_ELEVATION { TokenIsElevated: 0 };
    let mut returned = 0u32;
    let size = u32::try_from(std::mem::size_of::<TOKEN_ELEVATION>()).ok()?;
    // SAFETY: poignée de jeton valide ; `elevation` est une sortie locale de la taille
    // annoncée ; `returned` est une variable locale.
    let ok = unsafe {
        GetTokenInformation(
            token.0,
            TokenElevation,
            (&mut elevation as *mut TOKEN_ELEVATION).cast(),
            size,
            &mut returned,
        )
    };
    (ok != 0).then_some(elevation.TokenIsElevated != 0)
}

/// La session est celle d'un administrateur sous contrôle de compte, avec un jeton filtré :
/// une invite UAC peut lui donner les droits complets. Faux pour un compte standard (il
/// faudrait un autre compte), pour un processus déjà élevé et quand l'UAC est désactivé.
pub fn can_elevate() -> bool {
    let mut token: HANDLE = ptr::null_mut();
    // SAFETY: pseudo-poignée du processus courant (pas à fermer) ; `token` reçoit une
    // poignée valide en cas de succès, fermée par `OwnedHandle`.
    let opened = unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) };
    if opened == 0 {
        return false;
    }
    let token = OwnedHandle(token);
    let mut kind: TOKEN_ELEVATION_TYPE = 0;
    let mut returned = 0u32;
    let Ok(size) = u32::try_from(std::mem::size_of::<TOKEN_ELEVATION_TYPE>()) else {
        return false;
    };
    // SAFETY: poignée de jeton valide ; `kind` est une sortie locale de la taille annoncée ;
    // `returned` est une variable locale.
    let ok = unsafe {
        GetTokenInformation(
            token.0,
            TokenElevationType,
            (&mut kind as *mut TOKEN_ELEVATION_TYPE).cast(),
            size,
            &mut returned,
        )
    };
    ok != 0 && kind == TokenElevationTypeLimited
}

/// SID du compte qui exécute ScanDisk (`S-1-5-21-…`) : le nom de son dossier dans
/// `$Recycle.Bin` sur chaque lecteur, c'est-à-dire la corbeille que Windows lui montre et
/// que [`empty_recycle_bin`] vide. `None` si le jeton est illisible.
pub fn current_user_sid() -> Option<String> {
    token_sid(&current_token()?)
}

/// SID du compte d'un jeton.
fn token_sid(token: &OwnedHandle) -> Option<String> {
    let mut needed = 0u32;
    // SAFETY: première demande sans tampon (taille nulle) : Windows indique seulement la
    // taille nécessaire dans `needed`.
    unsafe { GetTokenInformation(token.0, TokenUser, ptr::null_mut(), 0, &mut needed) };
    let size = usize::try_from(needed).ok().filter(|&s| s > 0)?;
    // Tampon de mots de 8 octets : aligné pour la structure `TOKEN_USER`.
    let mut buffer = vec![0u64; size.div_ceil(8)];
    // SAFETY: poignée de jeton valide ; tampon local aligné d'au moins `needed` octets.
    let ok = unsafe {
        GetTokenInformation(
            token.0,
            TokenUser,
            buffer.as_mut_ptr().cast(),
            needed,
            &mut needed,
        )
    };
    if ok == 0 {
        return None;
    }
    // SAFETY: en cas de succès, le tampon commence par un `TOKEN_USER` dont le SID pointe
    // dans ce même tampon, vivant jusqu'à la fin de la fonction.
    let sid = unsafe { (*buffer.as_ptr().cast::<TOKEN_USER>()).User.Sid };
    let mut text: *mut u16 = ptr::null_mut();
    // SAFETY: SID valide ; `text` reçoit une chaîne allouée par le système, libérée par
    // `LocalFree` plus bas.
    let converted = unsafe { ConvertSidToStringSidW(sid, &mut text) };
    if converted == 0 || text.is_null() {
        return None;
    }
    // SAFETY: chaîne terminée par NUL, vivante jusqu'à `LocalFree`, libérée une seule fois.
    let sid = unsafe {
        let len = (0..).take_while(|&i| *text.add(i) != 0).count();
        let sid = String::from_utf16_lossy(std::slice::from_raw_parts(text, len));
        LocalFree(text.cast());
        sid
    };
    Some(sid).filter(|s| s.starts_with("S-"))
}

/// Dossier Windows du système en marche (%SystemRoot%, en général `C:\Windows`), lu
/// auprès du système. `None` en cas d'échec.
pub fn system_root() -> Option<PathBuf> {
    const SIZE: u32 = 512;
    let mut buffer = [0u16; SIZE as usize];
    // SAFETY: tampon valide de SIZE caractères ; la fonction y écrit au plus SIZE
    // caractères et renvoie la longueur écrite, ou la taille nécessaire si trop petit.
    let len = unsafe {
        windows_sys::Win32::System::SystemInformation::GetSystemWindowsDirectoryW(
            buffer.as_mut_ptr(),
            SIZE,
        )
    };
    let len = usize::try_from(len)
        .ok()
        .filter(|&len| len > 0 && len < buffer.len())?;
    Some(PathBuf::from(String::from_utf16_lossy(&buffer[..len])))
}

/// Argument de ligne de commande Windows, entre guillemets si nécessaire (règles de
/// `CommandLineToArgvW` : les barres obliques inverses avant un guillemet sont doublées).
fn quote_arg(arg: &str) -> String {
    if !arg.is_empty() && !arg.contains([' ', '\t', '"']) {
        return arg.to_string();
    }
    let mut out = String::from('"');
    let mut backslashes = 0;
    for c in arg.chars() {
        match c {
            '\\' => backslashes += 1,
            '"' => {
                out.push_str(&"\\".repeat(backslashes * 2 + 1));
                out.push('"');
                backslashes = 0;
            }
            _ => {
                out.push_str(&"\\".repeat(backslashes));
                out.push(c);
                backslashes = 0;
            }
        }
    }
    out.push_str(&"\\".repeat(backslashes * 2));
    out.push('"');
    out
}

/// Relance l'exécutable courant avec les droits administrateur (invite du contrôle de
/// compte d'utilisateur) et les arguments donnés. Erreur si l'utilisateur refuse.
pub fn relaunch_elevated(args: &[String]) -> std::io::Result<()> {
    let exe = std::env::current_exe()?;
    let file: Vec<u16> = exe
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let params = wide_str(
        &args
            .iter()
            .map(|a| quote_arg(a))
            .collect::<Vec<_>>()
            .join(" "),
    );
    let verb = wide_str("runas");
    // SAFETY: chaînes UTF-16 terminées par NUL, vivantes pendant l'appel ; pas de fenêtre
    // parente ni de dossier de travail.
    let result = unsafe {
        ShellExecuteW(
            ptr::null_mut(),
            verb.as_ptr(),
            file.as_ptr(),
            params.as_ptr(),
            ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    // Valeur > 32 : succès (convention de ShellExecute).
    if result as isize > 32 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error())
    }
}

/// Santé du disque qui contient `path`, lue sur `\\.\PhysicalDriveN` : SMART d'un disque
/// SATA ou ATA (administrateur), journal de santé d'un disque NVMe. USB et disque virtuel :
/// non disponible ; réseau (chemin UNC ou lecteur réseau) : pas de disque.
pub fn disk_health(path: &Path) -> Health {
    let letter = match path.components().next() {
        Some(Component::Prefix(prefix)) => match prefix.kind() {
            Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => char::from(letter),
            _ => return Err(Unavailable::NotADisk),
        },
        _ => return Err(Unavailable::NotADisk),
    };
    let root = wide_str(&format!("{letter}:\\"));
    // SAFETY: `root` est une chaîne UTF-16 terminée par NUL.
    if unsafe { GetDriveTypeW(root.as_ptr()) } == DRIVE_REMOTE {
        return Err(Unavailable::NotADisk);
    }
    let volume =
        open_device(&format!(r"\\.\{letter}:"), 0).map_err(|_| Unavailable::Unsupported)?;
    // STORAGE_DEVICE_NUMBER : type, numéro du disque, numéro de partition.
    let mut number = [0u8; 12];
    if !device_ioctl(&volume, IOCTL_STORAGE_GET_DEVICE_NUMBER, &[], &mut number) {
        return Err(Unavailable::Unsupported);
    }
    let disk = u32::from_le_bytes([number[4], number[5], number[6], number[7]]);
    let drive = format!(r"\\.\PhysicalDrive{disk}");
    let (bus, model) = {
        let handle = open_device(&drive, 0).map_err(|_| Unavailable::Unsupported)?;
        // STORAGE_PROPERTY_QUERY { StorageDeviceProperty, PropertyStandardQuery }.
        let mut query = [0u8; 12];
        query[..4].copy_from_slice(&StorageDeviceProperty.to_le_bytes());
        query[4..8].copy_from_slice(&PropertyStandardQuery.to_le_bytes());
        let mut descriptor = [0u8; 1024];
        if !device_ioctl(
            &handle,
            IOCTL_STORAGE_QUERY_PROPERTY,
            &query,
            &mut descriptor,
        ) {
            return Err(Unavailable::Unsupported);
        }
        let u32_at = |at: usize| {
            u32::from_le_bytes([
                descriptor[at],
                descriptor[at + 1],
                descriptor[at + 2],
                descriptor[at + 3],
            ])
        };
        // STORAGE_DEVICE_DESCRIPTOR : ProductIdOffset à l'octet 16, BusType à l'octet 28.
        let product = usize::try_from(u32_at(16)).unwrap_or(0);
        let model = descriptor
            .get(product..)
            .filter(|_| product > 0)
            .map(|rest| {
                let end = rest.iter().position(|&b| b == 0).unwrap_or(rest.len());
                String::from_utf8_lossy(&rest[..end]).into_owned()
            })
            .unwrap_or_default();
        (i32::from_le_bytes(u32_at(28).to_le_bytes()), model)
    };
    if bus == BusTypeNvme {
        return nvme_health(&drive, &model);
    }
    if bus != BusTypeSata && bus != BusTypeAta {
        return Err(Unavailable::Unsupported);
    }
    let handle = open_device(&drive, GENERIC_READ | GENERIC_WRITE).map_err(|error| {
        if error == ERROR_ACCESS_DENIED {
            Unavailable::NeedsAdmin
        } else {
            Unavailable::Unsupported
        }
    })?;
    // SENDCMDINPARAMS sans son octet de tampon : taille attendue, registres IDE, disque.
    let command = |feature: u32, size: u32| {
        let mut input = [0u8; 32];
        input[..4].copy_from_slice(&size.to_le_bytes());
        input[4..11].copy_from_slice(&[
            feature as u8,
            1,
            1,
            SMART_CYL_LOW as u8,
            SMART_CYL_HI as u8,
            0xA0 | (((disk & 1) as u8) << 4),
            SMART_CMD as u8,
        ]);
        input[12] = disk as u8;
        input
    };
    // SENDCMDOUTPARAMS : 16 octets d'en-tête puis les données (table de 512 octets).
    let mut data = [0u8; 16 + 512];
    if !device_ioctl(
        &handle,
        SMART_RCV_DRIVE_DATA,
        &command(READ_ATTRIBUTES, 512),
        &mut data,
    ) {
        return Err(Unavailable::Unsupported);
    }
    let attributes = health::parse_ata_attributes(&data[16..]);
    // RETURN SMART STATUS : registres F4h/2Ch au lieu de 4Fh/C2h = seuil dépassé.
    let mut status = [0u8; 16 + 8];
    let failing = device_ioctl(
        &handle,
        SMART_SEND_DRIVE_COMMAND,
        &command(RETURN_SMART_STATUS, 0),
        &mut status,
    ) && status[16 + 3] == 0xF4
        && status[16 + 4] == 0x2C;
    Ok(health::from_ata(&model, &attributes, failing))
}

/// Page 02h des journaux NVMe (`NVME_LOG_PAGE_HEALTH_INFO`, module Storage::Nvme de
/// windows-sys, non activé pour cette seule constante).
const NVME_LOG_HEALTH: u32 = 2;
/// Taille de `STORAGE_PROTOCOL_SPECIFIC_DATA` : dix champs de 32 bits.
const PROTOCOL_DATA_SIZE: usize = 40;

/// Journal de santé d'un disque NVMe (page 02h) par `IOCTL_STORAGE_QUERY_PROPERTY`
/// (`StorageDeviceProtocolSpecificProperty`) : d'abord sans droits, comme Windows le
/// permet d'habitude, puis en lecture-écriture.
fn nvme_health(drive: &str, model: &str) -> Health {
    let mut denied = false;
    for access in [0, GENERIC_READ | GENERIC_WRITE] {
        let handle = match open_device(drive, access) {
            Ok(handle) => handle,
            Err(code) => {
                denied |= code == ERROR_ACCESS_DENIED;
                continue;
            }
        };
        // STORAGE_PROPERTY_QUERY (identifiant, type de requête), puis à l'octet 8 un
        // STORAGE_PROTOCOL_SPECIFIC_DATA : protocole, type de données, page, sous-page,
        // position et taille du journal comptées depuis le début de cette structure.
        let mut query = vec![0u8; 8 + PROTOCOL_DATA_SIZE + health::NVME_HEALTH_LOG_SIZE];
        let fields = [
            StorageDeviceProtocolSpecificProperty as u32,
            PropertyStandardQuery as u32,
            ProtocolTypeNvme as u32,
            NVMeDataTypeLogPage as u32,
            NVME_LOG_HEALTH,
            0,
            PROTOCOL_DATA_SIZE as u32,
            health::NVME_HEALTH_LOG_SIZE as u32,
        ];
        for (i, value) in fields.into_iter().enumerate() {
            query[i * 4..i * 4 + 4].copy_from_slice(&value.to_le_bytes());
        }
        let mut reply = vec![0u8; query.len()];
        if !device_ioctl(&handle, IOCTL_STORAGE_QUERY_PROPERTY, &query, &mut reply) {
            // SAFETY: lecture du code d'erreur du thread, sans effet de bord.
            denied |= unsafe { GetLastError() } == ERROR_ACCESS_DENIED;
            continue;
        }
        // STORAGE_PROTOCOL_DATA_DESCRIPTOR : version et taille, puis la même structure.
        let u32_at = |at: usize| {
            u32::from_le_bytes([reply[at], reply[at + 1], reply[at + 2], reply[at + 3]])
        };
        let offset = usize::try_from(u32_at(8 + 16)).unwrap_or(usize::MAX);
        let length = usize::try_from(u32_at(8 + 20)).unwrap_or(0);
        let log = (8usize)
            .checked_add(offset)
            .and_then(|start| reply.get(start..start.checked_add(length)?));
        return log
            .and_then(|log| health::from_nvme_log(model, log))
            .ok_or(Unavailable::Unsupported);
    }
    Err(if denied {
        Unavailable::NeedsAdmin
    } else {
        Unavailable::Unsupported
    })
}

/// Ouvre un périphérique (`\\.\C:`, `\\.\PhysicalDrive0`) ; `access` 0 suffit pour
/// l'interroger. Erreur : code Windows.
fn open_device(name: &str, access: u32) -> Result<OwnedHandle, u32> {
    let wide: Vec<u16> = std::ffi::OsStr::new(name)
        .encode_wide()
        .chain(Some(0))
        .collect();
    // SAFETY: `wide` est terminé par NUL ; pas d'attributs de sécurité ni de modèle.
    let raw = unsafe {
        CreateFileW(
            wide.as_ptr(),
            access,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            ptr::null(),
            OPEN_EXISTING,
            0,
            ptr::null_mut(),
        )
    };
    if raw == INVALID_HANDLE_VALUE || raw.is_null() {
        // SAFETY: lecture du code d'erreur du thread, sans effet de bord.
        return Err(unsafe { GetLastError() });
    }
    Ok(OwnedHandle(raw))
}

/// `DeviceIoControl` synchrone avec des tampons d'octets ; vrai si l'appel réussit.
fn device_ioctl(handle: &OwnedHandle, code: u32, input: &[u8], output: &mut [u8]) -> bool {
    let (Ok(in_size), Ok(out_size)) = (u32::try_from(input.len()), u32::try_from(output.len()))
    else {
        return false;
    };
    let mut returned = 0u32;
    // SAFETY: poignée valide ; tampons locaux de la taille annoncée ; appel synchrone.
    let ok = unsafe {
        DeviceIoControl(
            handle.0,
            code,
            if input.is_empty() {
                ptr::null()
            } else {
                input.as_ptr().cast()
            },
            in_size,
            output.as_mut_ptr().cast(),
            out_size,
            &mut returned,
            ptr::null_mut(),
        )
    };
    ok != 0
}

/// La langue de l'interface de Windows est le français (toutes variantes régionales).
pub fn ui_language_is_french() -> bool {
    // SAFETY: fonction sans argument ni effet de bord.
    let id = unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() };
    // Langue principale : les 10 bits de poids faible ; 0x0C = LANG_FRENCH.
    id & 0x3ff == 0x0c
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
    fn data_folders_of_programs_come_from_windows() {
        let dirs = app_data_dirs();
        assert_eq!(dirs.len(), 5, "{dirs:?}");
        assert!(dirs.iter().all(|dir| dir.is_absolute()), "{dirs:?}");
        assert!(dirs[1].ends_with("Programs") && dirs[1].starts_with(&dirs[0]));
        assert!(dirs[4].ends_with("ProgramData"), "{dirs:?}");
    }

    #[test]
    fn final_paths_exist_only_on_local_drives() {
        let root = system_root().unwrap();
        let letter = root.to_string_lossy().chars().next().unwrap();
        let found = final_local_path(&root).unwrap();
        assert!(
            found
                .to_string_lossy()
                .eq_ignore_ascii_case(&root.to_string_lossy()),
            "{}",
            found.display()
        );
        for path in [
            r"\\localhost\C$\Windows".to_string(),
            "Windows".to_string(),
            format!("{letter}:Windows"),
            format!(r"{letter}:\absent-{}", std::process::id()),
        ] {
            assert_eq!(final_local_path(Path::new(&path)), None, "{path}");
        }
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

    #[test]
    fn resident_file_counts_its_allocation_size_not_a_cluster() {
        let base = std::env::temp_dir().join(format!("scandisk-resident-{}", std::process::id()));
        std::fs::create_dir_all(&base).unwrap();
        std::fs::write(base.join("petit.txt"), [7u8; 301]).unwrap();
        std::fs::write(base.join("grand.bin"), vec![7u8; 65_537]).unwrap();
        let ctx = VolumeCtx::for_root(&base);
        let mut sizes = std::collections::BTreeMap::new();
        for entry in std::fs::read_dir(&base).unwrap() {
            let entry = entry.unwrap();
            let meta = entry.metadata().unwrap();
            let info = file_info(&ctx, &entry, &meta, false);
            sizes.insert(entry.file_name().into_string().unwrap(), info.allocated);
        }
        let _ = std::fs::remove_dir_all(&base);
        assert_eq!(sizes["petit.txt"], 304, "fichier résident : AllocationSize");
        assert_eq!(sizes["grand.bin"], round_up(65_537, ctx.cluster));
    }

    fn unpinned(path: &Path) -> bool {
        std::fs::symlink_metadata(path).unwrap().file_attributes() & FILE_ATTRIBUTE_UNPINNED != 0
    }

    /// Un dossier nommé « OneDrive » hors de toute racine de synchronisation, comme après
    /// la dissociation du compte : rien n'y est marqué.
    #[test]
    fn free_up_space_needs_a_synchronized_folder() {
        let base = std::env::temp_dir().join(format!("scandisk-unpin-{}", std::process::id()));
        let onedrive = base.join("OneDrive");
        std::fs::create_dir_all(onedrive.join("Factures")).unwrap();
        std::fs::write(onedrive.join("Factures").join("f.pdf"), b"pdf").unwrap();
        let check = free_up_check(&onedrive);
        let result = free_up_space(&onedrive);
        let touched = unpinned(&onedrive) || unpinned(&onedrive.join("Factures").join("f.pdf"));
        let absent = free_up_space(&base.join("absent"));
        let _ = std::fs::remove_dir_all(&base);
        assert_eq!(check, Err(FreeUpRefusal::NotSynced));
        assert!(result.is_err(), "{result:?}");
        assert!(!touched, "fichiers marqués hors synchronisation");
        assert!(absent.is_err());
    }

    /// Windows Server 2016 n'a pas cldapi.dll : l'absence est une réponse, pas une erreur. Une
    /// bibliothèque posée à côté de l'exécutable n'est pas chargée.
    #[test]
    fn cloud_files_are_optional_and_loaded_from_system32_only() {
        assert!(CloudFiles::load("scandisk-absente.dll").is_none());
        let name = "scandisk-essai-cldapi.dll";
        let beside = std::env::current_exe().unwrap().with_file_name(name);
        let system = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32");
        std::fs::copy(system.join("version.dll"), &beside).unwrap();
        let loaded = system_library(name).is_some();
        let _ = std::fs::remove_file(&beside);
        assert!(!loaded, "chargée depuis le dossier de l'exécutable");
        assert!(system_library("version.dll").is_some());
    }

    /// Fonction de cldapi.dll, chargée à l'exécution : importée, elle empêcherait tous ces
    /// tests de démarrer sur Windows Server 2016.
    fn cloud_function(name: windows_sys::core::PCSTR) -> Function {
        let module = system_library("cldapi.dll").expect("cldapi.dll");
        // SAFETY: `module` est valide et `name` est terminé par NUL.
        unsafe { GetProcAddress(module, name) }.expect("fonction de cldapi.dll")
    }

    /// Racine de synchronisation Cloud Files jetable, désinscrite et effacée à la fin.
    struct TestSyncRoot(PathBuf);

    impl TestSyncRoot {
        fn new(name: &str) -> Self {
            use windows_sys::Win32::Storage::CloudFilters::{
                CF_HARDLINK_POLICY_NONE, CF_HYDRATION_POLICY, CF_HYDRATION_POLICY_PARTIAL,
                CF_INSYNC_POLICY_NONE, CF_PLACEHOLDER_MANAGEMENT_POLICY_DEFAULT,
                CF_POPULATION_POLICY, CF_POPULATION_POLICY_ALWAYS_FULL, CF_REGISTER_FLAG_NONE,
                CF_REGISTER_FLAGS, CF_SYNC_POLICIES, CF_SYNC_REGISTRATION,
            };
            type Register = unsafe extern "system" fn(
                PCWSTR,
                *const CF_SYNC_REGISTRATION,
                *const CF_SYNC_POLICIES,
                CF_REGISTER_FLAGS,
            ) -> HRESULT;
            let base = std::env::temp_dir().join(format!("scandisk-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&base);
            std::fs::create_dir_all(base.join("OneDrive")).unwrap();
            let root = Self(base);
            let provider = wide_str("ScanDisk essai");
            let version = wide_str("1");
            let identity = b"scandisk-essai";
            let registration = CF_SYNC_REGISTRATION {
                StructSize: u32::try_from(std::mem::size_of::<CF_SYNC_REGISTRATION>()).unwrap(),
                ProviderName: provider.as_ptr(),
                ProviderVersion: version.as_ptr(),
                SyncRootIdentity: identity.as_ptr().cast(),
                SyncRootIdentityLength: u32::try_from(identity.len()).unwrap(),
                FileIdentity: ptr::null(),
                FileIdentityLength: 0,
                ProviderId: windows_sys::core::GUID::from_u128(
                    0x7c3f_52a1_0d4e_4b8a_9e61_2f0c_5a7d_19e3,
                ),
            };
            let policies = CF_SYNC_POLICIES {
                StructSize: u32::try_from(std::mem::size_of::<CF_SYNC_POLICIES>()).unwrap(),
                Hydration: CF_HYDRATION_POLICY {
                    Primary: CF_HYDRATION_POLICY_PARTIAL,
                    Modifier: 0,
                },
                Population: CF_POPULATION_POLICY {
                    Primary: CF_POPULATION_POLICY_ALWAYS_FULL,
                    Modifier: 0,
                },
                InSync: CF_INSYNC_POLICY_NONE,
                HardLink: CF_HARDLINK_POLICY_NONE,
                PlaceholderManagement: CF_PLACEHOLDER_MANAGEMENT_POLICY_DEFAULT,
            };
            let wide = to_wide(&root.root());
            let register = cloud_function(s!("CfRegisterSyncRoot"));
            // SAFETY: signature de cfapi.h ; chaînes et structures locales, vivantes pendant
            // l'appel.
            let result = unsafe {
                std::mem::transmute::<Function, Register>(register)(
                    wide.as_ptr(),
                    &registration,
                    &policies,
                    CF_REGISTER_FLAG_NONE,
                )
            };
            assert!(result >= 0, "CfRegisterSyncRoot : {result:#x}");
            root
        }

        fn root(&self) -> PathBuf {
            self.0.join("OneDrive")
        }

        /// Fait de `path` (déjà présent sous la racine) un placeholder synchronisé.
        fn placeholder(&self, path: &Path) {
            use windows_sys::Win32::Storage::CloudFilters::{
                CF_CONVERT_FLAG_MARK_IN_SYNC, CF_CONVERT_FLAGS,
            };
            type Convert = unsafe extern "system" fn(
                HANDLE,
                *const c_void,
                u32,
                CF_CONVERT_FLAGS,
                *mut i64,
                *mut c_void,
            ) -> HRESULT;
            let wide = to_wide(path);
            // SAFETY: `wide` est terminé par NUL ; pas d'attributs de sécurité ni de modèle.
            let raw = unsafe {
                CreateFileW(
                    wide.as_ptr(),
                    GENERIC_READ | GENERIC_WRITE,
                    FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                    ptr::null(),
                    OPEN_EXISTING,
                    FILE_FLAG_BACKUP_SEMANTICS,
                    ptr::null_mut(),
                )
            };
            assert!(
                raw != INVALID_HANDLE_VALUE && !raw.is_null(),
                "{}",
                path.display()
            );
            let handle = OwnedHandle(raw);
            let id = b"id";
            let convert = cloud_function(s!("CfConvertToPlaceholder"));
            // SAFETY: signature de cfapi.h (le dernier pointeur est un OVERLAPPED, ici nul) ;
            // poignée valide, identité locale de la longueur annoncée, appel synchrone.
            let result = unsafe {
                std::mem::transmute::<Function, Convert>(convert)(
                    handle.0,
                    id.as_ptr().cast(),
                    2,
                    CF_CONVERT_FLAG_MARK_IN_SYNC,
                    ptr::null_mut(),
                    ptr::null_mut(),
                )
            };
            assert!(
                result >= 0,
                "CfConvertToPlaceholder {} : {result:#x}",
                path.display()
            );
        }
    }

    impl Drop for TestSyncRoot {
        fn drop(&mut self) {
            type Unregister = unsafe extern "system" fn(PCWSTR) -> HRESULT;
            let wide = to_wide(&self.root());
            let unregister = cloud_function(s!("CfUnregisterSyncRoot"));
            // SAFETY: signature de cfapi.h ; chemin UTF-16 terminé par NUL, vivant pendant
            // l'appel.
            unsafe {
                std::mem::transmute::<Function, Unregister>(unregister)(wide.as_ptr());
            }
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// Dans une vraie racine de synchronisation : seuls les placeholders (et la racine
    /// enregistrée, quand c'est elle qui est demandée) sont marqués. Un dossier ordinaire
    /// sélectionné est parcouru sans être marqué, un fichier local reste tel quel, un lien
    /// n'est pas suivi, et un chemin qui passe par une jonction est refusé.
    #[test]
    fn free_up_space_unpins_only_the_placeholders_of_a_sync_root() {
        if CloudFiles::get().is_none() {
            eprintln!("cldapi.dll absente : aucune racine de synchronisation possible ici");
            return;
        }
        let sync = TestSyncRoot::new("unpin-sync");
        let root = sync.root();
        let factures = root.join("Factures");
        let outside = sync.0.join("ailleurs");
        std::fs::create_dir_all(&factures).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(factures.join("f.pdf"), b"pdf").unwrap();
        std::fs::write(root.join("local.txt"), b"pas encore en ligne").unwrap();
        std::fs::create_dir_all(root.join("Local")).unwrap();
        std::fs::write(root.join("Local").join("l.txt"), b"local").unwrap();
        std::fs::write(outside.join("hors.txt"), b"x").unwrap();
        sync.placeholder(&factures);
        sync.placeholder(&factures.join("f.pdf"));
        let linked = std::os::windows::fs::symlink_dir(&outside, root.join("lien")).is_ok();
        let junction = sync.0.join("jonction");
        let joined = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(&junction)
            .arg(&root)
            .output()
            .is_ok_and(|out| out.status.success());

        assert_eq!(free_up_check(&root.join("Local")), Ok(()));
        let local = free_up_space(&root.join("Local")).unwrap();
        assert_eq!(
            local,
            FreeUpCount {
                marked: 0,
                skipped: 2,
                failed: 0
            },
            "dossier ordinaire sélectionné : rien à marquer"
        );
        assert!(!unpinned(&root.join("Local")));

        assert_eq!(free_up_check(&root), Ok(()));
        let count = free_up_space(&root).unwrap();
        assert_eq!(
            count,
            FreeUpCount {
                marked: 3,
                skipped: 3,
                failed: 0
            }
        );
        assert!(!unpinned(&root.join("Local").join("l.txt")));
        assert!(unpinned(&root));
        assert!(unpinned(&factures.join("f.pdf")));
        assert!(!unpinned(&root.join("local.txt")), "fichier local marqué");
        assert!(linked, "lien symbolique non créé");
        assert!(!unpinned(&outside.join("hors.txt")), "lien suivi");
        assert!(joined, "jonction non créée");
        assert_eq!(
            free_up_check(&junction.join("Factures")),
            Err(FreeUpRefusal::ThroughLink)
        );
        assert!(free_up_space(&junction.join("Factures")).is_err());
    }
}

#[cfg(test)]
mod elevation_tests {
    use super::quote_arg;

    #[test]
    fn arguments_are_quoted_for_the_command_line() {
        assert_eq!(quote_arg(r"C:\"), r"C:\");
        assert_eq!(quote_arg(r"C:\Program Files\"), r#""C:\Program Files\\""#);
        assert_eq!(quote_arg("a\"b"), r#""a\"b""#);
        assert_eq!(quote_arg(""), r#""""#);
    }
}
