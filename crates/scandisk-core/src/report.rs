//! Rapport HTML autonome : un seul fichier, styles intégrés, sans JavaScript ni
//! ressource externe, lisible dans n'importe quel navigateur et imprimable. Destiné à
//! être remis à un client après une intervention.

use std::io::{self, Write};

use crate::analysis::{SizeKind, error_nodes, largest_files, sorted_children};
use crate::categories::type_stats;
use crate::cleanup;
use crate::duplicates::DuplicateReport;
use crate::filter::{AgeBucket, age_stats, now_secs};
use crate::machine::Machine;
use crate::model::{NodeId, Tree};
use crate::platform::Space;
use crate::sides::Side;
use crate::text::{self, COLON};
use crate::units::{UnitSystem, format_count, format_percent, format_size};

/// Nombre de lignes de chaque section.
const TOP_FOLDERS: usize = 25;
const SUBFOLDERS: usize = 5;
const TOP_FILES: usize = 30;
const TOP_DUPLICATES: usize = 20;
const MAX_ERRORS: usize = 50;

/// Contenu de la section des dossiers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Listing {
    /// Arborescence complète (tous les sous-dossiers, à toutes les profondeurs) au lieu
    /// des seuls dossiers les plus volumineux.
    pub full: bool,
    /// Avec l'arborescence complète : lister aussi les fichiers.
    pub files: bool,
    /// Avec l'arborescence complète : nombre de niveaux sous le dossier exporté
    /// (`Some(1)` : ses seuls sous-dossiers directs ; `None` : tous).
    pub levels: Option<usize>,
}

impl Listing {
    /// Profondeur maximale pour les exports CSV et JSON (racine = 0), `None` : tout.
    pub fn max_depth(self) -> Option<usize> {
        if self.full { self.levels } else { None }
    }

    /// Phrase d'explication sous le titre de l'arborescence.
    pub fn note(self) -> String {
        let what = if self.files {
            text::REPORT_TREE_WHAT_FILES.get()
        } else {
            text::REPORT_TREE_WHAT_DIRS.get()
        };
        let levels = match self.levels {
            None => text::REPORT_TREE_ALL_LEVELS.get().to_string(),
            Some(1) => text::REPORT_TREE_ONE_LEVEL.get().to_string(),
            Some(n) => format!(
                "{} {n} {}",
                text::REPORT_TREE_ON.get(),
                text::REPORT_TREE_LEVELS.get()
            ),
        };
        format!("{what} {levels}, {}", text::REPORT_TREE_SORTED.get())
    }
}

/// Données du rapport.
pub struct ReportInput<'a> {
    pub tree: &'a Tree,
    /// Date de l'analyse, secondes Unix.
    pub scanned_at: i64,
    /// Poste et session de l'analyse (ceux d'origine pour une analyse rouverte).
    pub machine: Machine,
    /// Client à qui le rapport est remis (facultatif), nommé en tête du rapport.
    pub client: Option<&'a str>,
    pub errors: u64,
    pub units: UnitSystem,
    pub kind: SizeKind,
    /// Occupation du volume analysé, si connue.
    pub volume: Option<Space>,
    /// Résultat d'une recherche de doublons, si elle a été faite.
    pub duplicates: Option<&'a DuplicateReport>,
    pub listing: Listing,
}

/// Lignes de la section des dossiers, dans l'ordre d'affichage, avec leur profondeur
/// (1 pour les enfants directs de la racine).
///
/// - Arborescence complète : parcours en profondeur, frères triés par taille
///   décroissante ; fichiers inclus seulement si `listing.files`.
/// - Sinon : les plus gros éléments de la racine, et les plus gros sous-éléments des
///   premiers d'entre eux.
pub fn listing_rows(tree: &Tree, kind: SizeKind, listing: Listing) -> Vec<(NodeId, usize)> {
    let mut rows = Vec::new();
    if !listing.full {
        for (rank, id) in sorted_children(tree, NodeId::ROOT, kind)
            .into_iter()
            .take(TOP_FOLDERS)
            .enumerate()
        {
            rows.push((id, 1));
            if rank < SUBFOLDERS && tree.get(id).is_dir() {
                rows.extend(
                    sorted_children(tree, id, kind)
                        .into_iter()
                        .take(SUBFOLDERS)
                        .map(|sub| (sub, 2)),
                );
            }
        }
        return rows;
    }
    let mut stack: Vec<(NodeId, usize)> = Vec::new();
    let push_children = |stack: &mut Vec<(NodeId, usize)>, id: NodeId, depth: usize| {
        let children: Vec<NodeId> = sorted_children(tree, id, kind)
            .into_iter()
            .filter(|&c| listing.files || tree.get(c).is_dir())
            .collect();
        stack.extend(children.into_iter().rev().map(|c| (c, depth)));
    };
    let deeper = |depth: usize| listing.levels.is_none_or(|max| depth < max);
    push_children(&mut stack, NodeId::ROOT, 1);
    while let Some((id, depth)) = stack.pop() {
        rows.push((id, depth));
        if tree.get(id).is_dir() && deeper(depth) {
            push_children(&mut stack, id, depth + 1);
        }
    }
    rows
}

/// Échappe un texte pour l'insérer dans du HTML.
pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

pub(crate) fn duplicates_to_sort(
    input: &ReportInput<'_>,
) -> Vec<(&'static str, String, &'static str)> {
    let Some(dups) = input.duplicates else {
        return Vec::new();
    };
    let row = |side| {
        let (groups, extra) = dups.total(side);
        let (label, how) = match side {
            Side::Personal => (
                &text::REPORT_RECO_DUP_PERSONAL,
                &text::REPORT_RECO_DUPLICATES,
            ),
            Side::Programs => (&text::REPORT_RECO_DUP_PROGRAMS, &text::REPORT_RECO_PROGRAMS),
        };
        let size = dups.space(format_size(extra, input.units));
        (groups > 0).then(|| (label.get(), size, how.get()))
    };
    Side::ALL.into_iter().filter_map(row).collect()
}

pub(crate) fn local_date(secs: i64) -> String {
    chrono::DateTime::from_timestamp(secs, 0)
        .map(|utc| {
            utc.with_timezone(&chrono::Local)
                .format(text::REPORT_DATE_FORMAT.get())
                .to_string()
        })
        .unwrap_or_default()
}

const STYLE: &str = r#"
:root { --accent: #2ab7a9; --ink: #1c2127; --weak: #5a6570; --line: #e3e7ec; --bg: #f6f7f9; }
* { box-sizing: border-box; }
body { margin: 0; background: var(--bg); color: var(--ink);
  font: 15px/1.45 "Segoe UI", system-ui, -apple-system, "Noto Sans", sans-serif; }
main { max-width: 1040px; margin: 0 auto; padding: 32px 24px 48px; }
header { border-bottom: 3px solid var(--accent); padding-bottom: 14px; margin-bottom: 24px; }
h1 { font-size: 26px; margin: 0 0 4px; }
h2 { font-size: 19px; margin: 32px 0 10px; }
.path { font-size: 17px; font-weight: 600; word-break: break-all; }
.weak { color: var(--weak); }
.machine { margin-top: 4px; word-break: break-all; }
.cards { display: flex; flex-wrap: wrap; gap: 10px; }
.card { background: #fff; border: 1px solid var(--line); border-radius: 10px; padding: 10px 16px; min-width: 150px; }
.card b { display: block; font-size: 22px; }
.card span { color: var(--weak); font-size: 13px; }
.card.alert b { color: #c0392b; }
table { width: 100%; border-collapse: collapse; background: #fff; border: 1px solid var(--line); border-radius: 10px; overflow: hidden; }
th, td { padding: 6px 10px; text-align: left; vertical-align: middle; }
th { background: #eef1f4; font-size: 13px; color: var(--weak); font-weight: 600; }
tr + tr td { border-top: 1px solid var(--line); }
td.num { text-align: right; white-space: nowrap; font-variant-numeric: tabular-nums; }
td.name { word-break: break-all; }
td.sub { padding-left: 30px; color: var(--weak); }
td.file { color: var(--weak); }
table.tree td { padding-top: 2px; padding-bottom: 2px; font-size: 13px; }
.bar { width: 140px; }
.bar div { height: 8px; border-radius: 4px; background: #e3e7ec; }
.bar div i { display: block; height: 8px; border-radius: 4px; background: var(--accent); }
.dot { display: inline-block; width: 10px; height: 10px; border-radius: 3px; margin-right: 8px; vertical-align: -1px; }
.volume { height: 14px; border-radius: 7px; background: #e3e7ec; overflow: hidden; max-width: 520px; margin: 6px 0; }
.volume i { display: block; height: 14px; }
ul.paths { margin: 4px 0 0; padding-left: 20px; font-size: 13px; word-break: break-all; }
footer { margin-top: 40px; color: var(--weak); font-size: 12px; }
@media print { body { background: #fff; } main { padding: 0; } table, .card { break-inside: avoid; } }
"#;

/// Couleur d'une tranche d'âge (même nuancier que l'interface).
pub(crate) fn age_rgb(bucket: AgeBucket) -> &'static str {
    match bucket {
        AgeBucket::LessThanMonth => "#2ab7a9",
        AgeBucket::OneToSixMonths => "#2f86e0",
        AgeBucket::SixToTwelveMonths => "#8a6ce8",
        AgeBucket::OneToThreeYears => "#f09a2a",
        AgeBucket::MoreThanThreeYears => "#e04b3c",
        AgeBucket::Unknown => "#9aa3ad",
    }
}

fn bar(part: u64, whole: u64, color: &str) -> String {
    let pct = if whole == 0 {
        0.0
    } else {
        (part as f64 * 100.0 / whole as f64).clamp(0.0, 100.0)
    };
    format!(r#"<td class="bar"><div><i style="width:{pct:.1}%;background:{color}"></i></div></td>"#)
}

/// Écrit le rapport HTML complet.
pub fn write_html(input: &ReportInput<'_>, mut w: impl Write) -> io::Result<()> {
    let tree = input.tree;
    let root = tree.root();
    let size = |bytes: u64| escape(&format_size(bytes, input.units));
    let path = escape(&tree.root_path().to_string_lossy());

    writeln!(
        w,
        "<!doctype html>\n<html lang=\"{}\">\n<head>\n<meta charset=\"utf-8\">",
        crate::lang::current().code()
    )?;
    writeln!(
        w,
        "<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">"
    )?;
    let title_computer: String = [input.client, input.machine.computer.as_deref()]
        .into_iter()
        .flatten()
        .map(|c| format!(" — {}", escape(c)))
        .collect();
    writeln!(
        w,
        "<title>{}{title_computer} — {path}</title>",
        text::REPORT_TITLE.get()
    )?;
    writeln!(w, "<style>{STYLE}</style>\n</head>\n<body>\n<main>")?;

    // En-tête et résumé.
    writeln!(w, "<header><h1>{}</h1>", text::REPORT_TITLE.get())?;
    writeln!(w, "<div class=\"path\">{path}</div>")?;
    writeln!(
        w,
        "<div class=\"weak\">{} {}</div>",
        text::REPORT_SCANNED_ON.get(),
        escape(&local_date(input.scanned_at))
    )?;
    if let Some(client) = input.client {
        writeln!(
            w,
            "<div class=\"machine\">{}{COLON}<b>{}</b></div>",
            text::REPORT_CLIENT.get(),
            escape(client)
        )?;
    }
    writeln!(
        w,
        "<div class=\"machine\">{}{COLON}<b>{}</b> · {}{COLON}<b>{}</b></div></header>",
        text::MACHINE_COMPUTER.get(),
        escape(input.machine.computer_label()),
        text::MACHINE_SESSION.get(),
        escape(&input.machine.session_label())
    )?;
    writeln!(w, "<div class=\"cards\">")?;
    let card = |w: &mut dyn Write, value: String, label: &str, alert: bool| -> io::Result<()> {
        let class = if alert { "card alert" } else { "card" };
        writeln!(
            w,
            "<div class=\"{class}\"><b>{value}</b><span>{label}</span></div>"
        )
    };
    card(&mut w, size(root.logical), text::GUI_SUM_SIZE.get(), false)?;
    card(
        &mut w,
        size(root.allocated),
        text::GUI_SUM_ALLOCATED.get(),
        false,
    )?;
    card(
        &mut w,
        format_count(u64::from(root.files)),
        text::GUI_SUM_FILES.get(),
        false,
    )?;
    card(
        &mut w,
        format_count(u64::from(root.dirs)),
        text::GUI_SUM_DIRS.get(),
        false,
    )?;
    card(
        &mut w,
        input.errors.to_string(),
        text::GUI_SUM_ERRORS.get(),
        input.errors > 0,
    )?;
    if let Some(dups) = input.duplicates {
        card(
            &mut w,
            dups.space(size(dups.total(Side::Personal).1)),
            text::REPORT_DUP_PERSONAL.get(),
            false,
        )?;
    }
    writeln!(w, "</div>")?;

    // Recommandations chiffrées (D3) : ce qui peut partir, et les doublons.
    let found = cleanup::find(tree);
    let duplicates = duplicates_to_sort(input);
    if !found.is_empty() || !duplicates.is_empty() {
        writeln!(w, "<h2>{}</h2>", text::REPORT_RECO.get())?;
        if !found.is_empty() {
            writeln!(
                w,
                "<p><b>{}</b></p>",
                escape(&cleanup::headline(&found, input.units))
            )?;
        }
        writeln!(
            w,
            "<table><tr><th>{}</th><th class=\"num\">{}</th><th>{}</th></tr>",
            text::REPORT_RECO_WHAT.get(),
            text::GUI_COL_SIZE.get(),
            text::REPORT_RECO_HOW.get()
        )?;
        for entry in &found {
            writeln!(
                w,
                "<tr><td>{}</td><td class=\"num\">{}</td><td>{}</td></tr>",
                escape(entry.category.label()),
                size(entry.allocated),
                escape(entry.category.action())
            )?;
        }
        for (label, size, how) in duplicates {
            writeln!(
                w,
                "<tr><td>{label}</td><td class=\"num\">{size}</td><td>{how}</td></tr>"
            )?;
        }
        writeln!(w, "</table>")?;
    }

    if let Some(space) = input.volume.filter(|s| s.total > 0) {
        let used = space.total.saturating_sub(space.free);
        let fraction = used as f64 / space.total as f64;
        let color = if fraction >= 0.9 {
            "#e04b3c"
        } else if fraction >= 0.75 {
            "#f09a2a"
        } else {
            "#2ab7a9"
        };
        writeln!(w, "<h2>{}</h2>", text::REPORT_VOLUME.get())?;
        writeln!(
            w,
            "<div class=\"volume\"><i style=\"width:{:.1}%;background:{color}\"></i></div>",
            fraction * 100.0
        )?;
        writeln!(
            w,
            "<div>{} {} {} ({} {})</div>",
            size(used),
            text::REPORT_USED_OF.get(),
            size(space.total),
            size(space.free),
            text::REPORT_FREE.get()
        )?;
    }

    // Dossiers principaux, ou arborescence complète.
    let whole = input.kind.of(root);
    if input.listing.full {
        write_full_tree(&mut w, input)?;
    } else {
        writeln!(w, "<h2>{}</h2>", text::REPORT_FOLDERS.get())?;
        writeln!(
            w,
            "<table><tr><th>{}</th><th class=\"num\">{}</th><th class=\"num\">{}</th><th></th><th class=\"num\">%</th><th class=\"num\">{}</th></tr>",
            text::GUI_COL_NAME.get(),
            text::GUI_COL_SIZE.get(),
            text::GUI_COL_ALLOCATED.get(),
            text::GUI_COL_FILES.get()
        )?;
        for (id, depth) in listing_rows(tree, input.kind, input.listing) {
            write_folder_row(&mut w, input, id, whole, depth > 1)?;
        }
        writeln!(w, "</table>")?;
    }

    // Types de fichiers.
    let stats = type_stats(tree, NodeId::ROOT, input.kind);
    let total = stats.total.size(input.kind);
    writeln!(w, "<h2>{}</h2>", text::REPORT_TYPES.get())?;
    writeln!(
        w,
        "<table><tr><th>{}</th><th class=\"num\">{}</th><th></th><th class=\"num\">%</th><th class=\"num\">{}</th><th>{}</th></tr>",
        text::GUI_COL_TYPE.get(),
        text::GUI_COL_SIZE.get(),
        text::GUI_COL_FILES.get(),
        text::REPORT_MAIN_EXTENSIONS.get()
    )?;
    for cat in &stats.categories {
        let [r, g, b] = cat.category.rgb();
        let color = format!("#{r:02x}{g:02x}{b:02x}");
        let extensions: Vec<String> = cat
            .extensions
            .iter()
            .take(4)
            .map(|e| {
                escape(
                    &e.extension
                        .as_deref()
                        .map_or_else(|| text::NO_EXTENSION.get().to_string(), |x| format!(".{x}")),
                )
            })
            .collect();
        writeln!(
            w,
            "<tr><td><span class=\"dot\" style=\"background:{color}\"></span>{}</td><td class=\"num\">{}</td>{}<td class=\"num\">{}</td><td class=\"num\">{}</td><td class=\"weak\">{}</td></tr>",
            escape(cat.category.label()),
            size(cat.total.size(input.kind)),
            bar(cat.total.size(input.kind), total, &color),
            escape(&format_percent(cat.total.size(input.kind), total)),
            format_count(cat.total.files),
            extensions.join(", ")
        )?;
    }
    writeln!(w, "</table>")?;

    // Âge des fichiers.
    let ages = age_stats(tree, NodeId::ROOT, now_secs());
    let age_total: u64 = ages.iter().map(|(_, t)| t.size(input.kind)).sum();
    writeln!(w, "<h2>{}</h2>", text::REPORT_AGES.get())?;
    writeln!(
        w,
        "<table><tr><th>{}</th><th class=\"num\">{}</th><th></th><th class=\"num\">%</th><th class=\"num\">{}</th></tr>",
        text::GUI_COL_AGE.get(),
        text::GUI_COL_SIZE.get(),
        text::GUI_COL_FILES.get()
    )?;
    for (bucket, t) in &ages {
        let color = age_rgb(*bucket);
        writeln!(
            w,
            "<tr><td><span class=\"dot\" style=\"background:{color}\"></span>{}</td><td class=\"num\">{}</td>{}<td class=\"num\">{}</td><td class=\"num\">{}</td></tr>",
            escape(bucket.label()),
            size(t.size(input.kind)),
            bar(t.size(input.kind), age_total, color),
            escape(&format_percent(t.size(input.kind), age_total)),
            format_count(t.files)
        )?;
    }
    writeln!(w, "</table>")?;

    // Plus gros fichiers.
    writeln!(w, "<h2>{}</h2>", text::REPORT_LARGEST.get())?;
    writeln!(
        w,
        "<table><tr><th class=\"num\">{}</th><th class=\"num\">{}</th><th>{}</th></tr>",
        text::GUI_COL_SIZE.get(),
        text::GUI_COL_MODIFIED.get(),
        text::GUI_COL_PATH.get()
    )?;
    for id in largest_files(tree, TOP_FILES, input.kind) {
        let node = tree.get(id);
        let date = node.modified_secs().map(local_date).unwrap_or_default();
        writeln!(
            w,
            "<tr><td class=\"num\">{}</td><td class=\"num\">{}</td><td class=\"name\">{}</td></tr>",
            size(input.kind.of(node)),
            escape(&date),
            escape(&tree.path(id).to_string_lossy())
        )?;
    }
    writeln!(w, "</table>")?;

    // Doublons.
    if let Some(dups) = input.duplicates {
        writeln!(w, "<h2>{}</h2>", text::REPORT_DUPLICATES.get())?;
        if dups.outdated {
            writeln!(w, "<p>{}</p>", text::DUP_OUTDATED.get())?;
        }
        for side in Side::ALL {
            writeln!(w, "<p><b>{}</b></p>", dups.summary(side, input.units))?;
            if dups.on(side).next().is_none() {
                continue;
            }
            if side == Side::Programs {
                let note = text::GUI_DUP_PROGRAMS_NOTE.get();
                writeln!(w, "<p class=\"weak\">{note}</p>")?;
            }
            writeln!(
                w,
                "<table><tr><th class=\"num\">{}</th><th>{}</th></tr>",
                text::REPORT_DUP_EXTRA.get(),
                text::REPORT_DUP_COPIES.get()
            )?;
            for group in dups.on(side).take(TOP_DUPLICATES) {
                let present = dups.present(tree, group);
                if present.len() < 2 {
                    continue;
                }
                write!(
                    w,
                    "<tr><td class=\"num\">{}</td><td>{} {} {}<ul class=\"paths\">",
                    dups.space(size(dups.extra(group))),
                    dups.copies(group),
                    text::GUI_DUP_COPIES.get(),
                    size(group.size)
                )?;
                for id in present {
                    let path = escape(&tree.path(id).to_string_lossy());
                    match dups.why(id) {
                        Some(why) => write!(w, "<li>{path} ({})</li>", why.label())?,
                        None => write!(w, "<li>{path}</li>")?,
                    }
                }
                writeln!(w, "</ul></td></tr>")?;
            }
            writeln!(w, "</table>")?;
        }
    }

    // Éléments inaccessibles.
    if input.errors > 0 {
        let errors = error_nodes(tree);
        writeln!(w, "<h2>{}</h2>", text::REPORT_ERRORS.get())?;
        writeln!(
            w,
            "<p class=\"weak\">{}</p><ul class=\"paths\">",
            text::REPORT_ERRORS_NOTE.get()
        )?;
        for id in errors.iter().take(MAX_ERRORS) {
            writeln!(w, "<li>{}</li>", escape(&tree.path(*id).to_string_lossy()))?;
        }
        if errors.len() > MAX_ERRORS {
            writeln!(
                w,
                "<li>… {} {}</li>",
                errors.len() - MAX_ERRORS,
                text::plural(
                    (errors.len() - MAX_ERRORS) as u64,
                    &text::GUI_ERRORS_MORE_ONE,
                    &text::GUI_ERRORS_MORE
                )
            )?;
        }
        writeln!(w, "</ul>")?;
    }

    writeln!(
        w,
        "<footer>{} {} — {} {}</footer>",
        text::REPORT_FOOTER.get(),
        env!("CARGO_PKG_VERSION"),
        text::REPORT_GENERATED_ON.get(),
        escape(&local_date(now_secs()))
    )?;
    writeln!(w, "</main>\n</body>\n</html>")?;
    w.flush()
}

/// Section « Arborescence complète » : une ligne par dossier (et par fichier si demandé),
/// indentée selon la profondeur ; barre et pourcentage relatifs au dossier parent.
fn write_full_tree(w: &mut impl Write, input: &ReportInput<'_>) -> io::Result<()> {
    let tree = input.tree;
    let note = escape(&input.listing.note());
    writeln!(w, "<h2>{}</h2>", text::REPORT_TREE.get())?;
    writeln!(w, "<p class=\"weak\">{note}</p>")?;
    writeln!(
        w,
        "<table class=\"tree\"><tr><th>{}</th><th class=\"num\">{}</th><th class=\"num\">{}</th><th></th><th class=\"num\">%</th><th class=\"num\">{}</th></tr>",
        text::GUI_COL_NAME.get(),
        text::GUI_COL_SIZE.get(),
        text::GUI_COL_ALLOCATED.get(),
        text::GUI_COL_FILES.get()
    )?;
    for (id, depth) in listing_rows(tree, input.kind, input.listing) {
        let node = tree.get(id);
        let parent = node.parent().map_or(0, |p| input.kind.of(tree.get(p)));
        let mut name = node.name().to_string_lossy().into_owned();
        let (class, files) = if node.is_dir() {
            name.push(std::path::MAIN_SEPARATOR);
            ("name", format_count(u64::from(node.files)))
        } else {
            ("name file", String::new())
        };
        writeln!(
            w,
            "<tr><td class=\"{class}\" style=\"padding-left:{}px\">{}</td><td class=\"num\">{}</td><td class=\"num\">{}</td>{}<td class=\"num\">{}</td><td class=\"num\">{}</td></tr>",
            6 + 14 * (depth - 1).min(30),
            escape(&name),
            escape(&format_size(node.logical, input.units)),
            escape(&format_size(node.allocated, input.units)),
            bar(input.kind.of(node), parent, "#2ab7a9"),
            escape(&format_percent(input.kind.of(node), parent)),
            files
        )?;
    }
    writeln!(w, "</table>")
}

fn write_folder_row(
    w: &mut impl Write,
    input: &ReportInput<'_>,
    id: NodeId,
    whole: u64,
    sub: bool,
) -> io::Result<()> {
    let node = input.tree.get(id);
    let mut name = node.name().to_string_lossy().into_owned();
    if node.is_dir() {
        name.push(std::path::MAIN_SEPARATOR);
    }
    let class = if sub { "name sub" } else { "name" };
    let files = if node.is_dir() {
        format_count(u64::from(node.files))
    } else {
        String::new()
    };
    writeln!(
        w,
        "<tr><td class=\"{class}\">{}</td><td class=\"num\">{}</td><td class=\"num\">{}</td>{}<td class=\"num\">{}</td><td class=\"num\">{}</td></tr>",
        escape(&name),
        escape(&format_size(node.logical, input.units)),
        escape(&format_size(node.allocated, input.units)),
        bar(input.kind.of(node), whole, "#2ab7a9"),
        escape(&format_percent(input.kind.of(node), whole)),
        files
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_open_with_figured_recommendations() {
        let tree = crate::cleanup::tests::tree(
            r"C:\",
            &[
                ("Windows.old/Windows/w", 22_000),
                ("Windows/Temp/a.tmp", 11_000),
                ("Users/Jean/Documents/rapport.docx", 50_000),
            ],
        );
        let input = ReportInput {
            tree: &tree,
            scanned_at: 0,
            machine: Machine::default(),
            client: None,
            errors: 0,
            units: UnitSystem::Decimal,
            kind: SizeKind::Allocated,
            volume: None,
            duplicates: None,
            listing: Listing::default(),
        };
        let mut html = Vec::new();
        write_html(&input, &mut html).expect("HTML");
        let html = String::from_utf8(html).expect("UTF-8");
        let reco = html.find(text::REPORT_RECO.get()).expect("section");
        assert!(
            reco < html.find(text::REPORT_FOLDERS.get()).expect("dossiers"),
            "en tête"
        );
        assert!(html.contains(&escape(&format!(
            "{} 33,0 Ko, {} : {} 22,0 Ko, {} 11,0 Ko. {}",
            text::REPORT_RECO_CAN_FREE.get(),
            text::REPORT_RECO_TO_CHECK.get(),
            text::CLEAN_WINDOWS_OLD.get(),
            text::CLEAN_TEMP.get(),
            text::CLEAN_NO_GOING_BACK.get()
        ))));
        assert!(html.contains(&escape(text::CLEAN_WINDOWS_OLD_ACTION.get())));
        let mut pdf = Vec::new();
        crate::pdf_report::write_pdf(&input, &mut pdf).expect("PDF");
        assert!(!pdf.is_empty());

        let plain = crate::cleanup::tests::tree("/srv", &[("a/b", 10)]);
        let mut html = Vec::new();
        write_html(
            &ReportInput {
                tree: &plain,
                ..input
            },
            &mut html,
        )
        .expect("HTML");
        let html = String::from_utf8(html).expect("UTF-8");
        assert!(
            !html.contains(text::REPORT_RECO.get()),
            "rien à recommander"
        );
    }

    #[test]
    fn escaping() {
        assert_eq!(
            escape(r#"<a href="x">Tom & 'Jerry'</a>"#),
            "&lt;a href=&quot;x&quot;&gt;Tom &amp; &#39;Jerry&#39;&lt;/a&gt;"
        );
    }
}
