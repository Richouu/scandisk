//! Onglet « Âge des fichiers » : place occupée selon la date de dernière modification
//! (moins d'un mois… plus de 3 ans) et plus gros fichiers de la tranche sélectionnée.

use eframe::egui::{self, Align2, FontId, Pos2, Rect, Sense, Vec2};
use scandisk_core::analysis::largest_files_where;
use scandisk_core::categories::TypeTotal;
use scandisk_core::filter::{AgeBucket, age_stats, now_secs};
use scandisk_core::text::{self, COLON};
use scandisk_core::units::format_percent;
use scandisk_core::{NodeId, Tree, format_size};

use crate::file_list::{FileList, header, row_background};
use crate::fonts::Weighted;
use crate::format;
use crate::icons::Icon;
use crate::palette::Palette;
use crate::style;
use crate::view::{DisplayOptions, MenuState, ROW_HEIGHT, ViewAction, empty_state, percent_bar};

/// Nombre de fichiers listés pour la tranche sélectionnée.
const FILES_SHOWN: usize = 200;
/// Colonnes numériques : taille, allouée, %, fichiers.
const COLUMNS: [f32; 4] = [86.0, 86.0, 130.0, 84.0];
/// Les mêmes, resserrées, quand la liste des fichiers manque de place.
const NARROW_COLUMNS: [f32; 4] = [78.0, 78.0, 64.0, 58.0];
/// En dessous, l'en-tête du pourcentage se réduit à « % ».
const PERCENT_WHOLE: f32 = 80.0;
/// Largeur minimale du libellé de tranche, et sa largeur resserrée.
const LABEL_MIN: f32 = 200.0;
const LABEL_NARROW: f32 = 146.0;
/// Largeur que la liste des fichiers garde à droite.
const FILES_MIN: f32 = 380.0;

/// État de l'onglet.
#[derive(Default)]
pub struct AgeView {
    stats: Option<Vec<(AgeBucket, TypeTotal)>>,
    pub selected: Option<AgeBucket>,
    /// La tranche a été choisie à la main : elle reste.
    by_hand: bool,
    files: Option<Vec<NodeId>>,
    pub list: FileList,
    /// Rectangles des lignes au dernier affichage (tests).
    pub(crate) bucket_rects: Vec<(AgeBucket, Rect)>,
}

/// Tranche datée la plus ancienne qui contient des fichiers ; à défaut, celle des fichiers sans
/// date.
fn oldest(stats: &[(AgeBucket, TypeTotal)]) -> Option<AgeBucket> {
    let filled = stats.iter().filter(|(_, total)| total.files > 0);
    let (dated, undated): (Vec<_>, Vec<_>) = filled
        .map(|(bucket, _)| *bucket)
        .partition(|bucket| *bucket != AgeBucket::Unknown);
    dated.last().or(undated.last()).copied()
}

impl AgeView {
    /// L'arbre a changé : tout sera recalculé au prochain affichage.
    pub fn invalidate(&mut self) {
        self.stats = None;
        self.files = None;
    }

    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        tree: &Tree,
        opts: DisplayOptions,
        menu: MenuState,
        actions: &mut Vec<ViewAction>,
    ) {
        self.bucket_rects.clear();
        if menu.busy() {
            empty_state(
                ui,
                Icon::Clock,
                text::GUI_EMPTY_SCANNING.get(),
                Some(text::GUI_AGES_WAIT.get()),
            );
            return;
        }
        let now = now_secs();
        let stats = self
            .stats
            .get_or_insert_with(|| age_stats(tree, NodeId::ROOT, now))
            .clone();
        if stats.iter().all(|(_, total)| total.files == 0) {
            empty_state(ui, Icon::Clock, text::GUI_AGES_NONE.get(), None);
            return;
        }
        if !self.by_hand && self.files.is_none() {
            self.selected = oldest(&stats);
        }
        if self.files.is_none() {
            self.files = self.selected.map(|bucket| {
                largest_files_where(tree, NodeId::ROOT, FILES_SHOWN, opts.basis, |_, node| {
                    AgeBucket::of(node.modified_secs(), now) == bucket
                })
            });
        }

        let total_width = ui.available_width();
        let table_min = LABEL_MIN + COLUMNS.iter().sum::<f32>();
        let (columns, label_min) = if total_width >= table_min + FILES_MIN {
            (COLUMNS, LABEL_MIN)
        } else {
            (NARROW_COLUMNS, LABEL_NARROW)
        };
        let table_min = label_min + columns.iter().sum::<f32>();
        let left = (total_width * 0.5)
            .max(table_min)
            .min((total_width - FILES_MIN).max(table_min));
        let height = ui.available_height();
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(
                Vec2::new(left, height),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_width(left);
                    self.table(ui, &stats, &columns, opts);
                },
            );
            ui.separator();
            ui.vertical(|ui| match self.files.clone() {
                None => {}
                Some(files) => {
                    let label = self.selected.map(AgeBucket::label).unwrap_or_default();
                    ui.label(
                        egui::RichText::new(format!(
                            "{}{COLON}{label} ({})",
                            text::GUI_TYPES_FILES_TITLE.get(),
                            format::count(files.len() as u64)
                        ))
                        .semibold(),
                    );
                    if files.is_empty() {
                        empty_state(ui, Icon::File, text::GUI_TYPES_EMPTY.get(), None);
                    } else {
                        self.list
                            .show(ui, "ages-files", tree, &files, opts, menu, actions);
                    }
                }
            });
        });
    }

    fn table(
        &mut self,
        ui: &mut egui::Ui,
        stats: &[(AgeBucket, TypeTotal)],
        columns: &[f32; 4],
        opts: DisplayOptions,
    ) {
        let whole: u64 = stats.iter().map(|(_, t)| t.size(opts.basis)).sum();
        let label_width = ui.available_width() - columns.iter().sum::<f32>();
        header(
            ui,
            label_width,
            &[
                text::GUI_COL_SIZE.get(),
                text::GUI_COL_ALLOCATED.get(),
                if columns[2] < PERCENT_WHOLE {
                    "%"
                } else {
                    text::GUI_COL_SHARE.get()
                },
                text::GUI_COL_FILES.get(),
            ],
            columns,
            text::GUI_COL_AGE.get(),
        );
        ui.spacing_mut().item_spacing.y = 0.0;
        for &(bucket, total) in stats.iter() {
            let (rect, response) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW_HEIGHT), Sense::click());
            self.bucket_rects.push((bucket, rect));
            let visuals = ui.visuals().clone();
            let painter = ui.painter_at(rect);
            let selected = self.selected == Some(bucket);
            row_background(&painter, rect, selected, response.hovered(), &visuals);
            let color = visuals.text_color();
            let font = FontId::proportional(style::BODY_SIZE);
            let swatch = Rect::from_center_size(
                Pos2::new(rect.left() + 14.0, rect.center().y),
                Vec2::splat(10.0),
            );
            painter.rect_filled(swatch, 3.0, style::age_color(bucket));
            painter.text(
                Pos2::new(rect.left() + 28.0, rect.center().y),
                Align2::LEFT_CENTER,
                bucket.label(),
                font.clone(),
                color,
            );
            let size = total.size(opts.basis);
            let values = [
                format_size(total.logical, opts.units),
                format_size(total.allocated, opts.units),
                format_percent(size, whole),
                format::count(total.files),
            ];
            let mut x = rect.left() + label_width;
            for (i, value) in values.iter().enumerate() {
                let cell = Rect::from_min_size(
                    Pos2::new(x, rect.top()),
                    Vec2::new(columns[i], rect.height()),
                );
                x += columns[i];
                if i == 2 {
                    percent_bar(
                        &painter,
                        cell,
                        size,
                        whole,
                        Palette::of(ui),
                        style::age_color(bucket),
                    );
                }
                painter.with_clip_rect(cell).text(
                    Pos2::new(cell.right() - 6.0, cell.center().y),
                    Align2::RIGHT_CENTER,
                    value,
                    font.clone(),
                    color,
                );
            }
            if response.clicked() {
                self.by_hand = true;
            }
            if response.clicked() && !selected {
                self.selected = Some(bucket);
                self.files = None;
                self.list.selected = None;
            }
        }
    }
}
