//! Onglet « Doublons » : lance la recherche en arrière-plan (la lecture des fichiers ne
//! tient jamais le verrou de l'arbre), affiche la progression, puis les groupes triés
//! par espace récupérable, dépliables, avec les actions habituelles sur chaque fichier.

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Instant;

use crossbeam_channel::Receiver;
use eframe::egui::{self, Align2, FontId, Pos2, Rect, Sense, Vec2};
use scandisk_core::duplicates::{
    DuplicateOptions, DuplicateProgress, DuplicateReport, collect_candidates, find_duplicates,
};
use scandisk_core::units::parse_size;
use scandisk_core::{CancelToken, NodeId, Tree, format_size, text};

use crate::file_list::row_background;
use crate::format;
use crate::icons::{self, Icon};
use crate::view::{
    DisplayOptions, INDENT, MenuState, ROW_HEIGHT, ViewAction, context_menu, triangle,
};
use scandisk_core::categories::category_of;

/// Recherche en cours.
struct Job {
    progress: Arc<DuplicateProgress>,
    cancel: CancelToken,
    result: Receiver<DuplicateReport>,
    started: Instant,
}

/// Une ligne affichée : en-tête de groupe ou fichier d'un groupe déplié.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DupRow {
    /// Index du groupe, fichiers encore présents dans l'arbre.
    Group(usize, usize),
    File(NodeId),
}

/// État de l'onglet.
pub struct DuplicatesView {
    pub min_size: String,
    job: Option<Job>,
    report: Option<DuplicateReport>,
    elapsed: f64,
    expanded: HashSet<usize>,
    pub selected: Option<NodeId>,
    /// Rectangles des lignes visibles au dernier affichage (tests).
    pub(crate) row_rects: Vec<(DupRow, Rect)>,
}

impl Default for DuplicatesView {
    fn default() -> DuplicatesView {
        DuplicatesView {
            min_size: "1 Mio".to_string(),
            job: None,
            report: None,
            elapsed: 0.0,
            expanded: HashSet::new(),
            selected: None,
            row_rects: Vec::new(),
        }
    }
}

impl DuplicatesView {
    /// Onglet vide avec une taille minimale donnée (préférences).
    pub fn with_min_size(min_size: String) -> DuplicatesView {
        DuplicatesView {
            min_size,
            ..DuplicatesView::default()
        }
    }

    pub fn is_running(&self) -> bool {
        self.job.is_some()
    }

    /// Résultat de la dernière recherche terminée.
    pub fn current_report(&self) -> Option<&DuplicateReport> {
        self.report.as_ref()
    }

    /// Un élément a été retiré : il disparaît de la sélection (les groupes, eux, ne
    /// gardent à l'affichage que les fichiers encore présents dans l'arbre).
    pub fn forget(&mut self, id: NodeId) {
        if self.selected == Some(id) {
            self.selected = None;
        }
    }

    /// Démarre la recherche : relève les candidats (rapide, sous le verrou déjà pris
    /// par l'appelant), puis lit les fichiers dans un thread séparé.
    pub fn start(&mut self, tree: &Tree, ctx: &egui::Context) {
        let Some(min_size) = parse_size(&self.min_size) else {
            return;
        };
        if let Some(job) = self.job.take() {
            job.cancel.cancel();
        }
        let candidates = collect_candidates(tree, NodeId::ROOT, DuplicateOptions { min_size });
        let progress = Arc::new(DuplicateProgress::default());
        let cancel = CancelToken::new();
        let (tx, rx) = crossbeam_channel::bounded(1);
        let (worker_progress, worker_cancel, ctx) =
            (Arc::clone(&progress), cancel.clone(), ctx.clone());
        std::thread::spawn(move || {
            let report = find_duplicates(candidates, &worker_cancel, &worker_progress);
            let _ = tx.send(report);
            ctx.request_repaint();
        });
        self.job = Some(Job {
            progress,
            cancel,
            result: rx,
            started: Instant::now(),
        });
        self.report = None;
        self.expanded.clear();
        self.selected = None;
    }

    /// Récupère le résultat si la recherche est finie.
    pub fn poll(&mut self) {
        let Some(job) = &self.job else { return };
        if let Ok(report) = job.result.try_recv() {
            self.elapsed = job.started.elapsed().as_secs_f64();
            self.report = Some(report);
            self.job = None;
        }
    }

    pub fn stop(&mut self) {
        if let Some(job) = &self.job {
            job.cancel.cancel();
        }
    }

    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        tree: &Tree,
        opts: DisplayOptions,
        menu: MenuState,
        actions: &mut Vec<ViewAction>,
    ) {
        self.row_rects.clear();
        self.poll();
        ui.label(egui::RichText::new(text::GUI_DUP_INTRO).weak());
        ui.label(egui::RichText::new(text::GUI_DUP_NOTE).weak().small());
        ui.add_space(6.0);
        if menu.busy() {
            ui.label(text::GUI_DUP_WAIT);
            return;
        }
        self.controls(ui, tree);
        ui.add_space(6.0);
        if let Some(job) = &self.job {
            let p = job.progress.snapshot();
            let fraction = if p.total == 0 {
                0.0
            } else {
                p.done as f32 / p.total as f32
            };
            ui.label(egui::RichText::new(p.stage.label()).strong());
            ui.add(
                egui::ProgressBar::new(fraction)
                    .text(format!(
                        "{} / {} · {}",
                        format::count(p.done),
                        format::count(p.total),
                        format_size(p.bytes, opts.units)
                    ))
                    .desired_width(ui.available_width().min(700.0)),
            );
            return;
        }
        if let Some(report) = self.report.clone() {
            self.results(ui, tree, &report, opts, menu, actions);
        }
    }

    fn controls(&mut self, ui: &mut egui::Ui, tree: &Tree) {
        ui.horizontal(|ui| {
            ui.label(text::GUI_DUP_MIN);
            let invalid = parse_size(&self.min_size).is_none();
            let mut edit = egui::TextEdit::singleline(&mut self.min_size).desired_width(90.0);
            if invalid {
                edit = edit.text_color(ui.visuals().error_fg_color);
            }
            let response = ui.add(edit);
            if invalid {
                response.on_hover_text(text::GUI_SEARCH_SIZE_INVALID);
            }
            if self.job.is_some() {
                if icons::button(ui, Icon::Stop, text::GUI_DUP_STOP).clicked() {
                    self.stop();
                }
            } else {
                let label = if self.report.is_some() {
                    text::GUI_DUP_RESTART
                } else {
                    text::GUI_DUP_START
                };
                if icons::button_enabled(ui, !invalid, Icon::Search, label).clicked() {
                    let ctx = ui.ctx().clone();
                    self.start(tree, &ctx);
                }
            }
        });
    }

    /// Lignes visibles : groupes encore valides (au moins deux fichiers présents dans
    /// l'arbre), et fichiers des groupes dépliés.
    fn rows(&self, tree: &Tree, report: &DuplicateReport) -> (Vec<DupRow>, usize, u64) {
        let mut rows = Vec::new();
        let (mut groups, mut wasted) = (0, 0);
        for (index, group) in report.groups.iter().enumerate() {
            let present: Vec<NodeId> = group
                .files
                .iter()
                .copied()
                .filter(|&id| tree.is_attached(id))
                .collect();
            if present.len() < 2 {
                continue;
            }
            groups += 1;
            wasted += group.size * (present.len() as u64 - 1);
            rows.push(DupRow::Group(index, present.len()));
            if self.expanded.contains(&index) {
                rows.extend(present.into_iter().map(DupRow::File));
            }
        }
        (rows, groups, wasted)
    }

    fn results(
        &mut self,
        ui: &mut egui::Ui,
        tree: &Tree,
        report: &DuplicateReport,
        opts: DisplayOptions,
        menu: MenuState,
        actions: &mut Vec<ViewAction>,
    ) {
        let (rows, groups, wasted) = self.rows(tree, report);
        if report.cancelled {
            ui.colored_label(ui.visuals().warn_fg_color, text::GUI_DUP_CANCELLED);
        }
        if groups == 0 {
            ui.label(text::GUI_DUP_NONE);
        } else {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(format!(
                        "{} {} · {} {}",
                        format::count(groups as u64),
                        text::GUI_DUP_GROUPS,
                        format_size(wasted, opts.units),
                        text::GUI_DUP_RECOVERABLE
                    ))
                    .strong()
                    .size(15.0),
                );
            });
        }
        let mut detail = format!(
            "{} {}, {} {} · {}",
            format::count(report.read_partial),
            text::GUI_DUP_READ,
            format::count(report.read_full),
            text::GUI_DUP_READ_FULL,
            format::duration(std::time::Duration::from_secs_f64(self.elapsed))
        );
        if report.errors > 0 {
            detail.push_str(&format!(
                " · {} {}",
                format::count(report.errors),
                text::GUI_DUP_SKIPPED
            ));
        }
        ui.label(egui::RichText::new(detail).weak());
        if groups == 0 {
            return;
        }
        ui.label(egui::RichText::new(text::GUI_DUP_HINT).small().weak());
        ui.add_space(4.0);
        ui.spacing_mut().item_spacing.y = 0.0;
        egui::ScrollArea::vertical()
            .id_salt("duplicates")
            .auto_shrink([false, false])
            .show_rows(ui, ROW_HEIGHT, rows.len(), |ui, range| {
                for index in range {
                    if let Some(&row) = rows.get(index) {
                        self.row(ui, tree, report, index, row, opts, menu, actions);
                    }
                }
            });
    }

    #[allow(clippy::too_many_arguments)]
    fn row(
        &mut self,
        ui: &mut egui::Ui,
        tree: &Tree,
        report: &DuplicateReport,
        index: usize,
        row: DupRow,
        opts: DisplayOptions,
        menu: MenuState,
        actions: &mut Vec<ViewAction>,
    ) {
        let (rect, response) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW_HEIGHT), Sense::click());
        self.row_rects.push((row, rect));
        let visuals = ui.visuals().clone();
        let painter = ui.painter_at(rect);
        let selected = matches!(row, DupRow::File(id) if self.selected == Some(id));
        row_background(
            &painter,
            rect,
            index,
            selected,
            response.hovered(),
            &visuals,
        );
        let color = if selected {
            visuals.selection.stroke.color
        } else {
            visuals.text_color()
        };
        let font = FontId::proportional(13.5);
        let right = Pos2::new(rect.right() - 8.0, rect.center().y);
        match row {
            DupRow::Group(group_index, present) => {
                let Some(group) = report.groups.get(group_index) else {
                    return;
                };
                let expanded = self.expanded.contains(&group_index);
                painter.add(triangle(
                    Pos2::new(rect.left() + 11.0, rect.center().y),
                    expanded,
                    color,
                ));
                let first = group.files.iter().copied().find(|&id| tree.is_attached(id));
                let name = first
                    .map(|id| tree.get(id).name().to_string_lossy().into_owned())
                    .unwrap_or_default();
                let icon = first.map_or(Icon::File, |id| icons::category(category_of(tree, id)));
                let wasted = group.size * (present as u64 - 1);
                let summary = format!(
                    "{present} {} {}",
                    text::GUI_DUP_COPIES,
                    format_size(group.size, opts.units)
                );
                let name_clip =
                    Rect::from_min_max(rect.min, Pos2::new(rect.right() - 340.0, rect.bottom()));
                let name_painter = painter.with_clip_rect(name_clip);
                icons::paint(
                    &name_painter,
                    Rect::from_min_size(
                        Pos2::new(
                            rect.left() + INDENT + 8.0,
                            rect.center().y - icons::SIZE / 2.0,
                        ),
                        Vec2::splat(icons::SIZE),
                    ),
                    icon,
                    visuals.weak_text_color(),
                );
                name_painter.text(
                    Pos2::new(rect.left() + INDENT + 30.0, rect.center().y),
                    Align2::LEFT_CENTER,
                    name,
                    font.clone(),
                    color,
                );
                painter.text(
                    Pos2::new(rect.right() - 140.0, rect.center().y),
                    Align2::RIGHT_CENTER,
                    summary,
                    font.clone(),
                    visuals.weak_text_color(),
                );
                painter.text(
                    right,
                    Align2::RIGHT_CENTER,
                    format_size(wasted, opts.units),
                    FontId::proportional(14.0),
                    visuals.strong_text_color(),
                );
                if response.clicked() && !self.expanded.remove(&group_index) {
                    self.expanded.insert(group_index);
                }
            }
            DupRow::File(id) => {
                let node = tree.get(id);
                let path_clip =
                    Rect::from_min_max(rect.min, Pos2::new(rect.right() - 150.0, rect.bottom()));
                painter.with_clip_rect(path_clip).text(
                    Pos2::new(rect.left() + 2.0 * INDENT + 8.0, rect.center().y),
                    Align2::LEFT_CENTER,
                    tree.path(id).to_string_lossy(),
                    font.clone(),
                    color,
                );
                painter.text(
                    right,
                    Align2::RIGHT_CENTER,
                    format::date(node.modified_secs()),
                    font,
                    visuals.weak_text_color(),
                );
                if response.clicked() || response.secondary_clicked() {
                    self.selected = Some(id);
                }
                if response.double_clicked() {
                    actions.push(ViewAction::ShowInTree(id));
                }
                response.context_menu(|ui| {
                    self.selected = Some(id);
                    context_menu(ui, id, false, false, menu, actions);
                });
            }
        }
    }
}
