//! Moteur de ScanDisk : scan parallèle d'une arborescence, modèle d'arbre en arène,
//! agrégation des tailles logiques et allouées, requêtes et export.
//!
//! Aucune dépendance graphique : utilisable par l'interface egui comme par le CLI.

pub mod analysis;
pub mod categories;
pub mod chart;
pub mod cleanup;
pub mod compare;
pub mod copy_check;
pub mod copy_estimate;
pub mod copy_issues;
pub mod duplicates;
pub mod export;
pub mod filter;
pub mod handle;
pub mod health;
pub mod lang;
pub mod leftovers;
pub mod machine;
pub mod mft;
pub mod model;
mod nfd;
pub mod pdf;
pub mod pdf_report;
pub mod platform;
pub mod programs;
pub mod progress;
pub mod report;
pub mod scan;
pub mod sides;
pub mod snapshot;
pub mod system_items;
pub mod text;
pub mod treemap;
pub mod uninstall;
pub mod units;

pub use analysis::SizeKind;
pub use handle::{ScanEvent, ScanHandle, ScanSummary, spawn_scan};
pub use machine::Machine;
pub use model::{Node, NodeFlags, NodeId, Tree};
pub use progress::{CancelToken, Progress, ProgressSnapshot};
pub use scan::{ScanError, ScanOptions, ScanOutcome, scan};
pub use units::{UnitSystem, format_size};
