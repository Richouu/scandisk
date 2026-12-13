//! Export d'un arbre scanné en JSON (imbriqué) ou CSV (une ligne par élément).
//!
//! Les deux formats sont écrits en flux, sans construire de copie de l'arbre en mémoire.
//! Les enfants sont triés par taille logique décroissante. `max_depth` limite la
//! profondeur exportée (0 = racine seule, `None` = tout l'arbre).

use std::io::Write;

use serde::Serialize;
use serde::ser::{SerializeMap, SerializeSeq, Serializer};

use crate::analysis::{SizeKind, sorted_children};
use crate::machine::Machine;
use crate::model::{NodeFlags, NodeId, Tree};
use crate::text;

/// Version du format JSON produit (à incrémenter en cas de changement incompatible).
pub const JSON_FORMAT_VERSION: u32 = 1;

/// Identifiants stables (non traduits) des indicateurs dans le JSON.
const FLAG_IDS: &[(NodeFlags, &str)] = &[
    (NodeFlags::DIR, "dir"),
    (NodeFlags::LINK, "link"),
    (NodeFlags::ERROR, "error"),
    (NodeFlags::MOUNT_POINT, "mount_point"),
    (NodeFlags::HARDLINK_DUP, "hardlink_dup"),
    (NodeFlags::CLOUD, "cloud"),
    (NodeFlags::SKIPPED, "skipped"),
];

/// Libellés affichés (CSV, CLI) des indicateurs autres que « dossier ».
pub fn flag_labels(flags: NodeFlags) -> Vec<&'static str> {
    [
        (NodeFlags::LINK, text::FLAG_LINK.get()),
        (NodeFlags::ERROR, text::FLAG_ERROR.get()),
        (NodeFlags::MOUNT_POINT, text::FLAG_MOUNT_POINT.get()),
        (NodeFlags::HARDLINK_DUP, text::FLAG_HARDLINK_DUP.get()),
        (NodeFlags::CLOUD, text::FLAG_CLOUD.get()),
        (NodeFlags::SKIPPED, text::FLAG_SKIPPED.get()),
    ]
    .into_iter()
    .filter(|(f, _)| flags.contains(*f))
    .map(|(_, label)| label)
    .collect()
}

/// Informations globales jointes à l'export.
#[derive(Debug, Clone, Default)]
pub struct ExportMeta {
    pub errors: u64,
    pub cancelled: bool,
    /// Date du scan, secondes Unix.
    pub scanned_at: i64,
    /// Poste et session de l'analyse.
    pub machine: Machine,
}

/// Écrit l'arbre en JSON : `{ "format", "root", "scanned_at", "machine", "errors",
/// "cancelled", "tree": {...} }`. `machine` : `computer`, `user`, `full_name` et `run_as`,
/// `null` si inconnus.
pub fn write_json<W: Write>(
    tree: &Tree,
    meta: ExportMeta,
    max_depth: Option<usize>,
    writer: W,
) -> serde_json::Result<()> {
    let mut ser = serde_json::Serializer::pretty(writer);
    let mut map = ser.serialize_map(Some(7))?;
    map.serialize_entry("format", &JSON_FORMAT_VERSION)?;
    map.serialize_entry("root", &tree.root_path().to_string_lossy())?;
    map.serialize_entry("scanned_at", &meta.scanned_at)?;
    map.serialize_entry("machine", &meta.machine)?;
    map.serialize_entry("errors", &meta.errors)?;
    map.serialize_entry("cancelled", &meta.cancelled)?;
    map.serialize_entry(
        "tree",
        &JsonNode {
            tree,
            id: NodeId::ROOT,
            depth_left: max_depth,
        },
    )?;
    SerializeMap::end(map)
}

/// Vue sérialisable d'un nœud et de ses descendants (jusqu'à `depth_left`).
struct JsonNode<'a> {
    tree: &'a Tree,
    id: NodeId,
    depth_left: Option<usize>,
}

impl Serialize for JsonNode<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let node = self.tree.get(self.id);
        let mut map = serializer.serialize_map(None)?;
        map.serialize_entry("name", &node.name().to_string_lossy())?;
        map.serialize_entry("logical", &node.logical)?;
        map.serialize_entry("allocated", &node.allocated)?;
        if node.is_dir() {
            map.serialize_entry("files", &node.files)?;
            map.serialize_entry("dirs", &node.dirs)?;
        }
        map.serialize_entry("modified", &node.modified_secs())?;
        let flags: Vec<&str> = FLAG_IDS
            .iter()
            .filter(|(f, _)| node.flags.contains(*f))
            .map(|(_, id)| *id)
            .collect();
        map.serialize_entry("flags", &flags)?;
        let has_children = self.tree.children(self.id).next().is_some();
        if has_children && self.depth_left != Some(0) {
            map.serialize_entry(
                "children",
                &JsonChildren {
                    tree: self.tree,
                    id: self.id,
                    depth_left: self.depth_left.map(|d| d - 1),
                },
            )?;
        }
        map.end()
    }
}

struct JsonChildren<'a> {
    tree: &'a Tree,
    id: NodeId,
    depth_left: Option<usize>,
}

impl Serialize for JsonChildren<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let children = sorted_children(self.tree, self.id, SizeKind::Logical);
        let mut seq = serializer.serialize_seq(Some(children.len()))?;
        for id in children {
            seq.serialize_element(&JsonNode {
                tree: self.tree,
                id,
                depth_left: self.depth_left,
            })?;
        }
        seq.end()
    }
}

/// Écrit l'arbre en CSV, avec le séparateur qu'Excel attend dans la langue de
/// l'interface : « ; » en français, « , » en anglais.
/// Parcours en profondeur, enfants triés par taille décroissante. Chaque ligne se termine
/// par l'ordinateur et la session de l'analyse : des CSV de plusieurs postes mis bout à
/// bout restent attribuables.
pub fn write_csv<W: Write>(
    tree: &Tree,
    machine: &Machine,
    max_depth: Option<usize>,
    writer: W,
) -> csv::Result<()> {
    let mut out = csv::WriterBuilder::new()
        .delimiter(text::CSV_SEPARATOR.get().as_bytes()[0])
        .from_writer(writer);
    out.write_record(text::CSV_HEADERS.get())?;
    let origin = [
        machine.computer_label().to_string(),
        machine.session_label(),
    ];
    // Pile explicite : (nœud, profondeur). Les enfants sont empilés à l'envers pour
    // ressortir dans l'ordre décroissant.
    let mut stack = vec![(NodeId::ROOT, 0usize)];
    while let Some((id, depth)) = stack.pop() {
        write_csv_row(&mut out, tree, id, depth, &origin)?;
        if max_depth.is_none_or(|max| depth < max) {
            let children = sorted_children(tree, id, SizeKind::Logical);
            stack.extend(children.into_iter().rev().map(|c| (c, depth + 1)));
        }
    }
    out.flush()?;
    Ok(())
}

fn write_csv_row<W: Write>(
    out: &mut csv::Writer<W>,
    tree: &Tree,
    id: NodeId,
    depth: usize,
    origin: &[String; 2],
) -> csv::Result<()> {
    let node = tree.get(id);
    let kind = if node.flags.contains(NodeFlags::LINK) {
        text::KIND_LINK.get()
    } else if node.is_dir() {
        text::KIND_DIR.get()
    } else {
        text::KIND_FILE.get()
    };
    let modified = node
        .modified_secs()
        .and_then(|secs| chrono::DateTime::from_timestamp(secs, 0))
        .map(|utc| {
            utc.with_timezone(&chrono::Local)
                .format("%Y-%m-%d %H:%M:%S")
                .to_string()
        })
        .unwrap_or_default();
    out.write_record([
        tree.path(id).to_string_lossy().as_ref(),
        kind,
        &depth.to_string(),
        &node.logical.to_string(),
        &node.allocated.to_string(),
        &node.files.to_string(),
        &node.dirs.to_string(),
        &modified,
        &flag_labels(node.flags).join(", "),
        &origin[0],
        &origin[1],
    ])
}
