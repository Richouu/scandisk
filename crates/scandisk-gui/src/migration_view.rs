//! Écran « Migration » : durée estimée de la copie des éléments cochés (D4), puis
//! problèmes de copie à régler avant de déplacer les données (chemins trop longs, fichiers
//! trop gros pour le FAT32, noms refusés par OneDrive, éléments illisibles), et les
//! éléments concernés.

use std::collections::HashSet;

use eframe::egui::{self, Align2, FontId, Pos2, Rect, Sense, Vec2};
use scandisk_core::analysis::sorted_children;
use scandisk_core::copy_estimate::{self, CopyRate, Volume};
use scandisk_core::copy_issues::{self, CopyIssues};
use scandisk_core::{NodeId, SizeKind, Tree, format_size, text};

use crate::file_list::{FileList, header, row_background};
use crate::format;
use crate::icons::{self, Icon};
use crate::style;
use crate::view::{DisplayOptions, MenuState, ROW_HEIGHT, ViewAction, empty_state};

/// Colonne du nombre d'éléments.
const COLUMNS: [f32; 1] = [90.0];
/// Largeur minimale du libellé d'un problème.
const LABEL_MIN: f32 = 260.0;
/// Hauteur maximale de la liste des éléments à cocher (environ cinq lignes).
const PICK_LIST_HEIGHT: f32 = 120.0;

/// Un type de problème de copie.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Issue {
    LongPaths,
    LargeFiles,
    BadNames,
    Unreadable,
}

impl Issue {
    const ALL: [Issue; 4] = [
        Issue::LongPaths,
        Issue::LargeFiles,
        Issue::BadNames,
        Issue::Unreadable,
    ];

    fn label(self) -> &'static str {
        match self {
            Issue::LongPaths => text::COPY_LONG_PATHS,
            Issue::LargeFiles => text::COPY_LARGE_FILES,
            Issue::BadNames => text::COPY_BAD_NAMES,
            Issue::Unreadable => text::COPY_UNREADABLE,
        }
    }

    fn hint(self) -> &'static str {
        match self {
            Issue::LongPaths => text::COPY_LONG_PATHS_HINT,
            Issue::LargeFiles => text::COPY_LARGE_FILES_HINT,
            Issue::BadNames => text::COPY_BAD_NAMES_HINT,
            Issue::Unreadable => text::COPY_UNREADABLE_HINT,
        }
    }

    fn icon(self) -> Icon {
        match self {
            Issue::LongPaths => Icon::Ruler,
            Issue::LargeFiles => Icon::Usb,
            Issue::BadNames => Icon::File,
            Issue::Unreadable => Icon::Shield,
        }
    }

    fn items(self, issues: &CopyIssues) -> &[NodeId] {
        match self {
            Issue::LongPaths => &issues.long_paths,
            Issue::LargeFiles => &issues.large_files,
            Issue::BadNames => &issues.bad_names,
            Issue::Unreadable => &issues.unreadable,
        }
    }
}

/// État de l'écran.
#[derive(Default)]
pub struct MigrationView {
    issues: Option<CopyIssues>,
    /// Éléments de la racine décochés dans l'estimation de la copie.
    excluded: HashSet<NodeId>,
    /// Lignes à cocher au dernier affichage (tests).
    pub(crate) pick_rects: Vec<(NodeId, Rect)>,
    pub selected: Option<Issue>,
    pub list: FileList,
    /// Rectangles des lignes au dernier affichage (tests).
    pub(crate) issue_rects: Vec<(Issue, Rect)>,
}

impl MigrationView {
    /// L'arbre a changé : tout sera recalculé au prochain affichage.
    pub fn invalidate(&mut self) {
        self.issues = None;
        self.excluded.clear();
    }

    /// Volume des éléments cochés.
    pub fn chosen(&self, tree: &Tree) -> Volume {
        copy_estimate::volume(
            tree,
            tree.children(NodeId::ROOT)
                .filter(|id| !self.excluded.contains(id)),
        )
    }

    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        tree: &Tree,
        opts: DisplayOptions,
        rates: [CopyRate; 2],
        menu: MenuState,
        actions: &mut Vec<ViewAction>,
    ) {
        self.issue_rects.clear();
        self.pick_rects.clear();
        if menu.busy() {
            empty_state(
                ui,
                Icon::Move,
                text::GUI_EMPTY_SCANNING,
                Some(text::GUI_COPY_WAIT),
            );
            return;
        }
        self.estimate(ui, tree, opts, rates);
        ui.add_space(6.0);
        ui.separator();
        ui.label(egui::RichText::new(text::GUI_COPY_TITLE).strong());
        ui.add_space(4.0);
        let issues = self
            .issues
            .get_or_insert_with(|| copy_issues::find(tree, NodeId::ROOT))
            .clone();
        if issues.is_empty() {
            empty_state(
                ui,
                Icon::Check,
                text::GUI_COPY_NONE,
                Some(text::GUI_COPY_NONE_DETAIL),
            );
            return;
        }
        if self.selected.is_none() {
            self.selected = Issue::ALL
                .into_iter()
                .find(|issue| !issue.items(&issues).is_empty());
        }

        let total_width = ui.available_width();
        let table_min = LABEL_MIN + COLUMNS.iter().sum::<f32>();
        let left = (total_width * 0.4)
            .max(table_min)
            .min((total_width - 360.0).max(table_min));
        let height = ui.available_height();
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(
                Vec2::new(left, height),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_width(left);
                    self.table(ui, &issues);
                },
            );
            ui.separator();
            ui.vertical(|ui| match self.selected {
                None => {
                    ui.add_space(12.0);
                    ui.label(text::GUI_COPY_PICK);
                }
                Some(issue) => {
                    let items = issue.items(&issues);
                    ui.label(
                        egui::RichText::new(format!(
                            "{} ({})",
                            issue.label(),
                            format::count(items.len() as u64)
                        ))
                        .strong(),
                    );
                    ui.label(egui::RichText::new(issue.hint()).weak());
                    ui.add_space(6.0);
                    self.list
                        .show(ui, "copy-issues", tree, items, opts, menu, actions);
                }
            });
        });
    }

    /// Éléments de la racine à cocher, volume choisi et durée de copie estimée pour
    /// chaque support.
    fn estimate(
        &mut self,
        ui: &mut egui::Ui,
        tree: &Tree,
        opts: DisplayOptions,
        rates: [CopyRate; 2],
    ) {
        let children = sorted_children(tree, NodeId::ROOT, SizeKind::Logical);
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(text::GUI_ESTIMATE_TITLE).strong());
            if ui.small_button(text::GUI_ESTIMATE_ALL).clicked() {
                self.excluded.clear();
            }
            if ui.small_button(text::GUI_ESTIMATE_NONE).clicked() {
                self.excluded = children.iter().copied().collect();
            }
        });
        egui::ScrollArea::vertical()
            .id_salt("copy-estimate")
            .max_height(PICK_LIST_HEIGHT)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                for &id in &children {
                    let node = tree.get(id);
                    let mut checked = !self.excluded.contains(&id);
                    let response = ui
                        .horizontal(|ui| {
                            let response = ui.checkbox(&mut checked, node.name().to_string_lossy());
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.add_space(6.0);
                                    ui.label(
                                        egui::RichText::new(format_size(node.logical, opts.units))
                                            .weak(),
                                    );
                                },
                            );
                            response
                        })
                        .inner;
                    self.pick_rects.push((id, response.rect));
                    if response.changed() {
                        if checked {
                            self.excluded.remove(&id);
                        } else {
                            self.excluded.insert(id);
                        }
                    }
                }
            });
        let chosen = self.chosen(tree);
        ui.add_space(4.0);
        ui.label(format!(
            "{} : {} · {} {} · {} {}",
            text::GUI_ESTIMATE_SELECTION,
            format_size(chosen.bytes, opts.units),
            format::count(chosen.files),
            text::GUI_ESTIMATE_FILES,
            format::count(chosen.dirs),
            text::GUI_ESTIMATE_DIRS,
        ));
        for (label, rate) in [
            (text::GUI_ESTIMATE_USB, rates[0]),
            (text::GUI_ESTIMATE_NETWORK, rates[1]),
        ] {
            ui.horizontal_wrapped(|ui| {
                ui.label(format!(
                    "{label} ({} {}, {} {}) :",
                    copy_estimate::format_number(rate.mb_per_s),
                    text::GUI_ESTIMATE_MB_S,
                    copy_estimate::format_number(rate.ms_per_file),
                    text::GUI_ESTIMATE_MS_FILE,
                ));
                ui.label(
                    egui::RichText::new(copy_estimate::format_copy_time(rate.duration(chosen)))
                        .strong(),
                );
            });
        }
        ui.label(egui::RichText::new(text::GUI_ESTIMATE_HINT).weak().small());
    }

    fn table(&mut self, ui: &mut egui::Ui, issues: &CopyIssues) {
        let label_width = (ui.available_width() - COLUMNS.iter().sum::<f32>()).max(LABEL_MIN);
        header(
            ui,
            label_width,
            &[text::GUI_COL_ITEMS],
            &COLUMNS,
            text::GUI_COL_PROBLEM,
        );
        ui.spacing_mut().item_spacing.y = 0.0;
        for issue in Issue::ALL {
            let count = issue.items(issues).len();
            let (rect, response) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW_HEIGHT), Sense::click());
            self.issue_rects.push((issue, rect));
            let visuals = ui.visuals().clone();
            let painter = ui.painter_at(rect);
            let selected = self.selected == Some(issue);
            row_background(&painter, rect, selected, response.hovered(), &visuals);
            let color = if selected {
                visuals.selection.stroke.color
            } else if count == 0 {
                visuals.weak_text_color()
            } else {
                visuals.text_color()
            };
            let font = FontId::proportional(style::BODY_SIZE);
            icons::paint(
                &painter,
                Rect::from_center_size(
                    Pos2::new(rect.left() + 14.0, rect.center().y),
                    Vec2::splat(16.0),
                ),
                issue.icon(),
                color,
            );
            painter.text(
                Pos2::new(rect.left() + 30.0, rect.center().y),
                Align2::LEFT_CENTER,
                issue.label(),
                font.clone(),
                color,
            );
            painter.text(
                Pos2::new(
                    rect.left() + label_width + COLUMNS[0] - 6.0,
                    rect.center().y,
                ),
                Align2::RIGHT_CENTER,
                format::count(count as u64),
                font,
                color,
            );
            if response.clicked() && !selected {
                self.selected = Some(issue);
                self.list.selected = None;
            }
        }
    }
}
