//! Lecture rapide d'un volume NTFS par sa table maîtresse des fichiers (MFT), comme
//! WizTree : au lieu de parcourir les dossiers un par un, on lit la MFT d'un bloc et on
//! reconstruit l'arborescence en mémoire.
//!
//! Ce module ne fait que **décoder** des octets (en code sûr, testable sur tout système) :
//! en-têtes d'enregistrement `FILE` et leurs « fixups », attributs `$STANDARD_INFORMATION`,
//! `$FILE_NAME`, `$DATA`, `$REPARSE_POINT`, « data runs » ; puis il construit l'arbre.
//! L'accès au volume brut (droits administrateur) est dans `platform/windows.rs`.

use std::ffi::OsString;
use std::path::{Component, Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use crate::model::{Node, NodeFlags, NodeId, Tree};
use crate::progress::{CancelToken, Progress};

/// Enregistrement du dossier racine du volume.
pub const ROOT_RECORD: u64 = 5;
/// Les enregistrements 0 à 23 sont des métafichiers NTFS ($MFT, $LogFile, $Extend…),
/// invisibles pour un parcours classique : on les ignore (sauf la racine).
pub const FIRST_USER_RECORD: u64 = 24;

// Types d'attributs.
const ATTR_STANDARD_INFORMATION: u32 = 0x10;
const ATTR_FILE_NAME: u32 = 0x30;
const ATTR_DATA: u32 = 0x80;
const ATTR_REPARSE_POINT: u32 = 0xC0;
const ATTR_END: u32 = 0xFFFF_FFFF;

// Indicateurs d'en-tête et d'attribut.
const RECORD_IN_USE: u16 = 0x0001;
const RECORD_IS_DIRECTORY: u16 = 0x0002;
const ATTR_FLAG_COMPRESSED: u16 = 0x0001;
const ATTR_FLAG_SPARSE: u16 = 0x8000;
/// Espace de noms DOS seul (nom court 8.3) : doublon d'un nom Win32, ignoré.
const NAMESPACE_DOS: u8 = 2;

/// Étiquettes de points d'analyse utiles.
const REPARSE_NAME_SURROGATE: u32 = 0x2000_0000;
const REPARSE_TAG_WOF: u32 = 0x8000_0017;
/// Étiquettes des fichiers « à la demande » (OneDrive) : famille 0x9000_x01A.
const REPARSE_CLOUD_MASK: u32 = 0xF000_0FFF;
const REPARSE_CLOUD: u32 = 0x9000_001A;
/// Attributs « hors ligne » et « rappel à l'accès » (winnt.h). « Rappel à l'ouverture » n'en
/// est pas : Windows ne l'indique qu'en listant un dossier. Sur le disque, le même bit
/// (0x0004_0000) dit que le fichier a des attributs étendus, comme une bonne part des fichiers
/// de Windows et leurs copies.
const CLOUD_ATTRIBUTES: u32 = 0x0000_1000 | 0x0040_0000;
/// Flux nommé où la compression WOF/CompactOS range les données compressées.
const WOF_STREAM: &str = "WofCompressedData";

/// Écart entre l'époque Windows (1601) et l'époque Unix (1970), en secondes.
const EPOCH_DIFF_SECS: i64 = 11_644_473_600;

/// Un nom (lien) d'un fichier : dossier parent et nom.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MftName {
    pub parent: u64,
    pub name: OsString,
}

/// Ce que la MFT nous apprend d'un fichier ou dossier (après fusion des enregistrements
/// d'extension dans leur enregistrement de base).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MftEntry {
    pub in_use: bool,
    pub is_dir: bool,
    /// Noms Win32/POSIX (plusieurs pour un fichier à liens durs).
    pub names: Vec<MftName>,
    /// Date de modification, secondes Unix (`None` si absente).
    pub modified: Option<i64>,
    /// Taille logique du flux de données principal.
    pub logical: u64,
    /// Taille allouée du flux principal (compressée ou creuse comprise).
    pub allocated: u64,
    /// Taille allouée du flux `WofCompressedData` (compression CompactOS).
    pub wof_allocated: u64,
    /// Étiquette de point d'analyse (0 : aucun).
    pub reparse_tag: u32,
    /// Point d'analyse rangé hors de l'enregistrement, donc étiquette inconnue.
    pub reparse_elsewhere: bool,
    /// Attributs de fichier Windows (`$STANDARD_INFORMATION`).
    pub attributes: u32,
}

impl MftEntry {
    /// Lien symbolique, jonction ou dossier de montage : jamais suivi.
    pub fn is_link(&self) -> bool {
        self.reparse_tag & REPARSE_NAME_SURROGATE != 0
    }

    /// Contenu absent du disque, en entier ou en partie : fichier marqué hors ligne ou à
    /// rappeler (attributs), ou fichier d'un service en ligne (point d'analyse cloud) qui
    /// n'occupe pas toute sa taille. Un fichier de OneDrive présent sur le disque garde ce point
    /// d'analyse, sans les attributs.
    pub fn is_cloud(&self) -> bool {
        let service =
            self.reparse_elsewhere || self.reparse_tag & REPARSE_CLOUD_MASK == REPARSE_CLOUD;
        self.attributes & CLOUD_ATTRIBUTES != 0
            || (service && self.total_allocated() < self.logical)
    }

    /// Taille allouée réelle : flux principal, plus les données compressées WOF.
    pub fn total_allocated(&self) -> u64 {
        if self.reparse_tag == REPARSE_TAG_WOF {
            self.allocated + self.wof_allocated
        } else {
            self.allocated
        }
    }
}

/// Erreurs de la lecture MFT (le scan se rabat alors sur le parcours classique).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MftError {
    /// Volume illisible directement : pas administrateur, pas NTFS, chemin non géré…
    Unavailable(String),
    /// MFT incohérente (enregistrement $MFT illisible, data runs invalides…).
    Corrupt(&'static str),
    /// Dossier demandé introuvable dans la MFT.
    NotFound,
    Cancelled,
}

// --- Lecture d'entiers petit-boutistes (bornée : jamais de panique) --------------------

fn u8_at(b: &[u8], at: usize) -> Option<u8> {
    b.get(at).copied()
}

fn u16_at(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

fn u64_at(b: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_le_bytes(b.get(at..at + 8)?.try_into().ok()?))
}

/// Numéro d'enregistrement d'une référence de fichier (48 bits bas ; 16 bits de séquence).
fn record_number(reference: u64) -> u64 {
    reference & 0x0000_FFFF_FFFF_FFFF
}

fn filetime_to_unix(ticks: u64) -> Option<i64> {
    if ticks == 0 {
        return None;
    }
    i64::try_from(ticks / 10_000_000)
        .ok()
        .map(|s| s - EPOCH_DIFF_SECS)
}

/// Décode un nom UTF-16 (exact sous Windows, converti en UTF-8 ailleurs).
fn utf16_name(b: &[u8], at: usize, chars: usize) -> Option<OsString> {
    let bytes = b.get(at..at + chars * 2)?;
    let units: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .collect();
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStringExt;
        Some(OsString::from_wide(&units))
    }
    #[cfg(not(windows))]
    {
        Some(OsString::from(String::from_utf16_lossy(&units)))
    }
}

/// Applique les « fixups » (update sequence array) d'un enregistrement : NTFS remplace
/// les deux derniers octets de chaque secteur par un numéro de séquence, et range les
/// vrais octets dans un tableau en tête d'enregistrement. Échoue si un secteur ne
/// porte pas le bon numéro (enregistrement écrit à moitié).
pub fn apply_fixups(record: &mut [u8], sector_size: usize) -> bool {
    let (Some(offset), Some(count)) = (u16_at(record, 4), u16_at(record, 6)) else {
        return false;
    };
    let (offset, count) = (usize::from(offset), usize::from(count));
    if count == 0 || sector_size < 2 {
        return false;
    }
    let Some(usn) = u16_at(record, offset) else {
        return false;
    };
    for i in 1..count {
        let end = i * sector_size;
        let (Some(stored), Some(original)) =
            (u16_at(record, end - 2), u16_at(record, offset + 2 * i))
        else {
            return false;
        };
        if stored != usn {
            return false;
        }
        record[end - 2..end].copy_from_slice(&original.to_le_bytes());
    }
    true
}

/// Contenu décodé d'un enregistrement.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ParsedRecord {
    /// Enregistrement de base (0 si c'est lui-même la base).
    pub base: u64,
    pub entry: MftEntry,
}

/// Décode un enregistrement (fixups déjà appliqués). `None` : pas un enregistrement
/// `FILE` valide, ou enregistrement libre.
pub fn parse_record(record: &[u8]) -> Option<ParsedRecord> {
    if record.get(0..4)? != b"FILE" {
        return None;
    }
    let flags = u16_at(record, 0x16)?;
    if flags & RECORD_IN_USE == 0 {
        return None;
    }
    let used = (u32_at(record, 0x18)? as usize).min(record.len());
    let mut parsed = ParsedRecord {
        base: record_number(u64_at(record, 0x20)?),
        entry: MftEntry {
            in_use: true,
            is_dir: flags & RECORD_IS_DIRECTORY != 0,
            ..MftEntry::default()
        },
    };
    let mut at = usize::from(u16_at(record, 0x14)?);
    while at + 16 <= used {
        let kind = u32_at(record, at)?;
        if kind == ATTR_END {
            break;
        }
        let len = u32_at(record, at + 4)? as usize;
        if len < 16 || at + len > used {
            break;
        }
        parse_attribute(&record[at..at + len], kind, &mut parsed.entry);
        at += len;
    }
    Some(parsed)
}

/// Décode un attribut et complète `entry`. Les attributs mal formés sont ignorés.
fn parse_attribute(attr: &[u8], kind: u32, entry: &mut MftEntry) {
    let Some(non_resident) = u8_at(attr, 8) else {
        return;
    };
    let name_len = usize::from(u8_at(attr, 9).unwrap_or(0));
    let name_offset = usize::from(u16_at(attr, 0x0A).unwrap_or(0));
    let flags = u16_at(attr, 0x0C).unwrap_or(0);
    let resident_value = || -> Option<&[u8]> {
        let len = u32_at(attr, 0x10)? as usize;
        let off = usize::from(u16_at(attr, 0x14)?);
        attr.get(off..off + len)
    };
    match kind {
        ATTR_STANDARD_INFORMATION if non_resident == 0 => {
            if let Some(value) = resident_value() {
                entry.modified = u64_at(value, 8).and_then(filetime_to_unix);
                entry.attributes = u32_at(value, 0x20).unwrap_or(0);
            }
        }
        ATTR_FILE_NAME if non_resident == 0 => {
            let Some(value) = resident_value() else {
                return;
            };
            let (Some(parent), Some(chars), Some(namespace)) =
                (u64_at(value, 0), u8_at(value, 0x40), u8_at(value, 0x41))
            else {
                return;
            };
            if namespace == NAMESPACE_DOS {
                return;
            }
            if let Some(name) = utf16_name(value, 0x42, usize::from(chars)) {
                entry.names.push(MftName {
                    parent: record_number(parent),
                    name,
                });
            }
        }
        ATTR_DATA => {
            let stream = (name_len > 0)
                .then(|| utf16_name(attr, name_offset, name_len))
                .flatten();
            let is_wof = stream.as_deref().is_some_and(|s| s == WOF_STREAM);
            if stream.is_some() && !is_wof {
                return; // autre flux nommé (Zone.Identifier…) : ignoré
            }
            if non_resident == 0 {
                // Données dans l'enregistrement MFT : Windows compte comme taille allouée
                // la taille arrondie à 8 octets (AllocationSize de FileStandardInfo).
                if !is_wof {
                    entry.logical = u32_at(attr, 0x10).map_or(0, u64::from);
                    entry.allocated = entry.logical.next_multiple_of(8);
                }
                return;
            }
            // Les tailles ne figurent que dans le premier fragment (VCN de départ nul).
            if u64_at(attr, 0x10) != Some(0) {
                return;
            }
            let packed = flags & (ATTR_FLAG_COMPRESSED | ATTR_FLAG_SPARSE) != 0;
            let allocated = if packed {
                u64_at(attr, 0x40).unwrap_or(0)
            } else {
                u64_at(attr, 0x28).unwrap_or(0)
            };
            if is_wof {
                entry.wof_allocated = allocated;
            } else {
                entry.allocated = allocated;
                entry.logical = u64_at(attr, 0x30).unwrap_or(0);
            }
        }
        ATTR_REPARSE_POINT if non_resident == 0 => {
            if let Some(tag) = resident_value().and_then(|v| u32_at(v, 0)) {
                entry.reparse_tag = tag;
            }
        }
        ATTR_REPARSE_POINT => entry.reparse_elsewhere = true,
        _ => {}
    }
}

/// Fusionne un enregistrement d'extension dans son enregistrement de base.
pub fn merge_into(base: &mut MftEntry, ext: MftEntry) {
    base.names.extend(ext.names);
    if ext.logical > 0 || ext.allocated > 0 {
        base.logical = ext.logical;
        base.allocated = ext.allocated;
    }
    if ext.wof_allocated > 0 {
        base.wof_allocated = ext.wof_allocated;
    }
    if ext.reparse_tag != 0 {
        base.reparse_tag = ext.reparse_tag;
    }
    if base.modified.is_none() {
        base.modified = ext.modified;
    }
    base.reparse_elsewhere |= ext.reparse_elsewhere;
    base.attributes |= ext.attributes;
}

/// Fragments (« data runs ») d'un attribut non résident : (LCN de départ, nombre de
/// clusters). Les fragments creux (sans LCN) sont renvoyés avec `None`.
pub fn decode_runs(runs: &[u8]) -> Option<Vec<(Option<i64>, u64)>> {
    let mut out = Vec::new();
    let mut at = 0;
    let mut lcn: i64 = 0;
    while let Some(&header) = runs.get(at) {
        if header == 0 {
            return Some(out);
        }
        let len_size = usize::from(header & 0x0F);
        let off_size = usize::from(header >> 4);
        if len_size == 0 || len_size > 8 || off_size > 8 {
            return None;
        }
        let len_bytes = runs.get(at + 1..at + 1 + len_size)?;
        let mut length = 0u64;
        for (i, b) in len_bytes.iter().enumerate() {
            length |= u64::from(*b) << (8 * i);
        }
        if off_size == 0 {
            out.push((None, length));
        } else {
            let off_bytes = runs.get(at + 1 + len_size..at + 1 + len_size + off_size)?;
            let mut delta = 0i64;
            for (i, b) in off_bytes.iter().enumerate() {
                delta |= i64::from(*b) << (8 * i);
            }
            // Extension de signe sur la largeur réelle du décalage.
            let shift = 64 - 8 * off_size as u32;
            delta = (delta << shift) >> shift;
            lcn = lcn.checked_add(delta)?;
            out.push((Some(lcn), length));
        }
        at += 1 + len_size + off_size;
    }
    None
}

/// Fragments du flux de données principal d'un enregistrement (celui de `$MFT` : où
/// lire la MFT elle-même).
pub fn data_runs(record: &[u8]) -> Option<Vec<(Option<i64>, u64)>> {
    let used = (u32_at(record, 0x18)? as usize).min(record.len());
    let mut at = usize::from(u16_at(record, 0x14)?);
    while at + 16 <= used {
        let kind = u32_at(record, at)?;
        let len = u32_at(record, at + 4)? as usize;
        if kind == ATTR_END || len < 16 || at + len > used {
            break;
        }
        let attr = &record[at..at + len];
        if kind == ATTR_DATA && u8_at(attr, 8) == Some(1) && u8_at(attr, 9) == Some(0) {
            let runs_at = usize::from(u16_at(attr, 0x20)?);
            return decode_runs(attr.get(runs_at..)?);
        }
        at += len;
    }
    None
}

// --- Construction de l'arbre ----------------------------------------------------------------

/// Enfants de chaque dossier, sous forme compacte : `start[p]..start[p + 1]` indexe
/// `items`, qui contient (enregistrement enfant, index du nom).
struct Children {
    start: Vec<u32>,
    items: Vec<(u32, u16)>,
}

impl Children {
    fn build(entries: &[MftEntry]) -> Children {
        let n = entries.len();
        let mut counts = vec![0u32; n + 1];
        let visible =
            |record: usize, e: &MftEntry| e.in_use && (record as u64 >= FIRST_USER_RECORD);
        for (record, e) in entries.iter().enumerate() {
            if !visible(record, e) {
                continue;
            }
            for name in &e.names {
                if let Some(c) = usize::try_from(name.parent)
                    .ok()
                    .and_then(|p| counts.get_mut(p))
                {
                    *c += 1;
                }
            }
        }
        let mut start = vec![0u32; n + 1];
        for p in 0..n {
            start[p + 1] = start[p] + counts[p];
        }
        let mut fill = start.clone();
        let mut items = vec![(0u32, 0u16); start[n] as usize];
        for (record, e) in entries.iter().enumerate() {
            if !visible(record, e) {
                continue;
            }
            for (k, name) in e.names.iter().enumerate() {
                let Ok(p) = usize::try_from(name.parent) else {
                    continue;
                };
                if p >= n {
                    continue;
                }
                let slot = fill[p] as usize;
                items[slot] = (record as u32, k as u16);
                fill[p] += 1;
            }
        }
        Children { start, items }
    }

    fn of(&self, record: u64) -> &[(u32, u16)] {
        let r = record as usize;
        match (self.start.get(r), self.start.get(r + 1)) {
            (Some(&a), Some(&b)) => &self.items[a as usize..b as usize],
            _ => &[],
        }
    }
}

/// Composants d'un chemin sous la racine du volume (`C:\Windows\System32` →
/// `["Windows", "System32"]`).
pub fn relative_components(volume_root: &Path, target: &Path) -> Option<Vec<OsString>> {
    let normalize = |p: &Path| -> Vec<OsString> {
        p.components()
            .filter_map(|c| match c {
                Component::Normal(s) => Some(s.to_os_string()),
                _ => None,
            })
            .collect()
    };
    let root = normalize(volume_root);
    let full = normalize(target);
    let same_prefix = full.len() >= root.len()
        && full.iter().zip(&root).all(|(a, b)| {
            a.to_string_lossy()
                .eq_ignore_ascii_case(&b.to_string_lossy())
        });
    same_prefix.then(|| full[root.len()..].to_vec())
}

/// Enregistrement du dossier visé (noms comparés sans tenir compte de la casse).
fn locate(entries: &[MftEntry], children: &Children, components: &[OsString]) -> Option<u64> {
    let mut current = ROOT_RECORD;
    for wanted in components {
        let wanted = wanted.to_string_lossy().to_lowercase();
        let (child, _) = children.of(current).iter().find(|&&(child, k)| {
            entries[child as usize].names[usize::from(k)]
                .name
                .to_string_lossy()
                .to_lowercase()
                == wanted
        })?;
        current = u64::from(*child);
        if !entries[current as usize].is_dir {
            return None;
        }
    }
    Some(current)
}

/// Construit dans `tree` (qui ne contient que la racine) l'arborescence du dossier
/// `target`, à partir des entrées de la MFT. Même résultat qu'un parcours classique,
/// aux différences près documentées dans DECISIONS.md (fichiers résidents à 0 octet
/// alloué, dossiers protégés lisibles).
#[allow(clippy::too_many_arguments)]
pub fn build_tree(
    entries: &[MftEntry],
    volume_root: &Path,
    target: &Path,
    excluded: &[PathBuf],
    tree: &Mutex<Tree>,
    cancel: &CancelToken,
    progress: &Progress,
) -> Result<(), MftError> {
    let children = Children::build(entries);
    let components = relative_components(volume_root, target).ok_or(MftError::NotFound)?;
    let start = locate(entries, &children, &components).ok_or(MftError::NotFound)?;
    // Dossiers exclus (option du scan) : affichés comme « ignorés », jamais parcourus.
    let skipped: std::collections::HashSet<u64> = excluded
        .iter()
        .filter_map(|p| relative_components(volume_root, p))
        .filter_map(|c| locate(entries, &children, &c))
        .collect();
    {
        let mut t = tree.lock().unwrap_or_else(PoisonError::into_inner);
        t.set_root_modified(entries[start as usize].modified);
    }
    // Fichier déjà compté (liens durs : le premier nom rencontré compte).
    let mut counted = vec![false; entries.len()];
    let mut queue = std::collections::VecDeque::from([(start, NodeId::ROOT)]);
    while let Some((record, id)) = queue.pop_front() {
        if cancel.is_cancelled() {
            return Err(MftError::Cancelled);
        }
        let mut nodes = Vec::new();
        let mut descend = Vec::new();
        let (mut logical, mut allocated, mut files, mut dirs) = (0u64, 0u64, 0u32, 0u32);
        for &(child, k) in children.of(record) {
            let e = &entries[child as usize];
            let name = e.names[usize::from(k)].name.clone().into_boxed_os_str();
            let mut flags = NodeFlags::empty();
            let link = e.is_link();
            if link {
                flags.insert(NodeFlags::LINK);
            }
            let mut node;
            if e.is_dir && !link {
                flags.insert(NodeFlags::DIR);
                if skipped.contains(&u64::from(child)) {
                    flags.insert(NodeFlags::SKIPPED);
                } else {
                    descend.push((nodes.len(), u64::from(child)));
                }
                node = Node::new(name, flags);
                dirs += 1;
            } else {
                if e.is_cloud() {
                    flags.insert(NodeFlags::CLOUD);
                }
                let first = !std::mem::replace(&mut counted[child as usize], true);
                if !first {
                    flags.insert(NodeFlags::HARDLINK_DUP);
                }
                node = Node::new(name, flags);
                node.logical = e.logical;
                node.allocated = e.total_allocated();
                files += 1;
                if first {
                    logical += node.logical;
                    allocated += node.allocated;
                }
            }
            node.modified = e.modified.unwrap_or(Node::UNKNOWN_TIME);
            nodes.push(node);
        }
        progress.add(u64::from(files), u64::from(dirs), logical);
        if nodes.is_empty() {
            continue;
        }
        let mut t = tree.lock().unwrap_or_else(PoisonError::into_inner);
        let first = t
            .push_children(id, nodes)
            .ok_or(MftError::Corrupt(crate::text::MFT_TREE_TOO_LARGE.get()))?;
        t.add_to_ancestors(
            id,
            crate::model::Totals {
                logical,
                allocated,
                files,
                dirs,
            },
        );
        drop(t);
        queue.extend(
            descend
                .into_iter()
                .map(|(slot, rec)| (rec, first.offset(slot))),
        );
    }
    Ok(())
}

/// Chemin du dossier racine d'un volume à partir d'une lettre (`C` → `C:\`).
pub fn drive_root(letter: char) -> PathBuf {
    PathBuf::from(format!("{letter}:\\"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const RECORD: usize = 1024;
    const SECTOR: usize = 512;

    /// Fabrique d'enregistrements `FILE` pour les tests.
    struct RecordBuilder {
        buf: Vec<u8>,
        at: usize,
    }

    impl RecordBuilder {
        fn new(flags: u16, base: u64) -> RecordBuilder {
            let mut buf = vec![0u8; RECORD];
            buf[0..4].copy_from_slice(b"FILE");
            buf[4..6].copy_from_slice(&0x30u16.to_le_bytes()); // tableau de fixups
            buf[6..8].copy_from_slice(&3u16.to_le_bytes()); // 1 + 2 secteurs
            buf[0x14..0x16].copy_from_slice(&0x38u16.to_le_bytes());
            buf[0x16..0x18].copy_from_slice(&flags.to_le_bytes());
            buf[0x20..0x28].copy_from_slice(&base.to_le_bytes());
            RecordBuilder { buf, at: 0x38 }
        }

        fn attr(mut self, kind: u32, body: &[u8]) -> RecordBuilder {
            let len = (body.len() + 7) & !7;
            let a = self.at;
            self.buf[a..a + body.len()].copy_from_slice(body);
            self.buf[a..a + 4].copy_from_slice(&kind.to_le_bytes());
            self.buf[a + 4..a + 8].copy_from_slice(&(len as u32).to_le_bytes());
            self.at += len;
            self
        }

        fn resident(self, kind: u32, value: &[u8]) -> RecordBuilder {
            let mut body = vec![0u8; 0x18 + value.len()];
            body[0x10..0x14].copy_from_slice(&(value.len() as u32).to_le_bytes());
            body[0x14..0x16].copy_from_slice(&0x18u16.to_le_bytes());
            body[0x18..].copy_from_slice(value);
            self.attr(kind, &body)
        }

        fn file_name(self, parent: u64, name: &str, namespace: u8) -> RecordBuilder {
            let units: Vec<u16> = name.encode_utf16().collect();
            let mut v = vec![0u8; 0x42 + units.len() * 2];
            v[0..8].copy_from_slice(&(parent | (1 << 48)).to_le_bytes());
            v[0x40] = units.len() as u8;
            v[0x41] = namespace;
            for (i, u) in units.iter().enumerate() {
                v[0x42 + 2 * i..0x44 + 2 * i].copy_from_slice(&u.to_le_bytes());
            }
            self.resident(ATTR_FILE_NAME, &v)
        }

        fn modified(self, unix: i64) -> RecordBuilder {
            let ticks = ((unix + EPOCH_DIFF_SECS) as u64) * 10_000_000;
            let mut v = vec![0u8; 0x30];
            v[8..16].copy_from_slice(&ticks.to_le_bytes());
            self.resident(ATTR_STANDARD_INFORMATION, &v)
        }

        fn non_resident_data(
            self,
            stream: &str,
            flags: u16,
            size: u64,
            alloc: u64,
            runs: &[u8],
        ) -> RecordBuilder {
            let units: Vec<u16> = stream.encode_utf16().collect();
            let name_at = 0x48;
            let runs_at = name_at + units.len() * 2;
            let mut body = vec![0u8; runs_at + runs.len() + 1];
            body[8] = 1;
            body[9] = units.len() as u8;
            body[0x0A..0x0C].copy_from_slice(&(name_at as u16).to_le_bytes());
            body[0x0C..0x0E].copy_from_slice(&flags.to_le_bytes());
            body[0x20..0x22].copy_from_slice(&(runs_at as u16).to_le_bytes());
            body[0x28..0x30].copy_from_slice(&alloc.to_le_bytes());
            body[0x30..0x38].copy_from_slice(&size.to_le_bytes());
            body[0x40..0x48].copy_from_slice(&alloc.to_le_bytes());
            for (i, u) in units.iter().enumerate() {
                body[name_at + 2 * i..name_at + 2 * i + 2].copy_from_slice(&u.to_le_bytes());
            }
            body[runs_at..runs_at + runs.len()].copy_from_slice(runs);
            self.attr(ATTR_DATA, &body)
        }

        /// Termine l'enregistrement et simule l'écriture disque (fixups posés).
        fn finish(mut self) -> Vec<u8> {
            let a = self.at;
            self.buf[a..a + 4].copy_from_slice(&ATTR_END.to_le_bytes());
            self.buf[0x18..0x1C].copy_from_slice(&((a + 8) as u32).to_le_bytes());
            let usn = 0x0042u16;
            self.buf[0x30..0x32].copy_from_slice(&usn.to_le_bytes());
            for i in 1..3 {
                let end = i * SECTOR;
                let original = [self.buf[end - 2], self.buf[end - 1]];
                self.buf[0x30 + 2 * i..0x32 + 2 * i].copy_from_slice(&original);
                self.buf[end - 2..end].copy_from_slice(&usn.to_le_bytes());
            }
            self.buf
        }
    }

    fn parse(mut raw: Vec<u8>) -> ParsedRecord {
        assert!(apply_fixups(&mut raw, SECTOR), "fixups");
        parse_record(&raw).expect("enregistrement")
    }

    #[test]
    fn fixups_detect_torn_records() {
        let mut raw = RecordBuilder::new(RECORD_IN_USE, 0).finish();
        let mut torn = raw.clone();
        torn[SECTOR - 1] ^= 0xff;
        assert!(!apply_fixups(&mut torn, SECTOR));
        assert!(apply_fixups(&mut raw, SECTOR));
    }

    #[test]
    fn data_runs_decoding() {
        // 0x21 : longueur sur 1 octet, décalage sur 2 ; second fragment relatif négatif ;
        // puis un fragment creux (décalage absent).
        let runs = [
            0x21, 0x10, 0x00, 0x01, 0x21, 0x08, 0xF0, 0xFF, 0x01, 0x04, 0x00,
        ];
        let decoded = decode_runs(&runs).expect("runs");
        assert_eq!(
            decoded,
            [(Some(0x100), 0x10), (Some(0x100 - 0x10), 8), (None, 4)]
        );
        assert!(decode_runs(&[0x21, 0x10]).is_none(), "tronqué");
    }

    #[test]
    fn resident_data_counts_its_size_rounded_to_8_bytes() {
        let rec = RecordBuilder::new(RECORD_IN_USE, 0)
            .file_name(40, "$IABC123.txt", 1)
            .resident(ATTR_DATA, &[7u8; 301])
            .finish();
        let e = parse(rec).entry;
        assert_eq!((e.logical, e.allocated), (301, 304));
    }

    #[test]
    fn file_record_fields() {
        let rec = RecordBuilder::new(RECORD_IN_USE, 0)
            .modified(1_700_000_000)
            .file_name(40, "RAPPOR~1.DOC", NAMESPACE_DOS)
            .file_name(40, "Rapport annuel.docx", 1)
            .non_resident_data("", 0, 10_000, 12_288, &[0x11, 0x03, 0x20, 0x00])
            .finish();
        let parsed = parse(rec);
        let e = parsed.entry;
        assert_eq!(parsed.base, 0);
        assert!(!e.is_dir);
        assert_eq!(e.names.len(), 1, "nom DOS ignoré");
        assert_eq!(e.names[0].name, "Rapport annuel.docx");
        assert_eq!(e.names[0].parent, 40);
        assert_eq!((e.logical, e.allocated), (10_000, 12_288));
        assert_eq!(e.modified, Some(1_700_000_000));
    }

    #[test]
    fn compressed_wof_and_reparse() {
        // Fichier CompactOS : flux principal creux, données dans WofCompressedData.
        let mut tag = vec![0u8; 8];
        tag[0..4].copy_from_slice(&REPARSE_TAG_WOF.to_le_bytes());
        let rec = RecordBuilder::new(RECORD_IN_USE, 0)
            .file_name(40, "ntoskrnl.exe", 3)
            .non_resident_data("", ATTR_FLAG_SPARSE, 1_000_000, 0, &[0x01, 0xF4, 0x00])
            .non_resident_data(WOF_STREAM, 0, 400_000, 401_408, &[0x11, 0x62, 0x30, 0x00])
            .resident(ATTR_REPARSE_POINT, &tag)
            .finish();
        let e = parse(rec).entry;
        assert_eq!(e.logical, 1_000_000);
        assert_eq!(e.total_allocated(), 401_408);
        assert!(!e.is_link());

        // Jonction : jamais suivie.
        let mut junction = vec![0u8; 8];
        junction[0..4].copy_from_slice(&0xA000_0003u32.to_le_bytes());
        let rec = RecordBuilder::new(RECORD_IN_USE | RECORD_IS_DIRECTORY, 0)
            .file_name(5, "Documents and Settings", 1)
            .resident(ATTR_REPARSE_POINT, &junction)
            .finish();
        assert!(parse(rec).entry.is_link());
    }

    #[test]
    fn offline_attribute_is_cloud() {
        assert!(with_attributes(0x1000).is_cloud());
        assert!(with_attributes(0x0040_0000).is_cloud());
    }

    /// Bibliothèque de System32 copiée ailleurs : elle garde ses attributs étendus, et son
    /// contenu est bien sur le disque.
    #[test]
    fn extended_attributes_are_not_cloud() {
        for attributes in [0x0004_0020, 0x0004_0620] {
            assert!(!with_attributes(attributes).is_cloud(), "{attributes:#x}");
        }
    }

    /// Fichier d'un service en ligne, reconnu à son seul point d'analyse, rangé dans un
    /// enregistrement d'extension ou hors de la MFT : en ligne s'il manque du contenu sur le
    /// disque, sinon présent.
    #[test]
    fn a_cloud_reparse_point_is_found_wherever_it_is() {
        let base = || MftEntry {
            logical: 5_000,
            ..with_attributes(0x0420)
        };
        let present = |entry: &MftEntry| MftEntry {
            allocated: 8_192,
            ..entry.clone()
        };
        assert!(!base().is_cloud());
        for tag in [0x9000_001Au32, 0x9000_F01A] {
            let mut point = vec![0u8; 8];
            point[0..4].copy_from_slice(&tag.to_le_bytes());
            let extension = RecordBuilder::new(RECORD_IN_USE, 77)
                .resident(ATTR_REPARSE_POINT, &point)
                .finish();
            let mut entry = base();
            merge_into(&mut entry, parse(extension).entry);
            assert!(entry.is_cloud(), "{tag:#x}");
            assert!(!present(&entry).is_cloud(), "{tag:#x}");
        }
        let mut body = vec![0u8; 0x48];
        body[8] = 1;
        let elsewhere = RecordBuilder::new(RECORD_IN_USE, 77)
            .attr(ATTR_REPARSE_POINT, &body)
            .finish();
        let mut entry = base();
        merge_into(&mut entry, parse(elsewhere).entry);
        assert!(entry.is_cloud());
        assert!(!present(&entry).is_cloud());
    }

    fn with_attributes(attributes: u32) -> MftEntry {
        let mut info = vec![0u8; 0x30];
        info[0x20..0x24].copy_from_slice(&attributes.to_le_bytes());
        let rec = RecordBuilder::new(RECORD_IN_USE, 0)
            .resident(ATTR_STANDARD_INFORMATION, &info)
            .file_name(40, "o.bin", 1)
            .finish();
        parse(rec).entry
    }

    #[test]
    fn free_records_are_skipped() {
        let mut raw = RecordBuilder::new(0, 0).finish();
        assert!(apply_fixups(&mut raw, SECTOR));
        assert!(parse_record(&raw).is_none());
    }

    fn entry(dir: bool, names: &[(u64, &str)], logical: u64, allocated: u64) -> MftEntry {
        MftEntry {
            in_use: true,
            is_dir: dir,
            names: names
                .iter()
                .map(|&(parent, name)| MftName {
                    parent,
                    name: name.into(),
                })
                .collect(),
            logical,
            allocated,
            ..MftEntry::default()
        }
    }

    #[test]
    fn tree_from_entries() {
        let mut entries = vec![MftEntry::default(); 40];
        entries[5] = entry(true, &[(5, ".")], 0, 0);
        entries[3] = entry(false, &[(5, "$Volume")], 0, 0); // métafichier : ignoré
        entries[24] = entry(true, &[(5, "Windows")], 0, 0);
        entries[25] = entry(true, &[(24, "System32")], 0, 0);
        entries[26] = entry(false, &[(25, "a.dll")], 1000, 4096);
        // Lien dur : deux noms, compté une fois.
        entries[27] = entry(false, &[(25, "b.dll"), (24, "copie-b.dll")], 5000, 8192);
        entries[28] = entry(false, &[(5, "pagefile.sys")], 1 << 20, 1 << 20);
        let mut junction = entry(true, &[(5, "Documents and Settings")], 0, 0);
        junction.reparse_tag = 0xA000_0003;
        entries[29] = junction;

        let root = PathBuf::from("C:\\");
        let tree = Mutex::new(Tree::new(root.clone(), None));
        build_tree(
            &entries,
            &root,
            &root,
            &[],
            &tree,
            &CancelToken::new(),
            &Progress::new(),
        )
        .expect("arbre");
        let tree = tree.into_inner().expect("verrou");
        let r = tree.root();
        assert_eq!(r.logical, 1000 + 5000 + (1 << 20));
        assert_eq!(r.files, 4 + 1, "a, b, copie-b, pagefile + jonction");
        assert_eq!(r.dirs, 2);
        let names: Vec<String> = tree
            .children(NodeId::ROOT)
            .map(|c| tree.get(c).name().to_string_lossy().into_owned())
            .collect();
        assert!(!names.contains(&"$Volume".to_string()));
        let dups = tree
            .descendants(NodeId::ROOT)
            .filter(|&id| tree.get(id).flags.contains(NodeFlags::HARDLINK_DUP))
            .count();
        assert_eq!(dups, 1);

        // Sous-dossier visé, casse ignorée.
        // `join` : séparateur natif (le test tourne aussi sous Linux).
        let target = PathBuf::from("c:\\").join("WINDOWS").join("system32");
        let sub = Mutex::new(Tree::new(target.clone(), None));
        build_tree(
            &entries,
            &root,
            &target,
            &[],
            &sub,
            &CancelToken::new(),
            &Progress::new(),
        )
        .expect("sous-arbre");
        let sub = sub.into_inner().expect("verrou");
        assert_eq!(sub.root().logical, 6000);
        assert_eq!(sub.root().files, 2);
        let missing = Mutex::new(Tree::new(root.clone(), None));
        assert_eq!(
            build_tree(
                &entries,
                &root,
                Path::new("C:\\absent"),
                &[],
                &missing,
                &CancelToken::new(),
                &Progress::new()
            ),
            Err(MftError::NotFound)
        );

        // Dossier exclu : présent, marqué « ignoré », contenu non compté.
        let excluded = Mutex::new(Tree::new(root.clone(), None));
        let skip = [root.join("Windows").join("System32")];
        build_tree(
            &entries,
            &root,
            &root,
            &skip,
            &excluded,
            &CancelToken::new(),
            &Progress::new(),
        )
        .expect("arbre");
        let excluded = excluded.into_inner().expect("verrou");
        assert_eq!(
            excluded.root().logical,
            5000 + (1 << 20),
            "seul copie-b.dll reste sous Windows"
        );
        let sys = excluded
            .descendants(NodeId::ROOT)
            .find(|&id| excluded.get(id).name() == "System32")
            .expect("System32");
        assert!(excluded.get(sys).flags.contains(NodeFlags::SKIPPED));
    }
}
