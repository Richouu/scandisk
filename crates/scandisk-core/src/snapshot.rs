//! Enregistrement et rechargement d'une analyse (fichier `.scandisk`), pour la rouvrir
//! plus tard ou la comparer à une nouvelle analyse.
//!
//! Format binaire maison, sans dépendance, versionné :
//! - en-tête : `SCANDISK`, version (u16, petit-boutiste), système d'origine (u8) ;
//! - date de l'analyse, nombre d'erreurs ;
//! - depuis la version 2 : poste et session de l'analyse (nom de l'ordinateur,
//!   identifiant, nom complet, compte effectif ; chaîne vide = inconnu) ;
//! - chemin de la racine, données de la racine ;
//! - puis, pour chaque nœud pris **en largeur** depuis la racine : le nombre de ses
//!   enfants, suivi de ces enfants (nom, indicateurs, tailles, date, compteurs).
//!
//! Les entiers sont codés en LEB128 (et zigzag pour les dates) : environ 20 octets par
//! entrée plus le nom. Le parcours en largeur reproduit les lots d'enfants de l'arène :
//! le chargement reconstruit progressivement l'arbre, totaux compris. Seuls les nœuds
//! encore attachés à la racine sont enregistrés.

use std::collections::VecDeque;
use std::ffi::{OsStr, OsString};
use std::io::{self, BufRead, Read, Write};
use std::path::PathBuf;

use crate::machine::Machine;
use crate::model::{Node, NodeFlags, NodeId, Tree};
use crate::text;

const MAGIC: &[u8; 8] = b"SCANDISK";
/// Version du format : à incrémenter à chaque changement incompatible.
/// 2 : poste et session de l'analyse. Les fichiers de version 1 se lisent toujours.
pub const VERSION: u16 = 2;
/// Plus ancienne version encore lue.
const OLDEST_VERSION: u16 = 1;
/// Extension conseillée des fichiers d'analyse.
pub const EXTENSION: &str = "scandisk";
const MAX_NODES: usize = 8_000_000;
const MAX_BYTES: usize = 1024 * 1024 * 1024;
const MAX_NAME: u64 = 64 * 1024;

/// Informations jointes à une analyse enregistrée.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SnapshotMeta {
    /// Date de l'analyse, secondes Unix.
    pub scanned_at: i64,
    /// Erreurs d'accès rencontrées pendant l'analyse.
    pub errors: u64,
    /// Poste et session de l'analyse (inconnus pour un fichier de version 1).
    pub machine: Machine,
}

/// Échec du chargement d'une analyse.
#[derive(Debug, thiserror::Error)]
pub enum SnapshotError {
    #[error("{}{}{source}", text::SNAP_ERR_IO.get(), text::COLON.get())]
    Io {
        #[from]
        source: io::Error,
    },
    #[error("{}", text::SNAP_ERR_NOT_SCANDISK.get())]
    NotASnapshot,
    #[error("{} ({found})", text::SNAP_ERR_VERSION.get())]
    Version { found: u16 },
    #[error("{}{}{reason}", text::SNAP_ERR_CORRUPT.get(), text::COLON.get())]
    Corrupt { reason: &'static str },
    #[error("{}", text::SNAP_ERR_LIMIT.get())]
    Limit,
    #[error("{}", text::SNAP_ERR_MEMORY.get())]
    Allocation(#[from] std::collections::TryReserveError),
}

// --- Écriture ---------------------------------------------------------------------------

fn write_varint(w: &mut impl Write, mut value: u64) -> io::Result<()> {
    let mut buf = [0u8; 10];
    let mut len = 0;
    loop {
        let byte = (value & 0x7f) as u8;
        value >>= 7;
        if value == 0 {
            buf[len] = byte;
            len += 1;
            break;
        }
        buf[len] = byte | 0x80;
        len += 1;
    }
    w.write_all(&buf[..len])
}

fn zigzag(value: i64) -> u64 {
    ((value << 1) ^ (value >> 63)) as u64
}

fn write_bytes(w: &mut impl Write, bytes: &[u8]) -> io::Result<()> {
    write_varint(w, bytes.len() as u64)?;
    w.write_all(bytes)
}

/// Données d'un nœud (hors nom et liens).
fn write_node_data(w: &mut impl Write, node: &Node) -> io::Result<()> {
    w.write_all(&[node.flags.bits()])?;
    write_varint(w, node.logical)?;
    write_varint(w, node.allocated)?;
    write_varint(w, zigzag(node.modified))?;
    write_varint(w, u64::from(node.files))?;
    write_varint(w, u64::from(node.dirs))
}

/// Enregistre l'arbre (partie attachée à la racine) et ses informations.
pub fn save(tree: &Tree, meta: &SnapshotMeta, mut w: impl Write) -> io::Result<()> {
    w.write_all(MAGIC)?;
    w.write_all(&VERSION.to_le_bytes())?;
    w.write_all(&[u8::from(cfg!(windows))])?;
    write_varint(&mut w, zigzag(meta.scanned_at))?;
    write_varint(&mut w, meta.errors)?;
    let machine = &meta.machine;
    for field in [
        &machine.computer,
        &machine.user,
        &machine.full_name,
        &machine.run_as,
    ] {
        write_bytes(&mut w, field.as_deref().unwrap_or_default().as_bytes())?;
    }
    write_bytes(&mut w, tree.root_path().as_os_str().as_encoded_bytes())?;
    write_node_data(&mut w, tree.root())?;
    let mut queue = VecDeque::from([NodeId::ROOT]);
    while let Some(id) = queue.pop_front() {
        let children: Vec<NodeId> = tree.children(id).collect();
        write_varint(&mut w, children.len() as u64)?;
        for child in children {
            let node = tree.get(child);
            write_bytes(&mut w, node.name().as_encoded_bytes())?;
            write_node_data(&mut w, node)?;
            queue.push_back(child);
        }
    }
    w.write_all(b"END")?;
    w.flush()
}

// --- Lecture ----------------------------------------------------------------------------

fn read_u8(r: &mut impl Read) -> Result<u8, SnapshotError> {
    let mut b = [0u8; 1];
    r.read_exact(&mut b)?;
    Ok(b[0])
}

fn read_varint(r: &mut impl Read) -> Result<u64, SnapshotError> {
    let mut value = 0u64;
    for shift in (0..64).step_by(7) {
        let byte = read_u8(r)?;
        value |= u64::from(byte & 0x7f) << shift;
        if byte & 0x80 == 0 {
            return Ok(value);
        }
    }
    Err(SnapshotError::Corrupt {
        reason: text::SNAP_ERR_VARINT.get(),
    })
}

fn read_u32(r: &mut impl Read) -> Result<u32, SnapshotError> {
    u32::try_from(read_varint(r)?).map_err(|_| SnapshotError::Corrupt {
        reason: text::SNAP_ERR_COUNTER.get(),
    })
}

fn unzigzag(value: u64) -> i64 {
    ((value >> 1) as i64) ^ -((value & 1) as i64)
}

/// Nom enregistré → `OsString`. Même système : octets exacts ; sinon conversion UTF-8
/// (avec remplacement des octets invalides).
fn os_string(bytes: Vec<u8>) -> OsString {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStringExt;
        OsString::from_vec(bytes)
    }
    #[cfg(not(unix))]
    {
        match String::from_utf8(bytes) {
            Ok(s) => OsString::from(s),
            Err(e) => OsString::from(String::from_utf8_lossy(e.as_bytes()).into_owned()),
        }
    }
}

fn read_bytes(
    r: &mut impl Read,
    bytes_left: &mut usize,
    is_root: bool,
) -> Result<Vec<u8>, SnapshotError> {
    let len = read_varint(r)?;
    if len > MAX_NAME {
        return Err(SnapshotError::Corrupt {
            reason: text::SNAP_ERR_NAME.get(),
        });
    }
    let len = len as usize;
    let name_bytes = len * if cfg!(windows) { 3 } else { 1 };
    let name_copies = if is_root { 2 } else { 1 };
    *bytes_left = bytes_left
        .checked_sub(2 * std::mem::size_of::<Node>() + name_copies * name_bytes)
        .ok_or(SnapshotError::Limit)?;
    let mut bytes = Vec::new();
    bytes.try_reserve_exact(len)?;
    bytes.resize(len, 0);
    r.read_exact(&mut bytes)?;
    Ok(bytes)
}

fn read_node_data(r: &mut impl Read, node: &mut Node) -> Result<(), SnapshotError> {
    node.flags = NodeFlags::from_bits(read_u8(r)?);
    node.logical = read_varint(r)?;
    node.allocated = read_varint(r)?;
    node.modified = unzigzag(read_varint(r)?);
    node.files = read_u32(r)?;
    node.dirs = read_u32(r)?;
    Ok(())
}

/// Recharge une analyse enregistrée par [`save`].
pub fn load(r: impl BufRead) -> Result<(Tree, SnapshotMeta), SnapshotError> {
    load_with_limits(r, MAX_NODES, MAX_BYTES)
}

fn load_with_limits(
    mut r: impl BufRead,
    max_nodes: usize,
    mut bytes_left: usize,
) -> Result<(Tree, SnapshotMeta), SnapshotError> {
    let mut magic = [0u8; 8];
    if r.read_exact(&mut magic).is_err() || &magic != MAGIC {
        return Err(SnapshotError::NotASnapshot);
    }
    let mut version = [0u8; 2];
    r.read_exact(&mut version)?;
    let version = u16::from_le_bytes(version);
    if !(OLDEST_VERSION..=VERSION).contains(&version) {
        return Err(SnapshotError::Version { found: version });
    }
    let _origin = read_u8(&mut r)?;
    let mut meta = SnapshotMeta {
        scanned_at: unzigzag(read_varint(&mut r)?),
        errors: read_varint(&mut r)?,
        machine: Machine::default(),
    };
    if version >= 2 {
        let mut field = || -> Result<Option<String>, SnapshotError> {
            let bytes = read_bytes(&mut r, &mut bytes_left, false)?;
            Ok(Some(String::from_utf8_lossy(&bytes).into_owned()).filter(|s| !s.is_empty()))
        };
        meta.machine = Machine {
            computer: field()?,
            user: field()?,
            full_name: field()?,
            run_as: field()?,
        };
    }
    if max_nodes == 0 {
        return Err(SnapshotError::Limit);
    }
    let root_path = PathBuf::from(os_string(read_bytes(&mut r, &mut bytes_left, true)?));
    let mut tree = Tree::new(root_path, None);
    let mut root = Node::new(OsStr::new("").into(), NodeFlags::DIR);
    read_node_data(&mut r, &mut root)?;
    tree.set_root_data(&root);

    let mut index = 0;
    while index < tree.len() {
        let id = NodeId::ROOT.offset(index);
        index += 1;
        let count = read_varint(&mut r)?;
        if count > (max_nodes - tree.len()) as u64 {
            return Err(SnapshotError::Limit);
        }
        let mut previous = None;
        for _ in 0..count {
            let name = os_string(read_bytes(&mut r, &mut bytes_left, false)?).into_boxed_os_str();
            let mut node = Node::new(name, NodeFlags::empty());
            read_node_data(&mut r, &mut node)?;
            previous = Some(tree.try_append_child(id, previous, node)?);
        }
    }
    let mut end = [0u8; 3];
    r.read_exact(&mut end)?;
    if &end != b"END" {
        return Err(SnapshotError::Corrupt {
            reason: text::SNAP_ERR_END.get(),
        });
    }
    Ok((tree, meta))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn varints_round_trip() {
        for value in [0, 1, 127, 128, 300, u64::from(u32::MAX), u64::MAX] {
            let mut buf = Vec::new();
            write_varint(&mut buf, value).unwrap();
            assert_eq!(read_varint(&mut buf.as_slice()).unwrap(), value);
        }
        for value in [0, -1, 1, i64::MIN, i64::MAX, 1_700_000_000] {
            assert_eq!(unzigzag(zigzag(value)), value);
        }
    }

    #[test]
    fn rejects_total_node_or_name_budget_exceeded() {
        let mut tree = Tree::new(PathBuf::from("/r"), None);
        let children = tree
            .push_children(
                NodeId::ROOT,
                ["a", "b"]
                    .into_iter()
                    .map(|name| Node::new(OsStr::new(name).into(), NodeFlags::DIR))
                    .collect(),
            )
            .unwrap();
        for parent in [children, children.offset(1)] {
            tree.push_children(
                parent,
                vec![Node::new(
                    OsStr::new(&"x".repeat(4096)).into(),
                    NodeFlags::empty(),
                )],
            )
            .unwrap();
        }
        let mut bytes = Vec::new();
        save(&tree, &SnapshotMeta::default(), &mut bytes).unwrap();
        let name_budget = if cfg!(windows) { 21_000 } else { 7_000 };
        for (nodes, bytes_budget) in [(4, usize::MAX), (5, name_budget)] {
            let Err(error) = load_with_limits(bytes.as_slice(), nodes, bytes_budget) else {
                panic!("une limite globale dépassée doit refuser le fichier");
            };
            assert!(error.to_string().contains("limite"));
        }
        assert_eq!(load(bytes.as_slice()).unwrap().0.len(), 5);
    }

    #[test]
    fn truncated_children_do_not_fit_the_declared_count() {
        let tree = Tree::new(PathBuf::from("/r"), None);
        let mut bytes = Vec::new();
        save(&tree, &SnapshotMeta::default(), &mut bytes).unwrap();
        bytes.truncate(bytes.len() - 4);
        write_varint(&mut bytes, (MAX_NODES - 1) as u64).unwrap();
        assert!(matches!(
            load(bytes.as_slice()),
            Err(SnapshotError::Io { source }) if source.kind() == io::ErrorKind::UnexpectedEof
        ));
    }

    #[test]
    fn machine_round_trips_and_version_1_files_still_load() {
        let tree = Tree::new(PathBuf::from("/r"), None);
        let meta = SnapshotMeta {
            scanned_at: 1_700_000_000,
            errors: 4,
            machine: Machine {
                computer: Some("PC-COMPTA".into()),
                user: Some("jdupont".into()),
                full_name: Some("Jean Dupont é".into()),
                run_as: Some("root".into()),
            },
        };
        let mut bytes = Vec::new();
        save(&tree, &meta, &mut bytes).unwrap();
        assert_eq!(load(bytes.as_slice()).unwrap().1, meta);

        // Fichier de version 1 : même contenu, sans le bloc du poste (4 chaînes vides
        // juste après la date et le nombre d'erreurs, codés ici sur un octet chacun).
        let mut v1 = Vec::new();
        save(&tree, &SnapshotMeta::default(), &mut v1).unwrap();
        assert_eq!(&v1[13..17], &[0, 0, 0, 0]);
        v1.drain(13..17);
        v1[8..10].copy_from_slice(&1u16.to_le_bytes());
        let (loaded, old) = load(v1.as_slice()).unwrap();
        assert_eq!(loaded.root_path(), tree.root_path());
        assert_eq!(old.machine, Machine::default());
        assert_eq!(old.machine.computer_label(), "inconnu");
    }

    #[test]
    fn rejects_foreign_or_corrupt_files() {
        assert!(matches!(
            load(&b"PAS UN FICHIER"[..]),
            Err(SnapshotError::NotASnapshot)
        ));
        let mut wrong = MAGIC.to_vec();
        wrong.extend_from_slice(&99u16.to_le_bytes());
        assert!(matches!(
            load(wrong.as_slice()),
            Err(SnapshotError::Version { found: 99 })
        ));
        let tree = Tree::new(PathBuf::from("/r"), None);
        let mut buf = Vec::new();
        save(&tree, &SnapshotMeta::default(), &mut buf).unwrap();
        buf.truncate(buf.len() - 2);
        assert!(load(buf.as_slice()).is_err(), "fichier tronqué");
    }
}
