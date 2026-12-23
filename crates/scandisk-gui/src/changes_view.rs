//! Onglet « Évolution » : comparaison de l'analyse affichée avec une analyse enregistrée
//! (ce qui a grossi, diminué, est apparu ou a disparu), en arbre dépliable.

use std::collections::HashSet;
use std::path::PathBuf;

use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Sense, Vec2};
use scandisk_core::compare::{ChangeKind, DiffNode};
use scandisk_core::text::{self, COLON};
use scandisk_core::units::format_delta;
use scandisk_core::{Machine, NodeId, Tree, format_size};

use crate::file_list::{header, row_background};
use crate::fonts::Weighted;
use crate::format;
use crate::icons::{self, Icon};
use crate::style;
use crate::view::{DisplayOptions, INDENT, ROW_HEIGHT, ViewAction, triangle};
use crate::widgets::{elide, whole_on_hover};

/// Colonnes numériques : avant, maintenant, écart.
const COLUMNS: [f32; 3] = [100.0, 100.0, 110.0];
const GROWTH: Color32 = Color32::from_rgb(0xe0, 0x4b, 0x3c);
const SHRINK: Color32 = Color32::from_rgb(0x3d, 0xb0, 0x5c);

/// Résultat d'une comparaison.
pub struct Comparison {
    pub diff: DiffNode,
    /// Date de l'analyse enregistrée.
    pub old_date: i64,
    pub old_root: PathBuf,
    /// Poste et session de l'analyse enregistrée, puis de l'analyse affichée.
    pub old_machine: Machine,
    pub new_machine: Machine,
}

/// Ligne affichée : chemin d'index dans l'arbre des écarts.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Row {
    path: Vec<usize>,
    depth: usize,
}

/// État de l'onglet.
#[derive(Default)]
pub struct ChangesView {
    pub comparison: Option<Comparison>,
    expanded: HashSet<Vec<usize>>,
    /// Noms des lignes visibles au dernier affichage (tests).
    pub(crate) row_names: Vec<String>,
}

fn node_at<'a>(root: &'a DiffNode, path: &[usize]) -> Option<&'a DiffNode> {
    path.iter().try_fold(root, |node, &i| node.children.get(i))
}

impl ChangesView {
    pub fn set(&mut self, comparison: Comparison) {
        self.comparison = Some(comparison);
        self.expanded.clear();
    }

    fn rows(&self, diff: &DiffNode) -> Vec<Row> {
        let mut rows = Vec::new();
        let mut stack: Vec<Row> = (0..diff.children.len())
            .rev()
            .map(|i| Row {
                path: vec![i],
                depth: 0,
            })
            .collect();
        while let Some(row) = stack.pop() {
            if self.expanded.contains(&row.path) {
                if let Some(node) = node_at(diff, &row.path) {
                    for i in (0..node.children.len()).rev() {
                        let mut path = row.path.clone();
                        path.push(i);
                        stack.push(Row {
                            path,
                            depth: row.depth + 1,
                        });
                    }
                }
            }
            rows.push(row);
        }
        rows
    }

    /// Retrouve dans l'arbre actuel l'élément désigné par un chemin d'écarts.
    fn resolve(tree: &Tree, diff: &DiffNode, path: &[usize]) -> Option<NodeId> {
        let mut id = NodeId::ROOT;
        let mut node = diff;
        for &i in path {
            node = node.children.get(i)?;
            id = tree
                .children(id)
                .find(|&c| tree.get(c).name() == &*node.name)?;
        }
        Some(id)
    }

    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        tree: &Tree,
        opts: DisplayOptions,
        actions: &mut Vec<ViewAction>,
    ) {
        self.row_names.clear();
        // Sortie le temps de l'affichage (les lignes modifient `expanded`), remise à la fin
        // sauf si l'utilisateur ferme la comparaison.
        let Some(comparison) = self.comparison.take() else {
            return;
        };
        if self.show_comparison(ui, tree, &comparison, opts, actions) {
            self.comparison = Some(comparison);
        } else {
            self.expanded.clear();
        }
    }

    /// Dessine la comparaison ; renvoie `false` si l'utilisateur l'a fermée.
    fn show_comparison(
        &mut self,
        ui: &mut egui::Ui,
        tree: &Tree,
        comparison: &Comparison,
        opts: DisplayOptions,
        actions: &mut Vec<ViewAction>,
    ) -> bool {
        let diff = &comparison.diff;
        let date = format::date(Some(comparison.old_date));
        let mut keep = true;
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(format!(
                    "{} {date}{COLON}{}",
                    text::GUI_CHANGES_TITLE.get(),
                    format_delta(diff.delta(), opts.units)
                ))
                .semibold()
                .size(15.0),
            );
            ui.label(
                egui::RichText::new(format!(
                    "({} → {})",
                    format_size(diff.old, opts.units),
                    format_size(diff.new, opts.units)
                ))
                .weak(),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if icons::button(ui, Icon::Close, text::GUI_CHANGES_CLOSE.get()).clicked() {
                    keep = false;
                }
            });
        });
        if !keep {
            return false;
        }
        if comparison.old_root != tree.root_path() {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                format!(
                    "{} ({})",
                    text::GUI_CHANGES_OTHER_ROOT.get(),
                    comparison.old_root.display()
                ),
            );
        }
        for (label, machine) in [
            (text::GUI_COL_BEFORE.get(), &comparison.old_machine),
            (text::GUI_COL_AFTER.get(), &comparison.new_machine),
        ] {
            ui.label(egui::RichText::new(format!("{label} — {}", machine.summary())).weak());
        }
        ui.label(
            egui::RichText::new(text::GUI_CHANGES_HINT.get())
                .small()
                .weak(),
        );
        ui.add_space(4.0);
        if diff.children.is_empty() {
            crate::view::empty_state(ui, Icon::Compare, text::GUI_CHANGES_NONE.get(), None);
            return true;
        }
        let name_width = (ui.available_width() - COLUMNS.iter().sum::<f32>()).max(200.0);
        header(
            ui,
            name_width,
            &[
                text::GUI_COL_BEFORE.get(),
                text::GUI_COL_AFTER.get(),
                text::GUI_COL_DELTA.get(),
            ],
            &COLUMNS,
            text::GUI_COL_NAME.get(),
        );
        let rows = self.rows(diff);
        ui.spacing_mut().item_spacing.y = 0.0;
        egui::ScrollArea::vertical()
            .id_salt("changes")
            .auto_shrink([false, false])
            .show_rows(ui, ROW_HEIGHT, rows.len(), |ui, range| {
                for index in range {
                    let Some(row) = rows.get(index) else { continue };
                    let Some(node) = node_at(diff, &row.path) else {
                        continue;
                    };
                    self.row(ui, tree, diff, row, node, name_width, opts, actions);
                }
            });
        true
    }

    #[allow(clippy::too_many_arguments)]
    fn row(
        &mut self,
        ui: &mut egui::Ui,
        tree: &Tree,
        diff: &DiffNode,
        row: &Row,
        node: &DiffNode,
        name_width: f32,
        opts: DisplayOptions,
        actions: &mut Vec<ViewAction>,
    ) {
        let (rect, response) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW_HEIGHT), Sense::click());
        let visuals = ui.visuals().clone();
        let painter = ui.painter_at(rect);
        row_background(&painter, rect, false, response.hovered(), &visuals);
        let color = visuals.text_color();
        let font = FontId::proportional(style::BODY_SIZE);
        let x0 = rect.left() + 6.0 + row.depth as f32 * INDENT;
        let expanded = self.expanded.contains(&row.path);
        if !node.children.is_empty() {
            painter.add(triangle(
                Pos2::new(x0 + 5.0, rect.center().y),
                expanded,
                color,
            ));
        }
        let mut name = node.name.to_string_lossy().into_owned();
        self.row_names.push(name.clone());
        if node.is_dir {
            name.push(std::path::MAIN_SEPARATOR);
        }
        let note = match node.kind {
            ChangeKind::Added => format!("  [{}]", text::DIFF_ADDED.get()),
            ChangeKind::Removed => format!("  [{}]", text::DIFF_REMOVED.get()),
            ChangeKind::Changed => String::new(),
        };
        let name_cell = Rect::from_min_size(rect.min, Vec2::new(name_width, rect.height()));
        let note_width = painter
            .layout_no_wrap(note.clone(), font.clone(), color)
            .size()
            .x;
        let room = name_cell.right() - x0 - INDENT - note_width - 8.0;
        let shown = elide(&painter, &name, &font, room);
        whole_on_hover(&response, &shown, &name);
        painter.with_clip_rect(name_cell).text(
            Pos2::new(x0 + INDENT, rect.center().y),
            Align2::LEFT_CENTER,
            shown + &note,
            font.clone(),
            if node.kind == ChangeKind::Removed {
                visuals.weak_text_color()
            } else {
                color
            },
        );
        let delta_color = if node.delta() > 0 { GROWTH } else { SHRINK };
        let values = [
            (format_size(node.old, opts.units), visuals.weak_text_color()),
            (format_size(node.new, opts.units), color),
            (format_delta(node.delta(), opts.units), delta_color),
        ];
        let mut x = name_cell.right();
        for (i, (value, value_color)) in values.into_iter().enumerate() {
            let cell = Rect::from_min_size(
                Pos2::new(x, rect.top()),
                Vec2::new(COLUMNS[i], rect.height()),
            );
            x += COLUMNS[i];
            painter.with_clip_rect(cell).text(
                Pos2::new(cell.right() - 6.0, cell.center().y),
                Align2::RIGHT_CENTER,
                value,
                font.clone(),
                value_color,
            );
        }
        if response.clicked() && !node.children.is_empty() && !self.expanded.remove(&row.path) {
            self.expanded.insert(row.path.clone());
        }
        if response.double_clicked() && node.kind != ChangeKind::Removed {
            if let Some(id) = ChangesView::resolve(tree, diff, &row.path) {
                actions.push(ViewAction::ShowInTree(id));
            }
        }
    }
}
