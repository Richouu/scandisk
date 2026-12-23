//! Implémentation Unix (Linux en priorité).

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs::{DirEntry, Metadata};
use std::io::Read;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use super::udisks::{Answer, Disk, Udisks};
use super::{
    BinContents, FileId, FileInfo, FreeUpCount, FreeUpRefusal, MountPlace, MountTable,
    NoRecycleBin, Place, Places, ScreenRect, Space, TrashError, Volume, VolumeKind,
};
use crate::health::{self, Health, Unavailable};
use crate::machine::Machine;
use crate::programs::{EntryId, EntryState, RawList};
use crate::text::COLON;
use crate::uninstall::{Guarded, MsiContext, MsiState, Outcome, Refusal, Rights, System};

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

/// Identité de l'élément lui-même (un lien n'est pas suivi).
pub fn entry_id(path: &Path) -> Option<FileId> {
    std::fs::symlink_metadata(path)
        .ok()
        .map(|meta| id_of(&meta))
}

/// Identifiant du système de fichiers contenant l'élément.
pub fn device_id(_path: &Path, meta: &Metadata) -> Option<u64> {
    Some(meta.dev())
}

/// Contenu seulement en ligne : inconnu hors de Windows.
pub fn online_only(_meta: &Metadata) -> bool {
    false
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

/// Numéro d'inode de la racine de tout sous-volume btrfs.
const BTRFS_SUBVOLUME_ROOT: u64 = 256;

/// Où compter les dossiers du disque btrfs de `walk` visibles à plusieurs endroits sous
/// `whole`, l'analyse dont `walk` fait partie. `/home` est souvent un sous-volume monté du
/// même disque que « / », et peut aussi être visible ailleurs : monté deux fois, ou dans le
/// sous-volume de tête. `cross` : les autres disques sont traversés aussi. Renvoie aussi la
/// place de `walk`.
pub fn shared_places(
    whole: &Path,
    walk: &Path,
    excluded: &[PathBuf],
    cross: bool,
) -> (Places, Place) {
    let Ok(content) = std::fs::read("/proc/self/mountinfo") else {
        return Default::default();
    };
    let mounts = visible_mounts(&content);
    let subvolume = |path: &Path| entry_id(path).is_some_and(|id| id.index == BTRFS_SUBVOLUME_ROOT);
    let places = places_within(&mounts, whole, walk, excluded, cross, subvolume);
    let place = place_of(&places, walk);
    (by_folder(places), place)
}

fn places_within(
    mounts: &BTreeMap<PathBuf, Mounted>,
    whole: &Path,
    walk: &Path,
    excluded: &[PathBuf],
    cross: bool,
    subvolume: impl Fn(&Path) -> bool,
) -> HashMap<PathBuf, Place> {
    let disk = |path: &Path| holder(mounts, path).map(|(_, mount)| &mount.device);
    // Un autre disque, laissé de côté par l'analyse entière, a ses propres sous-volumes.
    let part = walk.starts_with(whole) && disk(whole) == disk(walk);
    let root = if part { whole } else { walk };
    places_under(mounts, root, excluded, cross, subvolume)
}

/// Montage visible, relevé dans `mountinfo`.
struct Mounted {
    id: Vec<u8>,
    parent: Vec<u8>,
    device: Vec<u8>,
    /// Dossier du système de fichiers monté à cet endroit.
    inside: PathBuf,
    btrfs: bool,
    network: bool,
}

/// Montages visibles, par point de montage : un montage posé plus tard sur le même dossier,
/// ou sur un dossier au-dessus, cache les précédents.
fn visible_mounts(content: &[u8]) -> BTreeMap<PathBuf, Mounted> {
    let mut mounts: Vec<(PathBuf, Mounted)> = Vec::new();
    for line in content.split(|&b| b == b'\n') {
        let fields: Vec<&[u8]> = line.split(|&b| b == b' ').collect();
        let (Some(mount_point), Some(sep)) =
            (fields.get(4), fields.iter().position(|f| *f == b"-"))
        else {
            continue;
        };
        let fs_type = fields.get(sep + 1).copied().unwrap_or_default();
        let mounted = Mounted {
            id: fields[0].to_vec(),
            parent: fields[1].to_vec(),
            device: fields[2].to_vec(),
            inside: unescape_mount_path(fields[3]),
            btrfs: fs_type == b"btrfs",
            network: NETWORK_FS.iter().any(|t| t.as_bytes() == fs_type),
        };
        mounts.push((unescape_mount_path(mount_point), mounted));
    }
    let places: HashSet<(&[u8], &Path)> = mounts
        .iter()
        .map(|(path, mount)| (mount.parent.as_slice(), path.as_path()))
        .collect();
    let mut hidden: HashSet<&[u8]> = HashSet::new();
    // Un montage vient toujours après celui qui le porte.
    for (path, mount) in &mounts {
        let covered = |dir: &Path| places.contains(&(mount.parent.as_slice(), dir));
        if hidden.contains(mount.parent.as_slice()) || path.ancestors().skip(1).any(covered) {
            hidden.insert(&mount.id);
        }
    }
    let hidden: HashSet<Vec<u8>> = hidden.into_iter().map(<[u8]>::to_vec).collect();
    mounts.retain(|(_, mount)| !hidden.contains(&mount.id));
    mounts.into_iter().collect()
}

/// Montage qui contient `path`.
fn holder<'a>(
    mounts: &'a BTreeMap<PathBuf, Mounted>,
    path: &Path,
) -> Option<(&'a PathBuf, &'a Mounted)> {
    path.ancestors().find_map(|dir| mounts.get_key_value(dir))
}

/// Un dossier du disque, et l'endroit où il est visible.
struct Region {
    inside: PathBuf,
    place: PathBuf,
}

/// Dossiers et fichiers du disque visibles à plusieurs endroits sous `root`, et ce que
/// l'analyse en fait à chacun. Un dossier est compté au premier endroit où il se voit : un
/// autre montage peut le cacher à l'un et pas à l'autre.
fn places_under(
    mounts: &BTreeMap<PathBuf, Mounted>,
    root: &Path,
    excluded: &[PathBuf],
    cross: bool,
    subvolume: impl Fn(&Path) -> bool,
) -> HashMap<PathBuf, Place> {
    let mut places = HashMap::new();
    let Some((mount_point, disk)) = holder(mounts, root).filter(|(_, mount)| mount.btrfs) else {
        return places;
    };
    let inside_disk = |path: &Path, from: &Path, inside: &Path| {
        path.strip_prefix(from).ok().map(|below| inside.join(below))
    };
    let Some(inside) = inside_disk(root, mount_point, &disk.inside) else {
        return places;
    };
    let skipped = |dir: &Path| excluded.iter().any(|path| path == dir);
    let same = |mount: &Mounted| mount.device == disk.device;
    let reached = |path: &Path| {
        path.ancestors().take_while(|dir| *dir != root).all(|dir| {
            !skipped(dir)
                && mounts
                    .get(dir)
                    .is_none_or(|mount| same(mount) || (cross && !mount.network))
        })
    };
    let below: Vec<(&PathBuf, &Mounted)> = mounts
        .iter()
        .filter(|(path, _)| *path != root && path.starts_with(root) && reached(path))
        .collect();
    let mut regions: Vec<Region> = below
        .iter()
        .filter(|(_, mount)| same(mount))
        .map(|(path, mount)| Region {
            inside: mount.inside.clone(),
            place: (*path).clone(),
        })
        .collect();
    if regions.is_empty() {
        return places;
    }
    // L'ordre de préférence : un sous-volume là où il est monté plutôt que dans celui qui le
    // contient, puis un dossier à sa place plutôt qu'à travers un montage lié.
    regions.sort_by_cached_key(|region| {
        (
            !subvolume(&region.place),
            std::cmp::Reverse(region.inside.components().count()),
            region.place.components().count(),
            region.place.clone(),
        )
    });
    let depth = inside.components().count();
    let first = regions.partition_point(|region| {
        subvolume(&region.place) && region.inside.components().count() > depth
    });
    regions.insert(
        first,
        Region {
            inside,
            place: root.to_path_buf(),
        },
    );

    // Endroit où un dossier du disque se voit dans une région, si rien ne l'y cache.
    let seen = |region: &Region, inside: &Path| {
        let path = region.place.join(inside.strip_prefix(&region.inside).ok()?);
        path.ancestors()
            .take_while(|dir| *dir != region.place)
            .all(|dir| !mounts.contains_key(dir) && !skipped(dir))
            .then_some(path)
    };
    // Un dossier ne change d'endroit que là où une région commence, ou là où un montage ou un
    // dossier exclu la cache.
    let mut turns: BTreeSet<PathBuf> = BTreeSet::new();
    for region in &regions {
        let hides = mounts.keys().chain(excluded);
        let hidden = hides
            .filter(|path| **path != region.place)
            .filter_map(|path| inside_disk(path, &region.place, &region.inside));
        for turn in hidden.chain([region.inside.clone()]) {
            turns.extend(turn.ancestors().map(Path::to_path_buf));
        }
    }
    for turn in &turns {
        let mut found = regions.iter().filter_map(|region| seen(region, turn));
        if let Some(path) = found.next() {
            places.insert(path, Place::Counted);
        }
        places.extend(found.map(|path| (path, Place::Elsewhere)));
    }
    // Pour atteindre un dossier compté, ou un autre disque, à travers un dossier compté ailleurs.
    let counted = places.iter().filter(|(_, place)| **place == Place::Counted);
    let others = below.iter().filter(|(_, mount)| !same(mount));
    let targets: Vec<PathBuf> = counted
        .map(|(path, _)| path.clone())
        .chain(others.map(|(path, _)| (*path).clone()))
        .collect();
    for target in targets {
        for dir in target.ancestors().skip(1).take_while(|dir| *dir != root) {
            if let Some(place) = places.get_mut(dir) {
                if *place == Place::Elsewhere {
                    *place = Place::Crossed;
                }
            }
        }
    }
    places
}

/// Ce que l'analyse fait de `path`, d'après lui ou le dossier connu qui le contient.
fn place_of(places: &HashMap<PathBuf, Place>, path: &Path) -> Place {
    if let Some(place) = places.get(path) {
        return *place;
    }
    match path.ancestors().find_map(|dir| places.get(dir)) {
        None | Some(Place::Counted) => Place::Counted,
        Some(_) => Place::Elsewhere,
    }
}

fn by_folder(places: HashMap<PathBuf, Place>) -> Places {
    let mut folders = Places::default();
    for (path, place) in places {
        if let (Some(folder), Some(name)) = (path.parent(), path.file_name()) {
            let names = folders.entry(folder.to_path_buf()).or_default();
            names.insert(name.to_owned(), place);
        }
    }
    folders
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

/// Systèmes de fichiers « réels » proposés dans la liste des volumes.
const LOCAL_FS: &[&str] = &[
    "ext2", "ext3", "ext4", "btrfs", "xfs", "f2fs", "vfat", "exfat", "ntfs", "ntfs3", "fuseblk",
    "zfs", "bcachefs", "jfs", "reiserfs", "hfsplus", "nilfs2", "udf", "iso9660",
];

/// Une ligne utile de `mountinfo`.
struct MountEntry {
    /// Dossier du système de fichiers monté à cet endroit : `/` pour un montage entier,
    /// un sous-dossier pour un montage lié (`mount --bind`).
    root: PathBuf,
    mount_point: PathBuf,
    fs_type: String,
    source: String,
}

fn parse_mount_entries(content: &[u8]) -> Vec<MountEntry> {
    let mut entries = Vec::new();
    for line in content.split(|&b| b == b'\n') {
        let fields: Vec<&[u8]> = line.split(|&b| b == b' ').collect();
        let (Some(mount_point), Some(sep)) =
            (fields.get(4), fields.iter().position(|f| *f == b"-"))
        else {
            continue;
        };
        let text = |i: usize| {
            String::from_utf8_lossy(fields.get(i).copied().unwrap_or_default()).into_owned()
        };
        entries.push(MountEntry {
            root: unescape_mount_path(fields.get(3).copied().unwrap_or_default()),
            mount_point: unescape_mount_path(mount_point),
            fs_type: text(sep + 1),
            source: unescape_mount_path(fields.get(sep + 2).copied().unwrap_or_default())
                .to_string_lossy()
                .into_owned(),
        });
    }
    entries
}

/// Sélectionne les volumes intéressants : systèmes de fichiers réels ou réseau, hors
/// pseudo-systèmes (`/proc`, `/sys`, `/dev`, `/run` sauf `/run/media`), un par point
/// de montage, triés par chemin.
fn select_volumes(entries: Vec<MountEntry>) -> Vec<Volume> {
    let mut volumes: Vec<Volume> = Vec::new();
    for entry in entries {
        let network = NETWORK_FS.contains(&entry.fs_type.as_str());
        if !network && !LOCAL_FS.contains(&entry.fs_type.as_str()) {
            continue;
        }
        let mp = &entry.mount_point;
        let hidden = ["/proc", "/sys", "/dev", "/run"]
            .iter()
            .any(|p| mp.starts_with(p))
            && !mp.starts_with("/run/media");
        if hidden || volumes.iter().any(|v| &v.mount_point == mp) {
            continue;
        }
        let kind = if network {
            VolumeKind::Network
        } else if matches!(entry.fs_type.as_str(), "iso9660" | "udf") {
            VolumeKind::Optical
        } else if is_removable_device(&entry.source) {
            VolumeKind::Removable
        } else {
            VolumeKind::Fixed
        };
        volumes.push(Volume {
            mount_point: entry.mount_point,
            label: entry.source,
            fs_type: entry.fs_type,
            kind,
            space: None,
        });
    }
    volumes.sort_by(|a, b| a.mount_point.cmp(&b.mount_point));
    volumes
}

/// Périphérique amovible (clé USB, carte SD, disque USB) d'après sysfs : drapeau
/// `removable` du disque, ou disque relié par un bus USB / MMC. Faux si inconnu.
fn is_removable_device(source: &str) -> bool {
    let Some(name) = Path::new(source).file_name() else {
        return false;
    };
    let Ok(dev) = std::fs::canonicalize(Path::new("/sys/class/block").join(name)) else {
        return false;
    };
    let bus = dev.to_string_lossy();
    if bus.contains("/usb") || bus.contains("/mmc") {
        return true;
    }
    // Pour une partition, le drapeau est porté par le disque parent.
    let disk = if dev.join("partition").exists() {
        dev.parent().map(Path::to_path_buf).unwrap_or(dev)
    } else {
        dev
    };
    std::fs::read_to_string(disk.join("removable")).is_ok_and(|v| v.trim() == "1")
}

/// Espace total et libre du système de fichiers qui contient `path`.
pub fn space_of_path(path: &Path) -> Option<Space> {
    space_of(path)
}

fn space_of(path: &Path) -> Option<Space> {
    let st = rustix::fs::statvfs(path).ok()?;
    let unit = st.f_frsize;
    Some(Space {
        total: st.f_blocks.saturating_mul(unit),
        free: st.f_bavail.saturating_mul(unit),
    })
}

/// Volumes montés, avec leur espace. Les montages réseau sont interrogés aussi :
/// appeler cette fonction hors du thread de l'interface (un serveur absent peut bloquer).
pub fn list_volumes() -> Vec<Volume> {
    let Ok(content) = std::fs::read("/proc/self/mountinfo") else {
        return vec![Volume {
            mount_point: PathBuf::from("/"),
            label: String::new(),
            fs_type: String::new(),
            kind: VolumeKind::Fixed,
            space: space_of(Path::new("/")),
        }];
    };
    let mut volumes = select_volumes(parse_mount_entries(&content));
    for volume in &mut volumes {
        volume.space = space_of(&volume.mount_point);
    }
    volumes
}

/// Délai laissé à smartctl : un disque ou un pont USB qui ne répond plus le bloquerait
/// jusqu'à ses propres délais (40 s observées).
const SMARTCTL_TIMEOUT: Duration = Duration::from_secs(10);

/// Santé du disque qui contient `path` : relevé gardé par UDisks2, sans droits root, puis
/// smartctl en secours. Un volume réparti sur plusieurs disques (RAID, LVM, btrfs) prend la
/// santé du moins bon.
pub fn disk_health(path: &Path) -> Health {
    let content = std::fs::read("/proc/self/mountinfo").map_err(|_| Unavailable::Unsupported)?;
    let source = parse_mount_entries(&content)
        .into_iter()
        .filter(|entry| path.starts_with(&entry.mount_point))
        .max_by_key(|entry| entry.mount_point.as_os_str().len())
        .map(|entry| entry.source)
        .filter(|source| source.starts_with("/dev/"))
        .ok_or(Unavailable::NotADisk)?;
    let name = std::fs::canonicalize(&source)
        .ok()
        .and_then(|dev| Some(dev.file_name()?.to_str()?.to_owned()))
        .ok_or(Unavailable::NotADisk)?;
    let sys = Path::new("/sys/class/block");
    let disks = disks_behind(sys, Path::new("/sys/fs/btrfs"), &name);
    let hidden = disks.hidden()?;
    let udisks = Udisks::open();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs() as i64);
    let read = disks.found.into_iter().map(|name| {
        let describe = |file: &str| {
            std::fs::read_to_string(sys.join(&name).join("device").join(file)).unwrap_or_default()
        };
        let disk = Disk {
            model: describe("model").trim().to_owned(),
            serial: describe("serial").trim().to_owned(),
            name,
        };
        let answer = match &udisks {
            Ok(udisks) => udisks.health(&disk, now),
            Err(Answer::Missing) => Answer::Missing,
            Err(_) => Answer::NoSmart,
        };
        first_proof(answer, || smartctl_health(&disk.name))
    });
    health::worst(read.chain(hidden.map(Err)))
}

/// UDisks2 d'abord, smartctl s'il ne sait rien. Sans aucun des deux, la raison donnée est
/// celle sur laquelle l'utilisateur peut agir.
fn first_proof(udisks: Answer, smartctl: impl FnOnce() -> Health) -> Health {
    let known = match udisks {
        Answer::Read(Ok(health)) => return Ok(health),
        Answer::Read(Err(reason)) => Some(reason),
        Answer::Missing => None,
        Answer::NoSmart => return smartctl(),
    };
    smartctl().map_err(|error| match (known, error) {
        (Some(reason), _) => reason,
        (None, Unavailable::NeedsAdmin | Unavailable::ToolMissing) => Unavailable::UdisksMissing,
        (None, error) => error,
    })
}

/// `smartctl -j -a -n standby` sur le disque entier (smartmontools, en root ; un disque en
/// veille n'est pas réveillé).
fn smartctl_health(disk: &str) -> Health {
    let mut smartctl = Command::new("smartctl");
    smartctl
        .args(["-j", "-a", "-n", "standby"])
        .arg(Path::new("/dev").join(disk));
    let stdout = output_within(smartctl, SMARTCTL_TIMEOUT)
        .map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => Unavailable::ToolMissing,
            _ => Unavailable::Unsupported,
        })?
        .ok_or(Unavailable::NoAnswer)?;
    health::from_smartctl_json(&String::from_utf8_lossy(&stdout))
}

/// Sortie standard de `command`, ou `None` s'il n'a pas fini dans `limit` : il est alors
/// arrêté.
fn output_within(mut command: Command, limit: Duration) -> std::io::Result<Option<Vec<u8>>> {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let reader = child.stdout.take().map(|mut out| {
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            let _ = out.read_to_end(&mut bytes);
            bytes
        })
    });
    let start = Instant::now();
    while child.try_wait()?.is_none() {
        if start.elapsed() >= limit {
            let _ = child.kill();
            let _ = child.wait();
            return Ok(None);
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    Ok(Some(reader.and_then(|r| r.join().ok()).unwrap_or_default()))
}

/// Disques d'un volume, et ce qui manque pour les connaître tous.
#[derive(Debug, Default, PartialEq, Eq)]
struct Disks {
    found: BTreeSet<String>,
    /// Une partie du volume n'est pas un disque (boucle, zram).
    not_a_disk: bool,
    /// Un membre est absent (RAID dégradé) ou introuvable.
    missing: bool,
}

impl Disks {
    /// Raison à ajouter à la santé des disques trouvés quand il en manque : ceux qui restent
    /// ne prouvent rien pour le volume entier. `Err` : aucun disque à lire.
    fn hidden(&self) -> Result<Option<Unavailable>, Unavailable> {
        match (self.found.is_empty(), self.missing, self.not_a_disk) {
            (true, false, _) => Err(Unavailable::NotADisk),
            (true, true, _) => Err(Unavailable::MissingDisk),
            (false, false, false) => Ok(None),
            (false, _, _) => Ok(Some(Unavailable::MissingDisk)),
        }
    }
}

/// Disques entiers derrière le périphérique `name` (`sys` : `/sys/class/block`, `btrfs` :
/// `/sys/fs/btrfs`).
fn disks_behind(sys: &Path, btrfs: &Path, name: &str) -> Disks {
    let mut disks = Disks::default();
    let volume = names_in(btrfs)
        .into_iter()
        .map(|id| btrfs.join(id))
        .find(|volume| volume.join("devices").join(name).exists());
    let Some(volume) = volume else {
        physical_disks(sys, name, 0, &mut disks);
        return disks;
    };
    let members = names_in(&volume.join("devices"));
    let known = names_in(&volume.join("devinfo"));
    disks.missing = known.len() > members.len()
        || known
            .iter()
            .any(|id| counter(&volume.join("devinfo").join(id).join("missing")) > 0);
    for member in members {
        physical_disks(sys, &member, 0, &mut disks);
    }
    disks
}

/// Nombre écrit dans un fichier de sysfs ; 0 si le fichier n'existe pas.
fn counter(file: &Path) -> u64 {
    std::fs::read_to_string(file)
        .ok()
        .and_then(|text| text.trim().parse().ok())
        .unwrap_or(0)
}

fn names_in(dir: &Path) -> Vec<String> {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .collect()
}

/// Tous les disques entiers sous un périphérique bloc : un RAID logiciel ou un volume LVM en
/// a souvent plusieurs.
fn physical_disks(sys: &Path, name: &str, depth: usize, disks: &mut Disks) {
    let entry = sys.join(name);
    if depth > 8 || !entry.exists() {
        disks.missing = true;
        return;
    }
    disks.missing |= counter(&entry.join("md/degraded")) > 0;
    let slaves = names_in(&entry.join("slaves"));
    if !slaves.is_empty() {
        for slave in slaves {
            physical_disks(sys, &slave, depth + 1, disks);
        }
    } else if entry.join("partition").exists() {
        let parent = std::fs::canonicalize(&entry)
            .ok()
            .and_then(|path| Some(path.parent()?.file_name()?.to_str()?.to_owned()));
        match parent {
            Some(parent) => physical_disks(sys, &parent, depth + 1, disks),
            None => disks.missing = true,
        }
    } else if let Some(disk) = whole_disk(sys, name) {
        disks.found.insert(disk);
    } else {
        disks.not_a_disk = true;
    }
}

/// Disque entier sous un périphérique bloc (`sys` : `/sys/class/block`) : on remonte d'une
/// partition à son disque, et d'un volume chiffré, LVM ou RAID logiciel (`dm-0`, `md0`) au
/// premier périphérique qui le porte (`slaves`). `None` si ce n'est pas un vrai disque
/// (pas de `device` : boucle, zram).
fn whole_disk(sys: &Path, name: &str) -> Option<String> {
    let mut name = name.to_owned();
    for _ in 0..8 {
        let entry = sys.join(&name);
        if let Some(slave) = std::fs::read_dir(entry.join("slaves"))
            .ok()
            .and_then(|mut slaves| slaves.next()?.ok())
        {
            name = slave.file_name().into_string().ok()?;
        } else if entry.join("partition").exists() {
            let parent = std::fs::canonicalize(&entry).ok()?;
            name = parent.parent()?.file_name()?.to_str()?.to_owned();
        } else {
            return entry.join("device").exists().then_some(name);
        }
    }
    None
}

/// Dossier local d'un partage SMB déjà ouvert : par le gestionnaire de fichiers (gvfs,
/// kio-fuse, dans `/run/user/UID`) ou monté en CIFS. `None` si le partage n'est pas ouvert :
/// ScanDisk ne le monte pas lui-même (identifiants, droits).
pub fn smb_share_path(server: &str, share: &str) -> Option<PathBuf> {
    let run_user = PathBuf::from(format!("/run/user/{}", rustix::process::getuid().as_raw()));
    let mounts = std::fs::read("/proc/self/mountinfo")
        .map(|content| parse_mount_entries(&content))
        .unwrap_or_default();
    find_smb_share(&run_user, &mounts, server, share)
}

fn find_smb_share(
    run_user: &Path,
    mounts: &[MountEntry],
    server: &str,
    share: &str,
) -> Option<PathBuf> {
    let names = |dir: &Path| -> Vec<String> {
        std::fs::read_dir(dir)
            .map(|entries| {
                entries
                    .flatten()
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default()
    };
    let without_account = |host: &str| host.rsplit_once('@').map_or(host, |(_, h)| h).to_string();
    // gvfs : « smb-share:server=nas,share=photos,user=bob », valeurs encodées en %XX.
    let gvfs = run_user.join("gvfs");
    let found = names(&gvfs).into_iter().find(|name| {
        let Some(keys) = name.strip_prefix("smb-share:") else {
            return false;
        };
        let value = |key: &str| {
            keys.split(',')
                .find_map(|kv| kv.strip_prefix(key)?.strip_prefix('='))
                .map(super::percent_decode)
        };
        value("server").is_some_and(|s| s.eq_ignore_ascii_case(server))
            && value("share").is_some_and(|s| s.eq_ignore_ascii_case(share))
    });
    if let Some(name) = found {
        return Some(gvfs.join(name));
    }
    // kio-fuse (KDE) : « kio-fuse-XXXXXX/smb/[compte@]serveur/partage ».
    for kio in names(run_user)
        .into_iter()
        .filter(|n| n.starts_with("kio-fuse-"))
    {
        let smb = run_user.join(kio).join("smb");
        for host in names(&smb)
            .into_iter()
            .filter(|h| without_account(h).eq_ignore_ascii_case(server))
        {
            let dir = smb.join(host);
            if let Some(name) = names(&dir)
                .into_iter()
                .find(|n| n.eq_ignore_ascii_case(share))
            {
                return Some(dir.join(name));
            }
        }
    }
    // Montage CIFS : source « //serveur/partage », et le partage entier (racine `/`), pas
    // un sous-dossier remonté ailleurs par un montage lié.
    mounts
        .iter()
        .filter(|m| NETWORK_FS.contains(&m.fs_type.as_str()) && m.root == Path::new("/"))
        .find(|m| {
            m.source
                .strip_prefix("//")
                .and_then(|s| s.split_once('/'))
                .is_some_and(|(host, name)| {
                    without_account(host).eq_ignore_ascii_case(server)
                        && name.trim_end_matches('/').eq_ignore_ascii_case(share)
                })
        })
        .map(|m| m.mount_point.clone())
}

/// « Libérer de l'espace » de OneDrive : propre à Windows.
pub fn free_up_space(_path: &Path) -> std::io::Result<FreeUpCount> {
    Err(std::io::ErrorKind::Unsupported.into())
}

/// Points de montage visibles sur le dossier `real` (chemin réel) et dessous, en ce moment.
fn mounts_from(real: &Path) -> std::io::Result<Vec<MountPlace>> {
    let content = std::fs::read("/proc/self/mountinfo")?;
    let mounts = visible_mounts(&content).into_iter();
    Ok(mounts
        .filter(|(place, _)| place.starts_with(real))
        .map(|(place, mount)| {
            let inside = mount.inside.into_os_string().into_encoded_bytes();
            (place, [mount.id, mount.device, inside].join(&b' '))
        })
        .collect())
}

/// L'élément est-il, en ce moment, un point de montage ?
pub fn is_mounted(path: &Path) -> bool {
    std::fs::canonicalize(path)
        .and_then(|real| Ok(mounts_from(&real)?.iter().any(|(place, _)| *place == real)))
        .unwrap_or(false)
}

/// Points de montage sous `path`, en ce moment : second chemin, autre disque ou partage. Renommé, le
/// dossier les emporte dans la corbeille, et la vider efface ce qu'ils montrent.
pub fn mounts_inside(path: &Path) -> std::io::Result<Vec<MountPlace>> {
    let real = std::fs::canonicalize(path)?;
    let mut mounts = mounts_from(&real)?;
    mounts.retain(|(place, _)| *place != real);
    Ok(mounts)
}

/// Sous Linux, la mise à la corbeille ([`trash_same_volume`]) refuse plutôt que de
/// supprimer : rien à vérifier avant (un refus est signalé tel quel, sans suppression).
pub fn recycle_check(_path: &Path, _size: u64) -> Result<(), NoRecycleBin> {
    Ok(())
}

/// Met `path` dans une corbeille freedesktop de son propre système de fichiers, par un
/// simple renommage, s'il est toujours l'élément `expected` juste avant. Jamais de copie
/// : une corbeille sur un autre système de fichiers (autre volume, sous-volume btrfs…)
/// est refusée, et l'élément reste à sa place. Corbeilles essayées, dans l'ordre : celle
/// du dossier personnel (`$XDG_DATA_HOME/Trash`), puis sur le volume de l'élément
/// `.Trash/UID` (si `.Trash` est un vrai dossier avec le bit collant) et `.Trash-UID`.
/// `approved` : les points de montage annoncés ([`mounts_inside`]) ; s'ils ont changé, rien n'est
/// fait.
pub fn trash_same_volume(
    path: &Path,
    expected: FileId,
    approved: &[MountPlace],
) -> Result<(), TrashError> {
    let failed = |error: std::io::Error| TrashError::Failed(error.to_string());
    let mounts: Vec<PathBuf> =
        parse_mount_entries(&std::fs::read("/proc/self/mountinfo").map_err(failed)?)
            .into_iter()
            .map(|entry| entry.mount_point)
            .collect();
    let uid = rustix::process::getuid().as_raw();
    let data_home = data_home().map_err(failed)?;
    trash_into_volume(path, expected, approved, &data_home, &mounts, uid)
}

/// `$XDG_DATA_HOME` (absolu), sinon `~/.local/share`.
fn data_home() -> std::io::Result<PathBuf> {
    std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|home| Path::new(&home).join(".local/share")))
        .ok_or_else(|| std::io::Error::from(std::io::ErrorKind::NotFound))
}

fn trash_into_volume(
    path: &Path,
    expected: FileId,
    approved: &[MountPlace],
    data_home: &Path,
    mounts: &[PathBuf],
    uid: u32,
) -> Result<(), TrashError> {
    let failed = |error: std::io::Error| TrashError::Failed(error.to_string());
    let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else {
        return Err(failed(std::io::ErrorKind::InvalidInput.into()));
    };
    let real = std::fs::canonicalize(parent).map_err(failed)?.join(name);
    let meta = std::fs::symlink_metadata(&real).map_err(failed)?;
    if id_of(&meta) != expected {
        return Err(TrashError::Changed);
    }
    let dev = meta.dev();
    let topdir = mounts
        .iter()
        .filter(|mount| real.starts_with(mount) && real != **mount)
        .max_by_key(|mount| mount.as_os_str().len())
        .map_or(Path::new("/"), PathBuf::as_path);
    let same_volume = |dir: &Path| {
        std::fs::symlink_metadata(dir)
            .is_ok_and(|m| m.is_dir() && !m.file_type().is_symlink() && m.dev() == dev)
    };
    let home = data_home.join("Trash");
    let shared = topdir.join(".Trash");
    let shared_ok = std::fs::symlink_metadata(&shared)
        .is_ok_and(|m| m.is_dir() && !m.file_type().is_symlink() && m.mode() & 0o1000 != 0);
    let mut candidates = Vec::new();
    if same_volume(data_home) || same_volume(&home) {
        candidates.push(home);
    }
    if shared_ok {
        candidates.push(shared.join(uid.to_string()));
    }
    candidates.push(topdir.join(format!(".Trash-{uid}")));
    let trash = candidates
        .into_iter()
        .find(|dir| {
            prepare_trash(dir, uid)
                && same_volume(&dir.join("files"))
                && same_volume(&dir.join("info"))
        })
        .ok_or_else(|| TrashError::Failed(crate::text::TRASH_OTHER_VOLUME.get().to_string()))?;
    move_into_trash(&real, expected, approved, &trash)
}

/// Crée au besoin la corbeille `dir` (droits 0700) et ses dossiers `files` et `info`.
/// Elle doit être un vrai dossier appartenant au compte.
fn prepare_trash(dir: &Path, uid: u32) -> bool {
    use std::os::unix::fs::DirBuilderExt;
    let mut builder = std::fs::DirBuilder::new();
    builder.mode(0o700);
    let _ = builder.create(dir);
    let owned = std::fs::symlink_metadata(dir)
        .is_ok_and(|m| m.is_dir() && !m.file_type().is_symlink() && m.uid() == uid);
    owned
        && ["files", "info"].iter().all(|sub| {
            let sub = dir.join(sub);
            let _ = builder.create(&sub);
            std::fs::symlink_metadata(&sub).is_ok_and(|m| m.is_dir() && !m.file_type().is_symlink())
        })
}

/// Réserve un nom dans `info/` (`.trashinfo` créé en exclusif), puis renomme l'élément
/// dans `files/` sans écraser (`RENAME_NOREPLACE`). Un renommage refusé (autre système
/// de fichiers, droits…) retire la réservation : rien n'a bougé.
fn move_into_trash(
    real: &Path,
    expected: FileId,
    approved: &[MountPlace],
    trash: &Path,
) -> Result<(), TrashError> {
    use rustix::fs::{CWD, RenameFlags, renameat_with};
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let failed = |error: std::io::Error| TrashError::Failed(error.to_string());
    let name = real.file_name().unwrap_or_default();
    let date = chrono::Local::now().format("%Y-%m-%dT%H:%M:%S");
    for n in 1u32..10_000 {
        let mut in_trash = name.to_os_string();
        if n > 1 {
            in_trash.push(format!(".{n}"));
        }
        let mut info_name = in_trash.clone();
        info_name.push(".trashinfo");
        let info = trash.join("info").join(info_name);
        let mut file = match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&info)
        {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(failed(error)),
        };
        let written = write!(
            file,
            "[Trash Info]\nPath={}\nDeletionDate={date}\n",
            trash_info_path(real)
        )
        .and_then(|()| file.sync_all());
        if let Err(error) = written {
            let _ = std::fs::remove_file(&info);
            return Err(failed(error));
        }
        // Identité et montages relus juste avant l'action : un autre élément mis à la place, ou un
        // disque monté dans le dossier depuis la confirmation, et rien n'est touché.
        let same = std::fs::symlink_metadata(real).map(|m| id_of(&m)).ok() == Some(expected);
        if !same || !mounts_from(real).is_ok_and(|now| now == approved) {
            let _ = std::fs::remove_file(&info);
            return Err(TrashError::Changed);
        }
        let target = trash.join("files").join(&in_trash);
        // Sans `RENAME_NOREPLACE` (système de fichiers qui ne le prend pas en charge), le
        // nom est déjà réservé par le `.trashinfo` : renommage simple si la place est libre.
        let moved = match renameat_with(CWD, real, CWD, &target, RenameFlags::NOREPLACE) {
            Ok(()) => Ok(()),
            Err(rustix::io::Errno::INVAL | rustix::io::Errno::NOSYS) => {
                if std::fs::symlink_metadata(&target).is_ok() {
                    Err(std::io::ErrorKind::AlreadyExists.into())
                } else {
                    std::fs::rename(real, &target)
                }
            }
            Err(errno) => Err(std::io::Error::from(errno)),
        };
        match moved {
            Ok(()) => return Ok(()),
            Err(error) => {
                let _ = std::fs::remove_file(&info);
                match error.kind() {
                    std::io::ErrorKind::AlreadyExists => continue,
                    std::io::ErrorKind::CrossesDevices => {
                        return Err(TrashError::Failed(
                            crate::text::TRASH_OTHER_VOLUME.get().to_string(),
                        ));
                    }
                    _ => return Err(failed(error)),
                }
            }
        }
    }
    Err(failed(std::io::ErrorKind::AlreadyExists.into()))
}

/// Chemin absolu de `.trashinfo`, encodé comme une URL (octets hors `A-Za-z0-9/-_.~`).
fn trash_info_path(path: &Path) -> String {
    use std::os::unix::ffi::OsStrExt;
    let mut out = String::new();
    for &b in path.as_os_str().as_bytes() {
        if b.is_ascii_alphanumeric() || b"/-_.~".contains(&b) {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

pub fn free_up_check(_path: &Path) -> Result<(), FreeUpRefusal> {
    Err(FreeUpRefusal::NotSynced)
}

/// Ce que `gio trash --empty` viderait : la corbeille du dossier personnel
/// (`$XDG_DATA_HOME/Trash`) et celles des autres volumes (`.Trash/UID`, `.Trash-UID`), pour
/// le compte qui lance ScanDisk, quel que soit le dossier analysé. `_root` sert sous Windows.
pub fn recycle_bin_contents(_root: &Path) -> std::io::Result<BinContents> {
    trash_contents(&trash_locations()?)
}

/// Empreinte de la liste de premier niveau des corbeilles (voir [`BinContents::listing`]),
/// relue juste avant le vidage, sans parcourir les dossiers.
pub fn recycle_bin_listing(_root: &Path) -> std::io::Result<u64> {
    top_level(&trash_locations()?)
}

/// Corbeilles du compte qui lance ScanDisk (voir [`trash_dirs`]).
fn trash_locations() -> std::io::Result<Vec<PathBuf>> {
    let data_home = data_home()?;
    let mounts: Vec<PathBuf> = parse_mount_entries(&std::fs::read("/proc/self/mountinfo")?)
        .into_iter()
        .map(|entry| entry.mount_point)
        .collect();
    let uid = rustix::process::getuid().as_raw();
    trash_dirs(&data_home, &mounts, uid)
}

/// Corbeilles d'un compte selon la norme freedesktop : `data_home/Trash`, puis sur chaque
/// volume `.Trash/UID` (si `.Trash` est un vrai dossier) et `.Trash-UID`. Seules celles
/// qui existent, sans lien symbolique.
///
/// Une absence n'est pas une erreur. Une erreur d'accès en est une, avec son chemin : la
/// corbeille ne peut pas être mesurée. Seule exception, un volume dont le point de montage
/// n'est pas traversable par le compte (`/root`, `/boot`, `/sys/kernel/debug`…) : ni
/// ScanDisk ni `gio trash --empty` n'atteignent sa corbeille, elle n'est pas comptée.
fn trash_dirs(data_home: &Path, mounts: &[PathBuf], uid: u32) -> std::io::Result<Vec<PathBuf>> {
    let real_dir = |path: &Path, unreachable_is_absent: bool| -> std::io::Result<bool> {
        match std::fs::symlink_metadata(path) {
            Ok(meta) => Ok(meta.is_dir()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(error)
                if unreachable_is_absent
                    && error.kind() == std::io::ErrorKind::PermissionDenied =>
            {
                Ok(false)
            }
            Err(error) => Err(std::io::Error::new(
                error.kind(),
                format!("{}{COLON}{error}", path.display()),
            )),
        }
    };
    let mut dirs = vec![(data_home.join("Trash"), false)];
    for mount in mounts {
        if !real_dir(mount, true)? {
            continue;
        }
        if real_dir(&mount.join(".Trash"), true)? {
            dirs.push((mount.join(".Trash").join(uid.to_string()), false));
        }
        dirs.push((mount.join(format!(".Trash-{uid}")), true));
    }
    dirs.sort();
    dirs.dedup_by(|a, b| a.0 == b.0);
    let mut found = Vec::new();
    for (dir, on_volume) in dirs {
        if real_dir(&dir, on_volume)? && real_dir(&dir.join("files"), false)? {
            found.push(dir);
        }
    }
    Ok(found)
}

/// Éléments de `files/` de chaque corbeille, et taille allouée de leurs fichiers (liens
/// non suivis, liens durs comptés une fois). Un élément illisible est une erreur, avec
/// son chemin : un total partiel ne doit pas être présenté comme celui de la corbeille.
fn trash_contents(dirs: &[PathBuf]) -> std::io::Result<BinContents> {
    let unreadable = |path: &Path, error: std::io::Error| {
        std::io::Error::new(error.kind(), format!("{}{COLON}{error}", path.display()))
    };
    let list = |path: &Path| -> std::io::Result<Vec<PathBuf>> {
        std::fs::read_dir(path)
            .and_then(|entries| {
                entries
                    .map(|entry| entry.map(|entry| entry.path()))
                    .collect()
            })
            .map_err(|error| unreadable(path, error))
    };
    let mut seen = HashSet::new();
    let mut contents = BinContents {
        listing: top_level(dirs)?,
        // Après l'empreinte, qui les compte aussi : un montage apparu entre les deux est dit.
        mounted: !bin_mounts(dirs)?.is_empty(),
        ..BinContents::default()
    };
    for dir in dirs {
        let mut stack = list(&dir.join("files"))?;
        contents.items += stack.len() as u64;
        while let Some(path) = stack.pop() {
            let meta =
                std::fs::symlink_metadata(&path).map_err(|error| unreadable(&path, error))?;
            if meta.is_dir() {
                stack.extend(list(&path)?);
            } else if seen.insert((meta.dev(), meta.ino())) {
                contents.bytes += meta.blocks() * ST_BLOCK_SIZE;
            }
        }
    }
    Ok(contents)
}

/// Points de montage sur `files/` de chaque corbeille, et dessous.
fn bin_mounts(dirs: &[PathBuf]) -> std::io::Result<Vec<MountPlace>> {
    let mut mounts = Vec::new();
    for dir in dirs {
        mounts.extend(mounts_from(&std::fs::canonicalize(dir.join("files"))?)?);
    }
    Ok(mounts)
}

/// Empreinte des éléments de premier niveau de `files/` de chaque corbeille : leurs noms
/// et leurs identités (périphérique, inode), triés ; et des points de montage, à tout niveau.
fn top_level(dirs: &[PathBuf]) -> std::io::Result<u64> {
    use std::hash::{Hash, Hasher};
    let mut entries = Vec::new();
    for dir in dirs {
        let files = dir.join("files");
        let read = std::fs::read_dir(&files).map_err(|error| {
            std::io::Error::new(error.kind(), format!("{}{COLON}{error}", files.display()))
        })?;
        for entry in read {
            let path = entry?.path();
            let meta = std::fs::symlink_metadata(&path).map_err(|error| {
                std::io::Error::new(error.kind(), format!("{}{COLON}{error}", path.display()))
            })?;
            entries.push((path, meta.dev(), meta.ino()));
        }
    }
    entries.sort();
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    entries.hash(&mut hasher);
    bin_mounts(dirs)?.hash(&mut hasher);
    Ok(hasher.finish())
}

/// Vide la corbeille de l'utilisateur (`gio trash --empty`, norme freedesktop, comme le
/// gestionnaire de fichiers) : toutes celles que mesure [`recycle_bin_contents`].
/// `_root` sert sous Windows, où chaque lecteur a la sienne.
pub fn empty_recycle_bin(_root: &Path) -> std::io::Result<()> {
    let status = std::process::Command::new("gio")
        .args(["trash", "--empty"])
        .status()?;
    if status.success() {
        Ok(())
    } else {
        Err(std::io::Error::other(status.to_string()))
    }
}

/// Sous Unix, les droits root n'accélèrent pas l'analyse : rien à proposer.
pub fn is_elevated() -> bool {
    true
}

/// Sans objet sous Unix : pas de programme de Windows.
pub fn windows_program(_name: &str) -> Option<PathBuf> {
    None
}

/// Sans objet sous Unix : l'appelant ouvre la page lui-même.
pub fn open_page_without_elevation(_url: &str) -> Option<bool> {
    None
}

/// Sans objet sous Unix (voir [`is_elevated`]).
pub fn can_elevate() -> bool {
    false
}

/// Sans objet sous Unix : pas de dossier Windows du système.
pub fn system_root() -> Option<PathBuf> {
    None
}

/// Sans objet sous Unix : les paquets relèvent du gestionnaire de paquets.
pub fn uninstall_entries() -> RawList {
    RawList::default()
}

/// Sans objet sous Unix (voir [`uninstall_entries`]).
pub fn final_local_path(_path: &Path) -> Option<PathBuf> {
    None
}

/// Sans objet sous Unix (voir [`uninstall_entries`]).
pub fn uninstall_entry(_id: &EntryId) -> EntryState {
    EntryState::Unreadable
}

/// Sans objet sous Unix (voir [`uninstall_entries`]).
pub fn app_data_dirs() -> Vec<PathBuf> {
    Vec::new()
}

/// Points de montage des disques et des partages, sans mesurer leur espace : un partage qui ne
/// répond plus ne bloque pas.
pub fn mount_points() -> Vec<PathBuf> {
    let content = std::fs::read("/proc/self/mountinfo").unwrap_or_default();
    let volumes = select_volumes(parse_mount_entries(&content)).into_iter();
    volumes.map(|volume| volume.mount_point).collect()
}

/// Dossiers des comptes de ce PC, y compris celui qui exécute ScanDisk.
pub fn homes() -> Vec<PathBuf> {
    let listed = std::fs::read_dir("/home").into_iter().flatten().flatten();
    let mut homes: Vec<PathBuf> = listed.map(|entry| entry.path()).collect();
    homes.extend(std::env::var_os("HOME").map(PathBuf::from));
    homes.push(PathBuf::from("/root"));
    homes
}

/// Bureau, Documents, Images… déclarés par chaque compte (`user-dirs.dirs`), quelle que soit
/// leur langue.
pub fn personal_dirs(homes: &[PathBuf]) -> Vec<PathBuf> {
    let declared = homes.iter().flat_map(|home| {
        let file = home.join(".config/user-dirs.dirs");
        user_dirs(&std::fs::read_to_string(file).unwrap_or_default(), home)
    });
    declared.collect()
}

/// Lignes `XDG_PICTURES_DIR="$HOME/Images"` de `user-dirs.dirs`.
fn user_dirs(content: &str, home: &Path) -> Vec<PathBuf> {
    let kinds = [
        "DESKTOP",
        "DOCUMENTS",
        "DOWNLOAD",
        "MUSIC",
        "PICTURES",
        "VIDEOS",
    ];
    let line = |line: &str| {
        let (kind, value) = line.trim().strip_prefix("XDG_")?.split_once("_DIR=")?;
        let value = value.trim().trim_matches('"');
        kinds.contains(&kind).then_some(())?;
        match value.strip_prefix("$HOME") {
            Some(rest) => Some(home.join(rest.trim_start_matches('/'))),
            None => value.starts_with('/').then(|| PathBuf::from(value)),
        }
    };
    content.lines().filter_map(line).collect()
}

/// Sans objet sous Unix (voir [`uninstall_entries`]).
pub fn other_account() -> bool {
    false
}

/// Sans objet sous Unix (voir [`uninstall_entries`]) : tout est refusé.
pub struct NativeSystem;

impl System for NativeSystem {
    fn rights(&self) -> Rights {
        Rights::Elevated
    }

    fn entry(&self, id: &EntryId) -> EntryState {
        uninstall_entry(id)
    }

    fn msi(&self, _product: &str, _context: MsiContext) -> MsiState {
        MsiState::Unreadable
    }

    fn msiexec(&self) -> Option<PathBuf> {
        None
    }

    fn guard(&self, _path: &Path) -> Result<Guarded, Refusal> {
        Err(Refusal::Unsupported)
    }

    fn run_msi(&self, _msiexec: &Path, _product: &str) -> Outcome {
        Outcome::Unconfirmed
    }

    fn run_exe(&self, _file: &Guarded, _argument: Option<&str>) -> Outcome {
        Outcome::Unconfirmed
    }

    fn run_relay(&self, _arguments: &str) -> Outcome {
        Outcome::Unconfirmed
    }
}

/// Sans objet sous Unix : pas de `$Recycle.Bin` par compte.
pub fn current_user_sid() -> Option<String> {
    None
}

/// Sans objet sous Unix (voir [`is_elevated`]).
pub fn relaunch_elevated(_args: &[String]) -> std::io::Result<()> {
    Err(std::io::Error::from(std::io::ErrorKind::Unsupported))
}

/// Écran d'une fenêtre : inconnu sous Linux (Wayland ne donne pas la position des
/// fenêtres, et les gestionnaires de fenêtres X11 gardent celles-ci accessibles).
pub fn work_area(_window: ScreenRect, _title: [i32; 2]) -> Option<(ScreenRect, bool)> {
    None
}

// --- Poste et session -------------------------------------------------------------------

/// Compte désigné par son nom ou par son numéro.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Account {
    Name(String),
    Uid(u32),
}

/// Compte trouvé dans la base des utilisateurs.
#[derive(Debug, Clone, PartialEq, Eq)]
struct UserEntry {
    name: String,
    /// Premier champ du GECOS (nom complet), s'il est renseigné.
    full_name: Option<String>,
}

/// Utilisateur de la session : celui qui a lancé `sudo` (`SUDO_USER`) ou `pkexec`
/// (`PKEXEC_UID`), sinon l'utilisateur de connexion (`/proc/self/loginuid`, qui survit à
/// `su`), sinon le compte effectif du processus.
fn session_account(
    sudo_user: Option<&str>,
    pkexec_uid: Option<&str>,
    loginuid: Option<&str>,
    euid: u32,
) -> Account {
    if let Some(name) = sudo_user.map(str::trim).filter(|n| !n.is_empty()) {
        return Account::Name(name.to_string());
    }
    let uid = |value: Option<&str>| value.and_then(|v| v.trim().parse::<u32>().ok());
    if let Some(uid) = uid(pkexec_uid) {
        return Account::Uid(uid);
    }
    // 4294967295 : aucun utilisateur de connexion (processus lancé hors session).
    match uid(loginuid).filter(|&u| u != u32::MAX) {
        Some(uid) => Account::Uid(uid),
        None => Account::Uid(euid),
    }
}

/// Cherche un compte dans un contenu au format `/etc/passwd`.
fn find_account(passwd: &str, who: &Account) -> Option<UserEntry> {
    passwd.lines().find_map(|line| {
        let mut fields = line.split(':');
        let name = fields.next()?;
        let uid = fields.nth(1)?.parse::<u32>().ok()?;
        let gecos = fields.nth(1).unwrap_or_default();
        let found = match who {
            Account::Name(n) => n == name,
            Account::Uid(u) => *u == uid,
        };
        found.then(|| UserEntry {
            name: name.to_string(),
            full_name: gecos
                .split(',')
                .next()
                .map(str::trim)
                .filter(|f| !f.is_empty())
                .map(str::to_string),
        })
    })
}

/// Compte absent de `/etc/passwd` (annuaire LDAP, sssd…) : on demande à `getent`.
fn getent_account(who: &Account) -> Option<UserEntry> {
    let key = match who {
        Account::Name(n) => n.clone(),
        Account::Uid(u) => u.to_string(),
    };
    let output = std::process::Command::new("getent")
        .args(["passwd", &key])
        .stderr(std::process::Stdio::null())
        .output()
        .ok()
        .filter(|o| o.status.success())?;
    find_account(&String::from_utf8_lossy(&output.stdout), who)
}

/// Poste et session : nom d'hôte, utilisateur de la session et son nom complet (champ
/// GECOS), compte effectif s'il diffère (`root` sous `sudo`).
pub fn machine() -> Machine {
    let env = |key: &str| std::env::var(key).ok();
    let loginuid = std::fs::read_to_string("/proc/self/loginuid").ok();
    let euid = rustix::process::geteuid().as_raw();
    let session = session_account(
        env("SUDO_USER").as_deref(),
        env("PKEXEC_UID").as_deref(),
        loginuid.as_deref(),
        euid,
    );
    let passwd = std::fs::read_to_string("/etc/passwd").unwrap_or_default();
    let lookup = |who: &Account| find_account(&passwd, who).or_else(|| getent_account(who));
    let account_name = |who: &Account| match who {
        Account::Name(n) => n.clone(),
        Account::Uid(u) => u.to_string(),
    };
    let user = lookup(&session);
    let effective = lookup(&Account::Uid(euid))
        .map(|e| e.name)
        .or_else(|| env("USER"))
        .unwrap_or_else(|| euid.to_string());
    Machine {
        computer: Some(
            rustix::system::uname()
                .nodename()
                .to_string_lossy()
                .into_owned(),
        ),
        user: Some(
            user.as_ref()
                .map_or_else(|| account_name(&session), |u| u.name.clone()),
        ),
        full_name: user.and_then(|u| u.full_name),
        run_as: Some(effective),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(path: &Path) -> FileId {
        id_of(&std::fs::symlink_metadata(path).unwrap())
    }

    /// Corbeille du dossier personnel sur le même système de fichiers : simple renommage,
    /// avec son `.trashinfo`.
    #[test]
    fn trash_on_the_same_volume_is_a_rename() {
        let base = std::env::temp_dir().join(format!("scandisk-meme-vol-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let data_home = base.join("share");
        std::fs::create_dir_all(base.join("analyse/photos")).unwrap();
        std::fs::create_dir_all(&data_home).unwrap();
        std::fs::write(base.join("analyse/photos/a b.jpg"), b"123").unwrap();
        let item = base.join("analyse/photos");
        let id = entry(&item);
        let uid = rustix::process::getuid().as_raw();
        assert_eq!(
            trash_into_volume(&item, id, &[], &data_home, &[], uid),
            Ok(())
        );
        let moved = std::fs::read(data_home.join("Trash/files/photos/a b.jpg")).ok();
        let info = std::fs::read_to_string(data_home.join("Trash/info/photos.trashinfo")).unwrap();
        let real = std::fs::canonicalize(base.join("analyse"))
            .unwrap()
            .join("photos");
        let _ = std::fs::remove_dir_all(&base);
        assert!(!item.exists());
        assert_eq!(moved.as_deref(), Some(&b"123"[..]));
        assert!(info.starts_with(&format!("[Trash Info]\nPath={}\n", trash_info_path(&real))));
        assert!(info.contains("DeletionDate="));
    }

    /// Aucune corbeille du même système de fichiers (celle du dossier personnel est sur un
    /// autre, celle du volume ne peut pas être créée) : refus, rien n'est copié ni déplacé.
    #[test]
    fn trash_on_another_volume_is_refused_without_copy() {
        let base = std::env::temp_dir().join(format!("scandisk-autre-vol-{}", std::process::id()));
        let shm = Path::new("/dev/shm").join(format!("scandisk-autre-vol-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let _ = std::fs::remove_dir_all(&shm);
        std::fs::create_dir_all(base.join("photos")).unwrap();
        std::fs::write(base.join("photos/a.jpg"), b"123").unwrap();
        if std::fs::create_dir_all(&shm).is_err()
            || std::fs::metadata(&shm).unwrap().dev() == std::fs::metadata(&base).unwrap().dev()
        {
            let _ = std::fs::remove_dir_all(&base);
            return;
        }
        let uid = rustix::process::getuid().as_raw();
        std::fs::write(base.join(format!(".Trash-{uid}")), b"pas un dossier").unwrap();
        let item = base.join("photos");
        let refused = trash_into_volume(
            &item,
            entry(&item),
            &[],
            &shm,
            std::slice::from_ref(&base),
            uid,
        );
        let kept = std::fs::read(item.join("a.jpg")).ok();
        let copied = std::fs::read_dir(shm.join("Trash/files"))
            .map(|d| d.count())
            .unwrap_or(0);
        let _ = std::fs::remove_dir_all(&base);
        let _ = std::fs::remove_dir_all(&shm);
        assert_eq!(
            refused,
            Err(TrashError::Failed(
                crate::text::TRASH_OTHER_VOLUME.get().to_string()
            ))
        );
        assert_eq!(kept.as_deref(), Some(&b"123"[..]));
        assert_eq!(copied, 0);
    }

    /// Un autre élément mis à la place depuis la vérification n'est pas touché.
    #[test]
    fn trash_refuses_an_item_replaced_since_the_check() {
        let base = std::env::temp_dir().join(format!("scandisk-remplace-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join("share")).unwrap();
        std::fs::write(base.join("g.txt"), b"abc").unwrap();
        let seen = entry(&base.join("g.txt"));
        std::fs::write(base.join("g.new"), b"abc").unwrap();
        std::fs::rename(base.join("g.new"), base.join("g.txt")).unwrap();
        let uid = rustix::process::getuid().as_raw();
        let result = trash_into_volume(
            &base.join("g.txt"),
            seen,
            &[],
            &base.join("share"),
            &[],
            uid,
        );
        let kept = base.join("g.txt").exists();
        let _ = std::fs::remove_dir_all(&base);
        assert_eq!(result, Err(TrashError::Changed));
        assert!(kept);
    }

    #[test]
    fn trash_is_measured_for_the_whole_account() {
        use std::os::unix::fs::symlink;
        let base = std::env::temp_dir().join(format!("scandisk-trash-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let home = base.join("home");
        let disk = base.join("disque");
        let other = base.join("autre");
        let write = |path: PathBuf, size: usize| {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, vec![1u8; size]).unwrap();
        };
        write(home.join("Trash/files/photos/a.jpg"), 10_000);
        write(home.join("Trash/files/photos/b.jpg"), 20_000);
        write(home.join("Trash/files/note.txt"), 100);
        write(home.join("Trash/info/note.txt.trashinfo"), 50);
        write(disk.join(".Trash-1000/files/film.mkv"), 30_000);
        write(disk.join(".Trash-1001/files/autre-compte.bin"), 40_000);
        write(other.join("cible.bin"), 50_000);
        std::fs::create_dir_all(base.join("lien")).unwrap();
        symlink(&other, base.join("lien/.Trash-1000")).unwrap();
        let dirs = trash_dirs(&home, &[disk.clone(), base.join("lien")], 1000).unwrap();
        assert_eq!(dirs, [disk.join(".Trash-1000"), home.join("Trash")]);
        let blocks = |path: PathBuf| std::fs::metadata(path).unwrap().blocks() * ST_BLOCK_SIZE;
        assert_eq!(
            trash_contents(&dirs).unwrap(),
            BinContents {
                bytes: blocks(home.join("Trash/files/photos/a.jpg"))
                    + blocks(home.join("Trash/files/photos/b.jpg"))
                    + blocks(home.join("Trash/files/note.txt"))
                    + blocks(disk.join(".Trash-1000/files/film.mkv")),
                items: 3,
                listing: top_level(&dirs).unwrap(),
                mounted: false,
            }
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    /// Un dossier illisible dans la corbeille (`gio trash --empty` ne le vide pas non plus,
    /// et échoue) : la mesure échoue avec son chemin, au lieu d'un total partiel.
    #[test]
    fn an_unreadable_trash_entry_fails_the_measure() {
        use std::os::unix::fs::PermissionsExt;
        let base = std::env::temp_dir().join(format!("scandisk-trash-ko-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let sub = base.join("Trash/files/d/sub");
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::write(sub.join("x.bin"), vec![1u8; 100_000]).unwrap();
        std::fs::write(base.join("Trash/files/ok.bin"), vec![1u8; 300]).unwrap();
        std::fs::set_permissions(&sub, std::fs::Permissions::from_mode(0o000)).unwrap();
        let blocked = std::fs::read_dir(&sub).is_err();
        let result = trash_contents(&[base.join("Trash")]);
        std::fs::set_permissions(&sub, std::fs::Permissions::from_mode(0o755)).unwrap();
        let _ = std::fs::remove_dir_all(&base);
        if !blocked {
            return;
        }
        let error = result.expect_err("total partiel présenté comme complet");
        assert!(error.to_string().contains("sub"), "{error}");
    }

    /// La corbeille du dossier personnel existe mais son `files/` ne peut pas être
    /// examiné : c'est une erreur, pas une corbeille absente (et donc vide).
    #[test]
    fn an_unreachable_home_trash_fails_the_measure() {
        use std::os::unix::fs::PermissionsExt;
        let base =
            std::env::temp_dir().join(format!("scandisk-trash-acces-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let trash = base.join("home/Trash");
        std::fs::create_dir_all(trash.join("files")).unwrap();
        std::fs::write(trash.join("files/f.bin"), vec![1u8; 1000]).unwrap();
        std::fs::set_permissions(&trash, std::fs::Permissions::from_mode(0o600)).unwrap();
        let blocked = std::fs::symlink_metadata(trash.join("files")).is_err();
        let result = trash_dirs(&base.join("home"), &[], 1000);
        std::fs::set_permissions(&trash, std::fs::Permissions::from_mode(0o700)).unwrap();
        let _ = std::fs::remove_dir_all(&base);
        if !blocked {
            return;
        }
        let error = result.expect_err("corbeille inaccessible prise pour une absence");
        assert!(error.to_string().contains("files"), "{error}");
    }

    /// L'empreinte de premier niveau change quand un élément arrive dans la corbeille ou
    /// en remplace un autre de même nom ; un point de montage qui est un fichier (un
    /// fichier monté seul, comme /etc/hosts dans un conteneur) ne bloque pas la mesure.
    #[test]
    fn trash_listing_follows_the_top_level() {
        let base =
            std::env::temp_dir().join(format!("scandisk-trash-liste-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let trash = base.join("home/Trash");
        std::fs::create_dir_all(trash.join("files/d")).unwrap();
        std::fs::write(trash.join("files/d/x.bin"), vec![1u8; 100]).unwrap();
        std::fs::write(trash.join("files/a.bin"), vec![1u8; 100]).unwrap();
        std::fs::write(base.join("hosts"), b"127.0.0.1 localhost").unwrap();
        let dirs = trash_dirs(&base.join("home"), &[base.join("hosts")], 1000);
        let dirs = dirs.expect("un point de montage fichier est ignoré");
        assert_eq!(dirs, std::slice::from_ref(&trash));
        let first = trash_contents(&dirs).unwrap();
        assert_eq!(top_level(&dirs).unwrap(), first.listing);
        std::fs::write(trash.join("files/b.bin"), vec![1u8; 100]).unwrap();
        let added = top_level(&dirs).unwrap();
        std::fs::remove_file(trash.join("files/b.bin")).unwrap();
        std::fs::write(trash.join("files/b2.bin"), vec![1u8; 100]).unwrap();
        std::fs::rename(trash.join("files/b2.bin"), trash.join("files/a.bin")).unwrap();
        let replaced = top_level(&dirs).unwrap();
        let _ = std::fs::remove_dir_all(&base);
        assert_ne!(added, first.listing, "élément ajouté");
        assert_ne!(replaced, first.listing, "élément remplacé sous le même nom");
    }

    /// Les volumes que le compte ne peut pas traverser (`/root`, `/boot`…) ne bloquent pas
    /// la mesure : leur corbeille n'est atteignable ni par ScanDisk ni par `gio`.
    #[test]
    fn unreachable_volumes_do_not_block_the_measure() {
        let base = std::env::temp_dir().join(format!("scandisk-trash-vol-{}", std::process::id()));
        std::fs::create_dir_all(base.join("Trash/files")).unwrap();
        let mounts: Vec<PathBuf> =
            parse_mount_entries(&std::fs::read("/proc/self/mountinfo").unwrap())
                .into_iter()
                .map(|entry| entry.mount_point)
                .collect();
        let uid = rustix::process::getuid().as_raw();
        let result = trash_dirs(&base, &mounts, uid);
        let _ = std::fs::remove_dir_all(&base);
        assert!(result.is_ok(), "{result:?}");
    }

    #[test]
    fn a_command_that_does_not_answer_is_stopped() {
        let start = Instant::now();
        let mut sleep = Command::new("sleep");
        sleep.arg("30");
        assert_eq!(
            output_within(sleep, Duration::from_millis(300)).unwrap(),
            None
        );
        assert!(start.elapsed() < Duration::from_secs(5));
        let mut printf = Command::new("sh");
        printf.args(["-c", "printf ok"]);
        assert_eq!(
            output_within(printf, Duration::from_secs(10)).unwrap(),
            Some(b"ok".to_vec())
        );
        assert_eq!(
            output_within(Command::new("absent-de-scandisk"), Duration::from_secs(1))
                .map_err(|e| e.kind()),
            Err(std::io::ErrorKind::NotFound)
        );
    }

    #[test]
    fn partages_come_from_the_account() {
        let content = "# commentaire\nXDG_DESKTOP_DIR=\"$HOME/Bureau\"\nXDG_PICTURES_DIR=\"/data/Mes photos\"\n\
                       XDG_MUSIC_DIR=\"$HOME/\"\nXDG_TEMPLATES_DIR=\"$HOME/Modèles\"\nXDG_VIDEOS_DIR=ailleurs\n";
        assert_eq!(
            user_dirs(content, Path::new("/home/marie")),
            ["/home/marie/Bureau", "/data/Mes photos", "/home/marie/"].map(PathBuf::from)
        );
    }

    #[test]
    fn whole_disk_climbs_from_partition_and_encrypted_volume() {
        use std::os::unix::fs::symlink;
        let root = std::env::temp_dir().join(format!("scandisk-sysblock-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let devices = root.join("devices/pci/nvme/nvme0n1");
        let class = root.join("class/block");
        std::fs::create_dir_all(devices.join("nvme0n1p2")).unwrap();
        std::fs::create_dir_all(devices.join("device")).unwrap();
        std::fs::create_dir_all(root.join("devices/virtual/loop0")).unwrap();
        std::fs::write(devices.join("nvme0n1p2/partition"), "2").unwrap();
        std::fs::create_dir_all(root.join("devices/virtual/dm-0/slaves/nvme0n1p2")).unwrap();
        std::fs::create_dir_all(&class).unwrap();
        symlink(&devices, class.join("nvme0n1")).unwrap();
        symlink(devices.join("nvme0n1p2"), class.join("nvme0n1p2")).unwrap();
        symlink(root.join("devices/virtual/dm-0"), class.join("dm-0")).unwrap();
        symlink(root.join("devices/virtual/loop0"), class.join("loop0")).unwrap();
        assert_eq!(whole_disk(&class, "nvme0n1p2").as_deref(), Some("nvme0n1"));
        assert_eq!(whole_disk(&class, "dm-0").as_deref(), Some("nvme0n1"));
        assert_eq!(whole_disk(&class, "nvme0n1").as_deref(), Some("nvme0n1"));
        assert_eq!(whole_disk(&class, "sdz"), None);
        assert_eq!(whole_disk(&class, "loop0"), None, "pas un vrai disque");
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// Un RAID découpé en partitions, un LVM chiffré et un btrfs sur deux disques.
    #[test]
    fn every_disk_behind_a_volume_is_found() {
        use std::os::unix::fs::symlink;
        let root = std::env::temp_dir().join(format!("scandisk-disks-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let class = root.join("class/block");
        std::fs::create_dir_all(&class).unwrap();
        let add = |path: &str, slaves: &[&str]| {
            let dir = root.join("devices").join(path);
            std::fs::create_dir_all(&dir).unwrap();
            for slave in slaves {
                std::fs::create_dir_all(dir.join("slaves").join(slave)).unwrap();
            }
            symlink(&dir, class.join(dir.file_name().unwrap())).unwrap();
            dir
        };
        for disk in ["sda", "sdb"] {
            std::fs::create_dir_all(add(disk, &[]).join("device")).unwrap();
            let partition = add(&format!("{disk}/{disk}1"), &[]);
            std::fs::write(partition.join("partition"), "1").unwrap();
        }
        add("md0", &["sda1", "sdb1"]);
        std::fs::write(add("md0/md0p1", &[]).join("partition"), "1").unwrap();
        add("dm-1", &["dm-0"]);
        add("dm-0", &["sdb1"]);
        add("loop0", &[]);
        let btrfs = root.join("btrfs");
        let disks = |name: &str| {
            let disks = disks_behind(&class, &btrfs, name);
            let hidden = disks.hidden();
            (disks.found.into_iter().collect::<Vec<_>>(), hidden)
        };
        let one = |disk: &str| (vec![disk.to_owned()], Ok(None));
        let both = || (vec!["sda".to_owned(), "sdb".to_owned()], Ok(None));
        assert_eq!(disks("sda1"), one("sda"));
        assert_eq!(disks("md0"), both());
        assert_eq!(disks("md0p1"), both());
        assert_eq!(disks("dm-1"), one("sdb"));
        assert_eq!(disks("loop0"), (vec![], Err(Unavailable::NotADisk)));
        assert_eq!(disks("sdz"), (vec![], Err(Unavailable::MissingDisk)));

        // Membre absent, inconnu ou virtuel : le disque restant ne prouve rien pour le volume.
        let partial = || (vec!["sda".to_owned()], Ok(Some(Unavailable::MissingDisk)));
        add("md1", &["sda1", "sdz1"]);
        assert_eq!(disks("md1"), partial(), "membre introuvable");
        add("md2", &["sda1", "loop0"]);
        assert_eq!(disks("md2"), partial(), "membre virtuel");
        let degraded = add("md3", &["sda1"]).join("md");
        std::fs::create_dir_all(&degraded).unwrap();
        std::fs::write(degraded.join("degraded"), "0\n").unwrap();
        assert_eq!(disks("md3"), one("sda"));
        std::fs::write(degraded.join("degraded"), "1\n").unwrap();
        assert_eq!(disks("md3"), partial(), "RAID dégradé");

        for (id, devices) in [("un", vec!["sda1", "dm-1"]), ("deux", vec!["sda2"])] {
            for device in devices {
                std::fs::create_dir_all(btrfs.join(id).join("devices").join(device)).unwrap();
            }
        }
        std::fs::create_dir_all(btrfs.join("features")).unwrap();
        std::fs::write(add("sda/sda2", &[]).join("partition"), "2").unwrap();
        assert_eq!(disks("dm-1"), both(), "btrfs sur deux disques");
        assert_eq!(disks("sda2"), one("sda"));
        let info = btrfs.join("deux/devinfo");
        std::fs::create_dir_all(info.join("1")).unwrap();
        std::fs::write(info.join("1/missing"), "0\n").unwrap();
        assert_eq!(disks("sda2"), one("sda"));
        std::fs::create_dir_all(info.join("2")).unwrap();
        assert_eq!(
            disks("sda2"),
            partial(),
            "deux membres connus, un seul présent"
        );
        std::fs::create_dir_all(btrfs.join("deux/devices/sdb1")).unwrap();
        std::fs::write(info.join("2/missing"), "1\n").unwrap();
        assert_eq!(
            disks("sda2"),
            (both().0, Ok(Some(Unavailable::MissingDisk))),
            "membre annoncé absent"
        );
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn smartctl_only_helps_when_udisks_knows_nothing() {
        let good = health::from_nvme_log("NVME", &[0; health::NVME_HEALTH_LOG_SIZE]);
        let good = || good.clone().ok_or(Unavailable::Unsupported);
        let root = || Err(Unavailable::NeedsAdmin);
        let not_read = || Answer::Read(Err(Unavailable::NotReadYet));
        let unused = || panic!("smartctl inutile");
        assert_eq!(first_proof(Answer::Read(good()), unused), good());
        assert_eq!(first_proof(Answer::Missing, good), good());
        assert_eq!(first_proof(not_read(), good), good());
        assert_eq!(first_proof(not_read(), root), Err(Unavailable::NotReadYet));
        assert_eq!(first_proof(Answer::NoSmart, root), root());
        for (error, reason) in [
            (Unavailable::NeedsAdmin, Unavailable::UdisksMissing),
            (Unavailable::ToolMissing, Unavailable::UdisksMissing),
            (Unavailable::Asleep, Unavailable::Asleep),
        ] {
            assert_eq!(first_proof(Answer::Missing, || Err(error)), Err(reason));
        }
    }

    #[test]
    fn virtual_file_systems_have_no_disk_health() {
        assert_eq!(
            disk_health(Path::new("/proc/self")),
            Err(Unavailable::NotADisk)
        );
    }

    #[test]
    fn open_smb_shares_are_found_in_gvfs_kio_fuse_or_cifs_mounts() {
        let run_user = std::env::temp_dir().join(format!("scandisk-smb-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&run_user);
        let gvfs = run_user.join("gvfs/smb-share:server=nas.local,share=mes%20photos,user=bob");
        let kio = run_user.join("kio-fuse-AbCd/smb/bob@nas2/Documents");
        for dir in [&gvfs, &kio] {
            std::fs::create_dir_all(dir).expect("création");
        }
        let cifs = MountEntry {
            root: PathBuf::from("/"),
            mount_point: PathBuf::from("/mnt/compta"),
            fs_type: "cifs".into(),
            source: "//NAS3/Compta".into(),
        };
        let find = |server: &str, share: &str| {
            find_smb_share(&run_user, std::slice::from_ref(&cifs), server, share)
        };
        assert_eq!(find("NAS.local", "Mes Photos"), Some(gvfs.clone()));
        assert_eq!(find("nas2", "documents"), Some(kio.clone()));
        assert_eq!(find("nas3", "compta"), Some(PathBuf::from("/mnt/compta")));
        assert_eq!(find("nas.local", "autre"), None, "partage non ouvert");
        assert_eq!(find("inconnu", "photos"), None);
        let _ = std::fs::remove_dir_all(&run_user);
    }

    /// Un sous-dossier du partage remonté par un montage lié porte la même source que le
    /// partage : il ne doit pas passer pour le partage entier.
    #[test]
    fn a_bind_mounted_subfolder_is_not_the_whole_share() {
        let run_user = Path::new("/nonexistent-run-user");
        let bind =
            b"40 30 0:51 /Factures /mnt/factures rw,relatime - cifs //NAS3/Compta rw,vers=3.1.1\n";
        let whole = b"38 30 0:51 / /mnt/compta rw,relatime - cifs //NAS3/Compta rw,vers=3.1.1\n";
        let only_bind = parse_mount_entries(bind);
        assert_eq!(find_smb_share(run_user, &only_bind, "nas3", "compta"), None);
        let both = parse_mount_entries(&[&bind[..], &whole[..]].concat());
        assert_eq!(
            find_smb_share(run_user, &both, "nas3", "compta"),
            Some(PathBuf::from("/mnt/compta"))
        );
    }

    const PASSWD: &str = "root:x:0:0:root:/root:/bin/bash\n\
camille:x:1000:1000:Camille Martin,,,:/srv/camille:/bin/zsh\n\
sansnom:x:1001:1001::/srv/sansnom:/bin/sh\n";

    #[test]
    fn session_is_the_user_behind_sudo_pkexec_or_login() {
        let session = |sudo, pkexec, login| session_account(sudo, pkexec, login, 0);
        assert_eq!(
            session(Some("camille"), Some("1001"), Some("1002")),
            Account::Name("camille".into())
        );
        assert_eq!(session(Some(" "), Some("1001"), None), Account::Uid(1001));
        assert_eq!(session(None, None, Some("1000\n")), Account::Uid(1000));
        assert_eq!(session(None, None, Some("4294967295")), Account::Uid(0));
        assert_eq!(session(None, Some("abc"), None), Account::Uid(0));
    }

    #[test]
    fn accounts_are_found_by_name_or_uid_with_their_full_name() {
        let camille = UserEntry {
            name: "camille".into(),
            full_name: Some("Camille Martin".into()),
        };
        assert_eq!(
            find_account(PASSWD, &Account::Uid(1000)),
            Some(camille.clone())
        );
        assert_eq!(
            find_account(PASSWD, &Account::Name("camille".into())),
            Some(camille)
        );
        assert_eq!(
            find_account(PASSWD, &Account::Uid(1001)).and_then(|u| u.full_name),
            None
        );
        assert_eq!(find_account(PASSWD, &Account::Uid(4242)), None);
        assert_eq!(find_account("ligne:cassée", &Account::Uid(0)), None);
    }

    const SAMPLE: &[u8] = b"22 1 0:21 / / rw,relatime shared:1 - btrfs /dev/nvme0n1p2 rw\n\
23 22 0:22 / /proc rw,nosuid - proc proc rw\n\
40 22 0:40 / /mnt/nas rw - nfs4 nas:/export rw\n\
41 22 0:41 / /mnt/mon\\040disque rw - ext4 /dev/sdb1 rw\n\
42 22 0:42 / /media/x/remote rw,nosuid shared:5 - fuse.sshfs user@h: rw\n";

    #[test]
    fn volume_selection() {
        let volumes = select_volumes(parse_mount_entries(SAMPLE));
        let points: Vec<_> = volumes.iter().map(|v| v.mount_point.clone()).collect();
        assert_eq!(
            points,
            [
                PathBuf::from("/"),
                PathBuf::from("/media/x/remote"),
                PathBuf::from("/mnt/mon disque"),
                PathBuf::from("/mnt/nas"),
            ]
        );
        assert_eq!(volumes[0].label, "/dev/nvme0n1p2");
        assert_eq!(volumes[0].kind, VolumeKind::Fixed);
        assert_eq!(volumes[1].kind, VolumeKind::Network);
        // Le type de /dev/sdb1 (fixe ou amovible) dépend de la machine : non vérifié ici.
    }

    #[test]
    fn root_volume_has_space() {
        let volumes = list_volumes();
        let root = volumes.iter().find(|v| v.mount_point == Path::new("/"));
        if let Some(root) = root {
            let space = root.space.unwrap();
            assert!(space.total > 0 && space.free <= space.total);
        }
    }

    fn shared(content: &str, root: &str, cross: bool, plain: &[&str]) -> Vec<String> {
        let excluded = [PathBuf::from("/run")];
        let mounts = visible_mounts(content.as_bytes());
        let subvolume = |path: &Path| !plain.iter().any(|dir| Path::new(dir) == path);
        let places = places_under(&mounts, Path::new(root), &excluded, cross, subvolume);
        let mut lines: Vec<String> = places
            .iter()
            .map(|(path, place)| {
                let path: PathBuf = path.components().collect();
                format!("{} {place:?}", path.display())
            })
            .collect();
        lines.sort();
        lines
    }

    fn counted(lines: &[String]) -> Vec<&str> {
        let counted = lines
            .iter()
            .filter_map(|line| line.strip_suffix(" Counted"));
        counted.filter(|path| *path != "/").collect()
    }

    #[test]
    fn mounted_subvolumes_of_the_same_disk() {
        let content = "28 1 0:25 /@ / rw - btrfs /dev/nvme1n1p2 rw,subvol=/@
30 28 0:26 / /tmp rw - tmpfs tmpfs rw
31 28 0:25 /@home /home rw - btrfs /dev/nvme1n1p2 rw,subvol=/@home
32 31 0:50 /travail /home/x/travail rw - btrfs /dev/sda1 rw,subvol=/
33 28 0:25 /@cache /var/cache rw - btrfs /dev/nvme1n1p2 rw,subvol=/@cache
34 28 0:50 / /mnt/autre rw - btrfs /dev/sda1 rw,subvol=/
35 34 0:25 /@x /mnt/autre/x rw - btrfs /dev/nvme1n1p2 rw,subvol=/@x
36 28 0:25 /@run /run/x rw - btrfs /dev/nvme1n1p2 rw,subvol=/@run
37 28 0:25 /@vieux /srv rw - btrfs /dev/nvme1n1p2 rw,subvol=/@vieux
38 37 0:60 / /srv rw - ext4 /dev/sdb1 rw
39 28 0:25 /@cachee /opt/a rw - btrfs /dev/nvme1n1p2 rw,subvol=/@cachee
40 28 0:61 / /opt rw - ext4 /dev/sdc1 rw
";
        let all = shared(content, "/", false, &[]);
        let expected = ["/home", "/home/x", "/mnt", "/var", "/var/cache"];
        assert_eq!(counted(&all), expected);
        assert!(
            !all.iter().any(|line| line.ends_with("Elsewhere")),
            "{all:?}"
        );
        let crossed = shared(content, "/", true, &[]);
        let expected = [
            "/home",
            "/home/x",
            "/mnt",
            "/mnt/autre/x",
            "/var",
            "/var/cache",
        ];
        assert_eq!(counted(&crossed), expected);
        assert_eq!(
            counted(&shared(content, "/var", false, &[])),
            ["/var", "/var/cache"]
        );
        assert!(
            shared(content, "/home", false, &[]).is_empty(),
            "rien d'autre"
        );
        assert!(shared(content, "/tmp", true, &[]).is_empty());
        let sample = String::from_utf8_lossy(SAMPLE);
        assert!(shared(&sample, "/", false, &[]).is_empty());
    }

    /// Deux endroits qui cachent chacun autre chose : tout ce qui se voit est compté une fois.
    #[test]
    fn what_a_mount_hides_is_counted_where_it_still_shows() {
        let content = "28 1 0:25 /@ / rw - btrfs /dev/a rw
31 28 0:25 /@b /b1 rw - btrfs /dev/a rw
32 28 0:25 /@b /b2 rw - btrfs /dev/a rw
33 31 0:26 / /b1/disque rw - tmpfs none rw
34 32 0:27 / /b2/x/autre rw - tmpfs none rw
";
        let lines = shared(content, "/", false, &[]);
        let place = |path: &str| {
            let line = lines.iter().find_map(|line| line.strip_prefix(path));
            line.map(str::trim)
        };
        assert_eq!(place("/b1 "), Some("Counted"));
        assert_eq!(place("/b2 "), Some("Crossed"));
        assert_eq!(place("/b2/disque "), Some("Counted"));
        assert_eq!(place("/b1/x "), Some("Counted"));
        assert_eq!(place("/b2/x "), Some("Elsewhere"));
        // L'autre disque monté dans un dossier compté ailleurs est atteint avec cross_mounts.
        let lines = shared(content, "/", true, &[]);
        assert!(lines.contains(&"/b2/x Crossed".to_owned()), "{lines:?}");
    }

    /// Un sous-volume se compte là où il est monté, un dossier à sa place plutôt qu'à travers
    /// un montage lié ; ce que le second endroit cache reste compté au premier.
    #[test]
    fn a_subvolume_and_a_bind_mount_are_counted_in_the_expected_place() {
        let content = "28 1 0:25 / / rw - btrfs /dev/a rw
31 28 0:25 /home /srv/home rw - btrfs /dev/a rw
32 31 0:26 / /srv/home/x rw - tmpfs none rw
33 28 0:25 /etc/a /opt/lie rw - btrfs /dev/a rw
";
        let lines = shared(content, "/", false, &["/opt/lie"]);
        for line in [
            "/srv/home Counted",
            "/home Crossed",
            "/home/x Counted",
            "/etc/a Counted",
            "/opt/lie Elsewhere",
        ] {
            assert!(lines.contains(&line.to_owned()), "{line} : {lines:?}");
        }
        let places = places_under(
            &visible_mounts(content.as_bytes()),
            Path::new("/"),
            &[],
            false,
            |path: &Path| path != Path::new("/opt/lie"),
        );
        let place = |path: &str| place_of(&places, Path::new(path));
        assert_eq!(place("/home/x/y"), Place::Counted);
        assert_eq!(place("/home/y"), Place::Elsewhere);
        assert_eq!(place("/opt/lie/z"), Place::Elsewhere);
        assert_eq!(place("/usr"), Place::Counted);
    }

    /// Un dossier réanalysé seul ne recompte pas ce que l'analyse entière compte ailleurs.
    #[test]
    fn a_folder_rescanned_alone_keeps_the_places_of_the_whole_scan() {
        let content = b"28 1 0:25 /@ / rw - btrfs /dev/a rw
31 28 0:25 /@home /home rw - btrfs /dev/a rw
32 28 0:25 / /mnt/tete rw - btrfs /dev/a rw
33 28 0:50 / /mnt/usb rw - btrfs /dev/b rw
34 33 0:50 /@x /mnt/usb/x rw - btrfs /dev/b rw
";
        let mounts = visible_mounts(content);
        let within = |whole: &str, walk: &str, path: &str| {
            let (whole, walk) = (Path::new(whole), Path::new(walk));
            let places = places_within(&mounts, whole, walk, &[], false, |_| true);
            place_of(&places, Path::new(path))
        };
        assert_eq!(within("/", "/", "/mnt/tete/@home"), Place::Elsewhere);
        assert_eq!(within("/", "/mnt", "/mnt/tete/@home"), Place::Elsewhere);
        assert_eq!(within("/mnt", "/mnt", "/mnt/tete/@home"), Place::Counted);
        // Un dossier compté ailleurs le reste quand il est réanalysé, sauf analyse à part.
        let alias = "/mnt/tete/@home";
        assert_eq!(within("/", alias, alias), Place::Elsewhere);
        assert_eq!(within(alias, alias, alias), Place::Counted);
        // Un autre disque a ses propres sous-volumes.
        assert_eq!(within("/", "/mnt/usb", "/mnt/usb/@x"), Place::Elsewhere);
    }

    #[test]
    fn mountinfo_parsing() {
        let table = parse_mountinfo(SAMPLE);
        let mounts = table.mount_points.unwrap();
        assert!(mounts.contains(Path::new("/")));
        assert!(mounts.contains(Path::new("/proc")));
        assert!(mounts.contains(Path::new("/mnt/mon disque")));
        assert_eq!(mounts.len(), 5);
        assert!(table.network.contains(Path::new("/mnt/nas")));
        assert!(table.network.contains(Path::new("/media/x/remote")));
        assert_eq!(table.network.len(), 2);
    }
}
