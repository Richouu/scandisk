//! Rapport PDF (A4) : mêmes sections que le rapport HTML, mises en page pour l'impression.
//! L'arborescence s'étend sur autant de pages que nécessaire, avec l'en-tête des colonnes
//! répété en haut de chaque page ; chaque page porte un pied « Page n / total ».

use std::io::{self, Write};

use crate::analysis::{error_nodes, largest_files};
use crate::categories::type_stats;
use crate::cleanup;
use crate::duplicates::DuplicateReport;
use crate::filter::{age_stats, now_secs};
use crate::model::NodeId;
use crate::pdf::{Document, Font, PAGE_HEIGHT, PAGE_WIDTH, Rgb, fit, text_width};
use crate::report::{ReportInput, age_rgb, listing_rows, local_date};
use crate::text::{self, COLON};
use crate::units::{format_count, format_percent, format_size};

const LEFT: f32 = 40.0;
const RIGHT: f32 = PAGE_WIDTH - 40.0;
const TOP: f32 = 48.0;
/// Limite basse du contenu (le pied de page est en dessous).
const BOTTOM: f32 = PAGE_HEIGHT - 52.0;
const ROW: f32 = 11.0;
const SMALL: f32 = 7.5;

const INK: Rgb = [28, 33, 39];
const WEAK: Rgb = [90, 101, 112];
const LINE: Rgb = [215, 220, 226];
const CARD: Rgb = [242, 244, 247];
const STRIPE: Rgb = [247, 248, 250];
const BAR_BACK: Rgb = [228, 232, 236];
const ACCENT: Rgb = [42, 183, 169];
const ALERT: Rgb = [224, 75, 60];

/// Nombre de lignes des sections secondaires (comme le rapport HTML).
const TOP_FILES: usize = 30;
const TOP_DUPLICATES: usize = 20;
const MAX_ERRORS: usize = 50;

/// Colonnes de l'arborescence (abscisses de droite pour les nombres).
const TREE_NAME_END: f32 = 290.0;
const TREE_SIZE: f32 = 345.0;
const TREE_ALLOC: f32 = 400.0;
const TREE_BAR: (f32, f32) = (408.0, 458.0);
const TREE_PCT: f32 = 497.0;
const TREE_FILES: f32 = RIGHT;
/// Retrait par niveau, et profondeur au-delà de laquelle on ne décale plus.
const INDENT: f32 = 8.0;
const MAX_INDENT_LEVELS: usize = 16;

/// Mise en page en cours : document et position verticale.
struct Layout {
    doc: Document,
    y: f32,
}

impl Layout {
    fn new_page(&mut self) {
        self.doc.add_page();
        self.y = TOP;
    }

    /// Passe à la page suivante s'il ne reste pas `height` points ; renvoie vrai si une
    /// page a été ajoutée (pour répéter un en-tête de tableau).
    fn ensure(&mut self, height: f32) -> bool {
        if self.y + height > BOTTOM {
            self.new_page();
            true
        } else {
            false
        }
    }

    /// Titre de section (gardé avec au moins quelques lignes de contenu).
    fn heading(&mut self, title: &str) {
        self.ensure(60.0);
        self.y += 20.0;
        self.doc.text(LEFT, self.y, 12.0, Font::Bold, INK, title);
        self.y += 6.0;
        self.doc.hline(LEFT, RIGHT, self.y, 0.6, LINE);
        self.y += 4.0;
    }

    /// Petit texte d'explication sous un titre.
    fn note(&mut self, note: &str) {
        self.y += 9.0;
        self.doc
            .text(LEFT, self.y, SMALL, Font::Regular, WEAK, note);
        self.y += 3.0;
    }

    /// Barre horizontale proportionnelle (fond gris, part colorée).
    fn bar(&mut self, (x1, x2): (f32, f32), baseline: f32, part: u64, whole: u64, color: Rgb) {
        let fraction = if whole == 0 {
            0.0
        } else {
            (part as f64 / whole as f64).clamp(0.0, 1.0) as f32
        };
        let top = baseline - 5.5;
        self.doc.rect(x1, top, x2 - x1, 5.0, BAR_BACK);
        self.doc.rect(x1, top, (x2 - x1) * fraction, 5.0, color);
    }

    /// Fond d'une ligne sur deux.
    fn stripe(&mut self, index: usize) {
        if index % 2 == 1 {
            self.doc
                .rect(LEFT - 3.0, self.y - 8.5, RIGHT - LEFT + 6.0, ROW, STRIPE);
        }
    }

    /// En-tête de tableau : libellés et abscisses (`true` : aligné à droite).
    fn table_header(&mut self, columns: &[(&str, f32, bool)]) {
        self.y += ROW;
        for &(label, x, right) in columns {
            if right {
                self.doc
                    .text_right(x, self.y, SMALL, Font::Bold, WEAK, label);
            } else {
                self.doc.text(x, self.y, SMALL, Font::Bold, WEAK, label);
            }
        }
        self.y += 3.0;
        self.doc.hline(LEFT, RIGHT, self.y, 0.4, LINE);
    }

    /// Passe à la ligne suivante d'un tableau, en changeant de page (et en répétant
    /// l'en-tête) si nécessaire.
    fn next_row(&mut self, columns: &[(&str, f32, bool)]) {
        if self.ensure(ROW + 2.0) && !columns.is_empty() {
            self.table_header(columns);
        }
        self.y += ROW;
    }
}

/// Écrit le rapport PDF complet.
pub fn write_pdf(input: &ReportInput<'_>, w: impl Write) -> io::Result<()> {
    let path = input.tree.root_path().to_string_lossy().into_owned();
    let title: String = [input.client, input.machine.computer.as_deref()]
        .into_iter()
        .flatten()
        .fold(text::REPORT_TITLE.get().to_string(), |title, part| {
            format!("{title} — {part}")
        });
    let title = format!("{title} — {path}");
    let mut layout = Layout {
        doc: Document::new(&title),
        y: TOP,
    };
    layout.new_page();
    summary(&mut layout, input, &path);
    recommendations_section(&mut layout, input);
    tree_section(&mut layout, input);
    types_section(&mut layout, input);
    ages_section(&mut layout, input);
    largest_section(&mut layout, input);
    duplicates_section(&mut layout, input);
    errors_section(&mut layout, input);
    footers(&mut layout.doc, input.machine.computer.as_deref(), &path);
    layout.doc.write(w)
}

/// En-tête, chiffres clés et occupation du disque.
fn summary(layout: &mut Layout, input: &ReportInput<'_>, path: &str) {
    let root = input.tree.root();
    let doc = &mut layout.doc;
    layout.y += 18.0;
    doc.text(
        LEFT,
        layout.y,
        18.0,
        Font::Bold,
        INK,
        text::REPORT_TITLE.get(),
    );
    layout.y += 18.0;
    let shown = fit(path, RIGHT - LEFT, 11.0, Font::Bold);
    doc.text(LEFT, layout.y, 11.0, Font::Bold, INK, &shown);
    layout.y += 13.0;
    let date = format!(
        "{} {}",
        text::REPORT_SCANNED_ON.get(),
        local_date(input.scanned_at)
    );
    doc.text(LEFT, layout.y, 8.5, Font::Regular, WEAK, &date);
    layout.y += 12.0;
    if let Some(client) = input.client {
        let client = format!("{}{COLON}{client}", text::REPORT_CLIENT.get());
        let client = fit(&client, RIGHT - LEFT, 9.0, Font::Bold);
        doc.text(LEFT, layout.y, 9.0, Font::Bold, INK, &client);
        layout.y += 12.0;
    }
    let machine = fit(&input.machine.summary(), RIGHT - LEFT, 9.0, Font::Bold);
    doc.text(LEFT, layout.y, 9.0, Font::Bold, INK, &machine);
    layout.y += 12.0;

    let mut cards = vec![
        (
            format_size(root.logical, input.units),
            text::GUI_SUM_SIZE.get(),
            false,
        ),
        (
            format_size(root.allocated, input.units),
            text::GUI_SUM_ALLOCATED.get(),
            false,
        ),
        (
            format_count(u64::from(root.files)),
            text::GUI_SUM_FILES.get(),
            false,
        ),
        (
            format_count(u64::from(root.dirs)),
            text::GUI_SUM_DIRS.get(),
            false,
        ),
        (
            format_count(input.errors),
            text::GUI_SUM_ERRORS.get(),
            input.errors > 0,
        ),
    ];
    if let Some(dups) = input.duplicates {
        cards.push((
            dups.space(format_size(dups.wasted(), input.units)),
            text::REPORT_DUP_RECOVERABLE.get(),
            false,
        ));
    }
    let gap = 6.0;
    let width = (RIGHT - LEFT - gap * (cards.len() as f32 - 1.0)) / cards.len() as f32;
    for (i, (value, label, alert)) in cards.iter().enumerate() {
        let x = LEFT + i as f32 * (width + gap);
        doc.rect(x, layout.y, width, 38.0, CARD);
        let color = if *alert { ALERT } else { INK };
        // Une valeur trop longue pour la carte est écrite plus petit, pas coupée.
        let wide = text_width(value, 12.0, Font::Bold).max(1.0);
        let points = (12.0 * (width - 12.0) / wide).clamp(SMALL, 12.0);
        let value = fit(value, width - 12.0, points, Font::Bold);
        doc.text(x + 7.0, layout.y + 17.0, points, Font::Bold, color, &value);
        let label = fit(label, width - 12.0, SMALL, Font::Regular);
        doc.text(x + 7.0, layout.y + 30.0, SMALL, Font::Regular, WEAK, &label);
    }
    layout.y += 38.0;

    if let Some(space) = input.volume.filter(|s| s.total > 0) {
        let used = space.total.saturating_sub(space.free);
        let fraction = used as f64 / space.total as f64;
        let color = if fraction >= 0.9 {
            ALERT
        } else if fraction >= 0.75 {
            [240, 154, 42]
        } else {
            ACCENT
        };
        layout.y += 18.0;
        layout.doc.text(
            LEFT,
            layout.y,
            10.0,
            Font::Bold,
            INK,
            text::REPORT_VOLUME.get(),
        );
        layout.y += 12.0;
        layout.bar((LEFT, RIGHT), layout.y, used, space.total, color);
        layout.y += 11.0;
        let line = format!(
            "{} {} {} ({} {})",
            format_size(used, input.units),
            text::REPORT_USED_OF.get(),
            format_size(space.total, input.units),
            format_size(space.free, input.units),
            text::REPORT_FREE.get()
        );
        layout
            .doc
            .text(LEFT, layout.y, 8.5, Font::Regular, INK, &line);
    }
}

/// Arborescence (complète ou plus gros éléments) ; barre et pourcentage du parent.
fn tree_section(layout: &mut Layout, input: &ReportInput<'_>) {
    let tree = input.tree;
    if input.listing.full {
        layout.heading(text::REPORT_TREE.get());
        layout.note(&input.listing.note());
    } else {
        layout.heading(text::REPORT_FOLDERS.get());
    }
    let columns = [
        (text::GUI_COL_NAME.get(), LEFT, false),
        (text::GUI_COL_SIZE.get(), TREE_SIZE, true),
        (text::GUI_COL_ALLOCATED.get(), TREE_ALLOC, true),
        ("%", TREE_PCT, true),
        (text::GUI_COL_FILES.get(), TREE_FILES, true),
    ];
    layout.table_header(&columns);
    for (index, (id, depth)) in listing_rows(tree, input.kind, input.listing)
        .into_iter()
        .enumerate()
    {
        layout.next_row(&columns);
        layout.stripe(index);
        let node = tree.get(id);
        let parent = node.parent().map_or(0, |p| input.kind.of(tree.get(p)));
        let indent = INDENT * (depth - 1).min(MAX_INDENT_LEVELS) as f32;
        let mut name = node.name().to_string_lossy().into_owned();
        let (font, color) = if node.is_dir() {
            name.push(std::path::MAIN_SEPARATOR);
            (Font::Bold, INK)
        } else {
            (Font::Regular, WEAK)
        };
        let name = fit(&name, TREE_NAME_END - LEFT - indent, SMALL, font);
        let y = layout.y;
        let doc = &mut layout.doc;
        doc.text(LEFT + indent, y, SMALL, font, color, &name);
        doc.text_right(
            TREE_SIZE,
            y,
            SMALL,
            Font::Regular,
            INK,
            &format_size(node.logical, input.units),
        );
        doc.text_right(
            TREE_ALLOC,
            y,
            SMALL,
            Font::Regular,
            INK,
            &format_size(node.allocated, input.units),
        );
        doc.text_right(
            TREE_PCT,
            y,
            SMALL,
            Font::Regular,
            INK,
            &format_percent(input.kind.of(node), parent),
        );
        if node.is_dir() {
            doc.text_right(
                TREE_FILES,
                y,
                SMALL,
                Font::Regular,
                INK,
                &format_count(u64::from(node.files)),
            );
        }
        layout.bar(TREE_BAR, y, input.kind.of(node), parent, ACCENT);
    }
}

fn types_section(layout: &mut Layout, input: &ReportInput<'_>) {
    let stats = type_stats(input.tree, NodeId::ROOT, input.kind);
    let total = stats.total.size(input.kind);
    if stats.categories.is_empty() {
        return;
    }
    layout.heading(text::REPORT_TYPES.get());
    let columns = [
        (text::GUI_COL_TYPE.get(), LEFT + 12.0, false),
        (text::GUI_COL_SIZE.get(), 230.0, true),
        ("%", 340.0, true),
        (text::GUI_COL_FILES.get(), 390.0, true),
        (text::REPORT_MAIN_EXTENSIONS.get(), 400.0, false),
    ];
    layout.table_header(&columns);
    for (index, cat) in stats.categories.iter().enumerate() {
        layout.next_row(&columns);
        layout.stripe(index);
        let size = cat.total.size(input.kind);
        let color = cat.category.rgb();
        let extensions: Vec<String> = cat
            .extensions
            .iter()
            .take(5)
            .map(|e| {
                e.extension
                    .as_deref()
                    .map_or_else(|| text::NO_EXTENSION.get().to_string(), |x| format!(".{x}"))
            })
            .collect();
        let y = layout.y;
        let doc = &mut layout.doc;
        doc.rect(LEFT, y - 6.5, 7.0, 7.0, color);
        doc.text(
            LEFT + 12.0,
            y,
            SMALL,
            Font::Regular,
            INK,
            cat.category.label(),
        );
        doc.text_right(
            230.0,
            y,
            SMALL,
            Font::Regular,
            INK,
            &format_size(size, input.units),
        );
        doc.text_right(
            340.0,
            y,
            SMALL,
            Font::Regular,
            INK,
            &format_percent(size, total),
        );
        doc.text_right(
            390.0,
            y,
            SMALL,
            Font::Regular,
            INK,
            &format_count(cat.total.files),
        );
        let extensions = fit(&extensions.join(", "), RIGHT - 400.0, SMALL, Font::Regular);
        doc.text(400.0, y, SMALL, Font::Regular, WEAK, &extensions);
        layout.bar((238.0, 305.0), y, size, total, color);
    }
}

fn ages_section(layout: &mut Layout, input: &ReportInput<'_>) {
    let ages = age_stats(input.tree, NodeId::ROOT, now_secs());
    let total: u64 = ages.iter().map(|(_, t)| t.size(input.kind)).sum();
    if total == 0 {
        return;
    }
    layout.heading(text::REPORT_AGES.get());
    let columns = [
        (text::GUI_COL_AGE.get(), LEFT + 12.0, false),
        (text::GUI_COL_SIZE.get(), 230.0, true),
        ("%", 340.0, true),
        (text::GUI_COL_FILES.get(), 390.0, true),
    ];
    layout.table_header(&columns);
    for (index, (bucket, t)) in ages.iter().enumerate() {
        layout.next_row(&columns);
        layout.stripe(index);
        let size = t.size(input.kind);
        let color = hex(age_rgb(*bucket));
        let y = layout.y;
        let doc = &mut layout.doc;
        doc.rect(LEFT, y - 6.5, 7.0, 7.0, color);
        doc.text(LEFT + 12.0, y, SMALL, Font::Regular, INK, bucket.label());
        doc.text_right(
            230.0,
            y,
            SMALL,
            Font::Regular,
            INK,
            &format_size(size, input.units),
        );
        doc.text_right(
            340.0,
            y,
            SMALL,
            Font::Regular,
            INK,
            &format_percent(size, total),
        );
        doc.text_right(390.0, y, SMALL, Font::Regular, INK, &format_count(t.files));
        layout.bar((238.0, 305.0), y, size, total, color);
    }
}

/// Découpe `text` en lignes d'au plus `max` points, aux espaces.
fn wrap(text: &str, max: f32, size: f32, font: Font) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for word in text.split(' ') {
        match lines.last_mut() {
            Some(line) if text_width(&format!("{line} {word}"), size, font) <= max => {
                line.push(' ');
                line.push_str(word);
            }
            _ => lines.push(word.to_string()),
        }
    }
    lines
}

/// Recommandations chiffrées (D3) : ce qui peut libérer de la place, et les doublons.
fn recommendations_section(layout: &mut Layout, input: &ReportInput<'_>) {
    let found = cleanup::find(input.tree);
    let wasted = input.duplicates.map_or(0, DuplicateReport::wasted);
    if found.is_empty() && wasted == 0 {
        return;
    }
    layout.heading(text::REPORT_RECO.get());
    if !found.is_empty() {
        let headline = cleanup::headline(&found, input.units);
        for line in wrap(&headline, RIGHT - LEFT, 9.0, Font::Bold) {
            layout.y += 12.0;
            layout.doc.text(LEFT, layout.y, 9.0, Font::Bold, INK, &line);
        }
    }
    let columns = [
        (text::REPORT_RECO_WHAT.get(), LEFT, false),
        (text::GUI_COL_SIZE.get(), 245.0, true),
        (text::REPORT_RECO_HOW.get(), 255.0, false),
    ];
    layout.table_header(&columns);
    let rows = found
        .iter()
        .map(|f| {
            let size = format_size(f.allocated, input.units);
            (f.category.label(), size, f.category.action())
        })
        .chain(input.duplicates.filter(|_| wasted > 0).map(|dups| {
            (
                text::REPORT_DUPLICATES.get(),
                dups.space(format_size(wasted, input.units)),
                text::REPORT_RECO_DUPLICATES.get(),
            )
        }));
    for (index, (label, size, how)) in rows.enumerate() {
        layout.next_row(&columns);
        layout.stripe(index);
        let y = layout.y;
        let doc = &mut layout.doc;
        doc.text(
            LEFT,
            y,
            SMALL,
            Font::Regular,
            INK,
            &fit(label, 185.0, SMALL, Font::Regular),
        );
        doc.text_right(245.0, y, SMALL, Font::Regular, INK, &size);
        doc.text(
            255.0,
            y,
            SMALL,
            Font::Regular,
            WEAK,
            &fit(how, RIGHT - 255.0, SMALL, Font::Regular),
        );
    }
}

fn largest_section(layout: &mut Layout, input: &ReportInput<'_>) {
    let files = largest_files(input.tree, TOP_FILES, input.kind);
    if files.is_empty() {
        return;
    }
    layout.heading(text::REPORT_LARGEST.get());
    let columns = [
        (text::GUI_COL_SIZE.get(), 95.0, true),
        (text::GUI_COL_MODIFIED.get(), 105.0, false),
        (text::GUI_COL_PATH.get(), 190.0, false),
    ];
    layout.table_header(&columns);
    for (index, id) in files.into_iter().enumerate() {
        layout.next_row(&columns);
        layout.stripe(index);
        let node = input.tree.get(id);
        let date = node.modified_secs().map(local_date).unwrap_or_default();
        let path = input.tree.path(id).to_string_lossy().into_owned();
        let y = layout.y;
        let doc = &mut layout.doc;
        doc.text_right(
            95.0,
            y,
            SMALL,
            Font::Regular,
            INK,
            &format_size(input.kind.of(node), input.units),
        );
        doc.text(105.0, y, SMALL, Font::Regular, WEAK, &date);
        doc.text(
            190.0,
            y,
            SMALL,
            Font::Regular,
            INK,
            &fit(&path, RIGHT - 190.0, SMALL, Font::Regular),
        );
    }
}

fn duplicates_section(layout: &mut Layout, input: &ReportInput<'_>) {
    let Some(dups) = input.duplicates else {
        return;
    };
    let tree = input.tree;
    layout.heading(text::REPORT_DUPLICATES.get());
    layout.y += 11.0;
    let line = format!(
        "{} {} · {} {}",
        format_count(dups.groups.len() as u64),
        text::plural(
            dups.groups.len() as u64,
            &text::GUI_DUP_GROUP,
            &text::GUI_DUP_GROUPS
        ),
        dups.space(format_size(dups.wasted(), input.units)),
        text::GUI_DUP_RECOVERABLE.get()
    );
    layout
        .doc
        .text(LEFT, layout.y, 8.5, Font::Regular, INK, &line);
    if dups.outdated {
        let notice = text::DUP_OUTDATED.get();
        for line in wrap(notice, RIGHT - LEFT, SMALL, Font::Regular) {
            layout.next_row(&[]);
            layout
                .doc
                .text(LEFT, layout.y, SMALL, Font::Regular, WEAK, &line);
        }
    }
    for group in dups.groups.iter().take(TOP_DUPLICATES) {
        let present: Vec<NodeId> = group
            .files
            .iter()
            .copied()
            .filter(|&id| tree.is_attached(id))
            .collect();
        if present.len() < 2 {
            continue;
        }
        layout.ensure(ROW * (present.len() as f32 + 1.5));
        layout.y += ROW + 3.0;
        let title = format!(
            "{} {} {} — {} {}",
            present.len(),
            text::GUI_DUP_COPIES.get(),
            format_size(group.size, input.units),
            dups.space(format_size(
                group.size * (present.len() as u64 - 1),
                input.units
            )),
            text::GUI_DUP_RECOVERABLE.get()
        );
        layout
            .doc
            .text(LEFT, layout.y, SMALL, Font::Bold, INK, &title);
        for id in present {
            layout.next_row(&[]);
            let path = tree.path(id).to_string_lossy().into_owned();
            let path = fit(&path, RIGHT - LEFT - 12.0, SMALL, Font::Regular);
            layout
                .doc
                .text(LEFT + 12.0, layout.y, SMALL, Font::Regular, WEAK, &path);
        }
    }
}

fn errors_section(layout: &mut Layout, input: &ReportInput<'_>) {
    if input.errors == 0 {
        return;
    }
    let errors = error_nodes(input.tree);
    if errors.is_empty() {
        return;
    }
    layout.heading(text::REPORT_ERRORS.get());
    layout.note(text::REPORT_ERRORS_NOTE.get());
    for id in errors.iter().take(MAX_ERRORS) {
        layout.next_row(&[]);
        let path = input.tree.path(*id).to_string_lossy().into_owned();
        let path = fit(&path, RIGHT - LEFT, SMALL, Font::Regular);
        layout
            .doc
            .text(LEFT, layout.y, SMALL, Font::Regular, INK, &path);
    }
    if errors.len() > MAX_ERRORS {
        layout.next_row(&[]);
        let more = format!(
            "… {} {}",
            errors.len() - MAX_ERRORS,
            text::plural(
                (errors.len() - MAX_ERRORS) as u64,
                &text::GUI_ERRORS_MORE_ONE,
                &text::GUI_ERRORS_MORE
            )
        );
        layout
            .doc
            .text(LEFT, layout.y, SMALL, Font::Regular, WEAK, &more);
    }
}

/// Pied de chaque page : générateur, chemin analysé et « Page n / total ».
fn footers(doc: &mut Document, computer: Option<&str>, path: &str) {
    let total = doc.page_count();
    let left = format!(
        "{} {} — {} {}",
        text::REPORT_FOOTER.get(),
        env!("CARGO_PKG_VERSION"),
        text::REPORT_GENERATED_ON.get(),
        local_date(now_secs())
    );
    let y = PAGE_HEIGHT - 28.0;
    for page in 0..total {
        doc.select_page(page);
        doc.hline(LEFT, RIGHT, y - 10.0, 0.4, LINE);
        let label = format!("{} {} / {}", text::REPORT_PAGE.get(), page + 1, total);
        let label_width = text_width(&label, 7.0, Font::Regular);
        let room = RIGHT - LEFT - label_width - 20.0;
        let origin = computer.map(|c| format!(" · {c}")).unwrap_or_default();
        let left = fit(
            &format!("{left}{origin} · {path}"),
            room,
            7.0,
            Font::Regular,
        );
        doc.text(LEFT, y, 7.0, Font::Regular, WEAK, &left);
        doc.text_right(RIGHT, y, 7.0, Font::Regular, WEAK, &label);
    }
}

/// Couleur « #rrggbb ».
fn hex(color: &str) -> Rgb {
    let channel = |i: usize| {
        color
            .get(1 + 2 * i..3 + 2 * i)
            .and_then(|c| u8::from_str_radix(c, 16).ok())
            .unwrap_or(128)
    };
    [channel(0), channel(1), channel(2)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_colors() {
        assert_eq!(hex("#2ab7a9"), [0x2a, 0xb7, 0xa9]);
        assert_eq!(hex("?"), [128, 128, 128]);
    }
}
