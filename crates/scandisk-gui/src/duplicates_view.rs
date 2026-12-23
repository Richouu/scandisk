//! Onglet « Doublons » : lance la recherche en arrière-plan (la lecture des fichiers ne
//! tient jamais le verrou de l'arbre), affiche la progression, puis les groupes triés
//! par espace récupérable, dépliables, avec les actions habituelles sur chaque fichier.

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Instant;

use crossbeam_channel::Receiver;
use eframe::egui::{self, Align2, FontId, Pos2, Rect, Sense, Vec2};
use scandisk_core::duplicates::{
    DuplicateGroup, DuplicateOptions, DuplicateProgress, DuplicateReport, collect_candidates,
    find_duplicates,
};
use scandisk_core::units::parse_size;
use scandisk_core::{CancelToken, NodeId, Tree, format_size, text};

use crate::file_list::row_background;
use crate::fonts::Weighted;
use crate::format;
use crate::icons::{self, Icon};
use crate::palette::Palette;
use crate::style;
use crate::types_view::{CHIP, category_chip};
use crate::view::{
    DisplayOptions, INDENT, MenuState, ROW_HEIGHT, ViewAction, context_menu, triangle,
};
use crate::widgets::{elide, field, item_menu, row, whole_on_hover};
use scandisk_core::categories::category_of;

/// Largeur de la date et de l'action (« À garder » ou « Corbeille ») d'un fichier.
const DATE_WIDTH: f32 = 130.0;
const ACTION_WIDTH: f32 = 110.0;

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

/// Fichiers d'un groupe encore dans l'arbre, du plus ancien au plus récent.
fn present(tree: &Tree, group: &DuplicateGroup) -> Vec<NodeId> {
    let files = group.files.iter().copied();
    let mut present: Vec<NodeId> = files.filter(|&id| tree.is_attached(id)).collect();
    present.sort_by_key(|&id| tree.get(id).modified_secs().unwrap_or(i64::MAX));
    present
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

    /// Des éléments ont été retirés de l'arbre : ils quittent la sélection et le résultat.
    pub fn forget_removed(&mut self, tree: &Tree) {
        self.selected = self.selected.filter(|&id| tree.is_attached(id));
        if let Some(kept) = self.report.as_mut().and_then(|report| report.prune(tree)) {
            self.renumber(&kept);
        }
    }

    /// Une partie de l'arbre a été réanalysée : les fichiers inchangés restent dans le
    /// résultat, ceux qui ont disparu ou changé en sortent.
    pub fn rescanned(&mut self, tree: &Tree) {
        let Some(report) = self.report.as_mut() else {
            return;
        };
        let Some(kept) = report.refresh(tree) else {
            return;
        };
        self.selected = self
            .selected
            .and_then(|id| tree.current_ids(&[id]).into_iter().flatten().next())
            .filter(|id| report.groups.iter().any(|group| group.files.contains(id)));
        self.renumber(&kept);
    }

    /// Garde dépliés les mêmes groupes : `kept` donne l'ancienne position de chacun.
    fn renumber(&mut self, kept: &[usize]) {
        self.expanded = kept
            .iter()
            .enumerate()
            .filter(|(_, old)| self.expanded.contains(old))
            .map(|(new, _)| new)
            .collect();
    }

    /// Exemplaire qui resterait si `id` était supprimé : celui à garder, ou le suivant si
    /// c'est lui qu'on supprime.
    pub fn other_copy(&self, tree: &Tree, id: NodeId) -> Option<NodeId> {
        let mut groups = self.report.as_ref()?.groups.iter();
        let group = groups.find(|group| group.files.contains(&id))?;
        present(tree, group).into_iter().find(|&other| other != id)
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

    /// Récupère le résultat si la recherche est finie. L'arbre a pu être réanalysé en partie
    /// pendant la lecture des fichiers.
    fn poll(&mut self, tree: &Tree) {
        let Some(job) = &self.job else { return };
        if let Ok(mut report) = job.result.try_recv() {
            report.refresh(tree);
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
        self.poll(tree);
        if menu.busy() {
            crate::view::empty_state(
                ui,
                Icon::Clock,
                text::GUI_EMPTY_SCANNING.get(),
                Some(text::GUI_DUP_WAIT.get()),
            );
            return;
        }
        self.controls(ui, tree, opts);
        ui.add_space(8.0);
        // Avant la première recherche : ce qu'elle fait. Ensuite, ces explications et
        // le détail des lectures passent dans l'infobulle du résumé.
        if self.report.is_none() && self.job.is_none() {
            let detail = format!(
                "{}\n\n{}",
                text::GUI_DUP_INTRO.get(),
                text::GUI_DUP_NOTE.get()
            );
            crate::view::empty_state(
                ui,
                Icon::Duplicates,
                text::GUI_DUP_READY.get(),
                Some(&detail),
            );
            return;
        }
        if let Some(job) = &self.job {
            let p = job.progress.snapshot();
            let fraction = if p.total == 0 {
                0.0
            } else {
                p.done as f32 / p.total as f32
            };
            ui.label(egui::RichText::new(p.stage.label()).semibold());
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

    /// Résumé (groupes et place à gagner, détails au survol), taille minimale et bouton.
    fn controls(&mut self, ui: &mut egui::Ui, tree: &Tree, opts: DisplayOptions) {
        let summary = self
            .report
            .as_ref()
            .filter(|_| self.job.is_none())
            .map(|report| {
                let (_, groups, wasted, _) = self.rows(tree, report);
                let mut detail = format!(
                    "{}\n{}\n\n{} {}, {} {} · {}",
                    text::GUI_DUP_INTRO.get(),
                    text::GUI_DUP_NOTE.get(),
                    format::count(report.read_partial),
                    text::plural(
                        report.read_partial,
                        &text::GUI_DUP_READ_ONE,
                        &text::GUI_DUP_READ
                    ),
                    format::count(report.read_full),
                    text::GUI_DUP_READ_FULL.get(),
                    format::duration(std::time::Duration::from_secs_f64(self.elapsed))
                );
                if report.errors > 0 {
                    detail.push_str(&format!(
                        " · {} {}",
                        format::count(report.errors),
                        text::plural(
                            report.errors,
                            &text::GUI_DUP_SKIPPED_ONE,
                            &text::GUI_DUP_SKIPPED
                        )
                    ));
                }
                let space = report.space(format_size(wasted, opts.units));
                (groups, space, detail)
            });
        row(ui, icons::PRIMARY, |ui| {
            if let Some((groups, space, detail)) = summary.filter(|s| s.0 > 0) {
                ui.label(
                    egui::RichText::new(format!(
                        "{} {} · {} {}",
                        format::count(groups as u64),
                        text::plural(groups as u64, &text::GUI_DUP_GROUP, &text::GUI_DUP_GROUPS),
                        space,
                        text::GUI_DUP_RECOVERABLE.get()
                    ))
                    .semibold(),
                );
                let (rect, response) =
                    ui.allocate_exact_size(Vec2::splat(icons::SIZE), Sense::hover());
                icons::paint(
                    ui.painter(),
                    rect,
                    Icon::Info,
                    ui.visuals().weak_text_color(),
                );
                response.on_hover_text(detail);
                ui.add_space(16.0);
            }
            ui.label(text::GUI_DUP_MIN.get());
            let invalid = parse_size(&self.min_size).is_none();
            let mut edit = egui::TextEdit::singleline(&mut self.min_size).desired_width(90.0);
            if invalid {
                edit = edit.text_color(ui.visuals().error_fg_color);
            }
            let response = ui.add(field(edit));
            if invalid {
                response.on_hover_text(text::GUI_SEARCH_SIZE_INVALID.get());
            }
            if self.job.is_some() {
                if icons::button(ui, Icon::Stop, text::GUI_DUP_STOP.get()).clicked() {
                    self.stop();
                }
            } else {
                let label = if self.report.is_some() {
                    text::GUI_DUP_RESTART.get()
                } else {
                    text::GUI_DUP_START.get()
                };
                let start =
                    ui.add_enabled_ui(!invalid, |ui| icons::primary(ui, Some(Icon::Search), label));
                if start.inner.clicked() {
                    let ctx = ui.ctx().clone();
                    self.start(tree, &ctx);
                }
            }
        });
    }

    /// Lignes visibles : groupes encore valides (au moins deux fichiers présents dans
    /// l'arbre), et fichiers des groupes dépliés.
    /// Les fichiers d'un groupe vont du plus ancien au plus récent : le premier, sans
    /// doute l'original, est celui à garder (renvoyés à part).
    fn rows(
        &self,
        tree: &Tree,
        report: &DuplicateReport,
    ) -> (Vec<DupRow>, usize, u64, HashSet<NodeId>) {
        let mut rows = Vec::new();
        let mut keep = HashSet::new();
        let (mut groups, mut wasted) = (0, 0);
        for (index, group) in report.groups.iter().enumerate() {
            let present = present(tree, group);
            if present.len() < 2 {
                continue;
            }
            groups += 1;
            wasted += group.size * (present.len() as u64 - 1);
            keep.insert(present[0]);
            rows.push(DupRow::Group(index, present.len()));
            if self.expanded.contains(&index) {
                rows.extend(present.into_iter().map(DupRow::File));
            }
        }
        (rows, groups, wasted, keep)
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
        let (rows, groups, _, keep) = self.rows(tree, report);
        if report.cancelled {
            ui.colored_label(ui.visuals().warn_fg_color, text::GUI_DUP_CANCELLED.get());
        }
        if report.outdated {
            ui.colored_label(ui.visuals().warn_fg_color, text::DUP_OUTDATED.get());
        }
        if groups == 0 && report.outdated {
            return;
        }
        if groups == 0 {
            crate::view::empty_state(
                ui,
                Icon::Check,
                text::GUI_DUP_NONE.get(),
                Some(text::GUI_DUP_NONE_DETAIL.get()),
            );
            return;
        }
        ui.spacing_mut().item_spacing.y = 0.0;
        egui::ScrollArea::vertical()
            .id_salt("duplicates")
            .auto_shrink([false, false])
            .show_rows(ui, ROW_HEIGHT, rows.len(), |ui, range| {
                for index in range {
                    if let Some(&row) = rows.get(index) {
                        let kept = matches!(row, DupRow::File(id) if keep.contains(&id));
                        self.row(ui, tree, report, row, kept, opts, menu, actions);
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
        row: DupRow,
        kept: bool,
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
        row_background(&painter, rect, selected, response.hovered(), &visuals);
        let color = visuals.text_color();
        let font = FontId::proportional(style::BODY_SIZE);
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
                let category = first.map(|id| category_of(tree, id));
                let wasted = group.size * (present as u64 - 1);
                let summary = format!(
                    "{present} {} {}",
                    text::GUI_DUP_COPIES.get(),
                    format_size(group.size, opts.units)
                );
                let name_clip =
                    Rect::from_min_max(rect.min, Pos2::new(rect.right() - 340.0, rect.bottom()));
                let name_painter = painter.with_clip_rect(name_clip);
                if let Some(category) = category {
                    category_chip(
                        &name_painter,
                        Pos2::new(rect.left() + INDENT + 8.0 + CHIP / 2.0, rect.center().y),
                        category,
                    );
                }
                let left = rect.left() + INDENT + 30.0;
                let shown = elide(&name_painter, &name, &font, name_clip.right() - left);
                whole_on_hover(&response, &shown, &name);
                name_painter.text(
                    Pos2::new(left, rect.center().y),
                    Align2::LEFT_CENTER,
                    shown,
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
                    report.space(format_size(wasted, opts.units)),
                    FontId::proportional(14.0),
                    visuals.strong_text_color(),
                );
                if response.clicked() && !self.expanded.remove(&group_index) {
                    self.expanded.insert(group_index);
                }
            }
            DupRow::File(id) => {
                let node = tree.get(id);
                let left = rect.left() + 2.0 * INDENT + 8.0;
                if kept {
                    icons::paint(
                        &painter,
                        Rect::from_center_size(
                            Pos2::new(left - 12.0, rect.center().y),
                            Vec2::splat(14.0),
                        ),
                        Icon::Check,
                        Palette::from(&visuals).accent,
                    );
                }
                // Chemin relatif à l'analyse (le chemin complet est au survol).
                let path = tree.path(id);
                let shown = path.strip_prefix(tree.root_path()).unwrap_or(&path);
                let path_clip = Rect::from_min_max(
                    rect.min,
                    Pos2::new(rect.right() - ACTION_WIDTH - DATE_WIDTH, rect.bottom()),
                );
                let shown = shown.to_string_lossy();
                painter.with_clip_rect(path_clip).text(
                    Pos2::new(left, rect.center().y),
                    Align2::LEFT_CENTER,
                    elide(&painter, &shown, &font, path_clip.right() - left - 8.0),
                    font.clone(),
                    color,
                );
                painter.text(
                    Pos2::new(rect.right() - ACTION_WIDTH - 8.0, rect.center().y),
                    Align2::RIGHT_CENTER,
                    format::date(node.modified_secs()),
                    font.clone(),
                    visuals.weak_text_color(),
                );
                let action = Rect::from_min_max(
                    Pos2::new(rect.right() - ACTION_WIDTH, rect.top() + 1.0),
                    Pos2::new(rect.right() - 2.0, rect.bottom() - 1.0),
                );
                if kept {
                    let keep_label =
                        ui.interact(action, ui.scope_id().with(("garder", id)), Sense::hover());
                    painter.text(
                        right,
                        Align2::RIGHT_CENTER,
                        text::GUI_DUP_KEEP.get(),
                        font,
                        visuals.weak_text_color(),
                    );
                    keep_label.on_hover_text(text::GUI_DUP_KEEP_HINT.get());
                } else if menu.can_trash(tree, id) {
                    let trash =
                        ui.interact(action, ui.scope_id().with(("trash", id)), Sense::click());
                    if trash.hovered() {
                        painter.rect_filled(action, 4.0, visuals.widgets.hovered.weak_bg_fill);
                    }
                    let galley = painter.layout_no_wrap(
                        text::GUI_DUP_TRASH.get().to_string(),
                        font,
                        visuals.text_color(),
                    );
                    let text_pos = Pos2::new(
                        right.x - galley.size().x,
                        rect.center().y - galley.size().y / 2.0,
                    );
                    icons::paint(
                        &painter,
                        Rect::from_center_size(
                            Pos2::new(text_pos.x - 12.0, rect.center().y),
                            Vec2::splat(14.0),
                        ),
                        Icon::Trash,
                        visuals.text_color(),
                    );
                    painter.galley(text_pos, galley, visuals.text_color());
                    if trash
                        .on_hover_text(text::GUI_DUP_TRASH_HINT.get())
                        .clicked()
                    {
                        actions.push(ViewAction::Trash(id));
                    }
                }
                let response = response.on_hover_text(path.to_string_lossy());
                if response.clicked() || response.secondary_clicked() {
                    self.selected = Some(id);
                }
                if response.double_clicked() {
                    actions.push(ViewAction::ShowInTree(id));
                }
                item_menu(&response, |ui| {
                    self.selected = Some(id);
                    context_menu(ui, id, false, false, tree, menu, actions);
                });
            }
        }
    }
}
