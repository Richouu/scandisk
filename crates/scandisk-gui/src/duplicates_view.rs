//! Onglet « Doublons » : lance la recherche en arrière-plan (la lecture des fichiers ne
//! tient jamais le verrou de l'arbre), affiche la progression, puis les groupes triés par
//! place prise, dépliables, avec les actions habituelles sur chaque fichier. Les fichiers
//! personnels d'abord ; les copies des programmes ont leur propre liste.

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Instant;

use crossbeam_channel::Receiver;
use eframe::egui::{self, Align2, FontId, Pos2, Rect, Sense, Vec2};
use scandisk_core::duplicates::{
    DuplicateOptions, DuplicateProgress, DuplicateReport, collect_candidates, find_duplicates,
};
use scandisk_core::sides::{Places, Side, Why};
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
use crate::widgets::{self, elide, field, item_menu, row, whole_on_hover};
use scandisk_core::categories::category_of;

/// Largeur de la date et de l'action (« À garder » ou « Corbeille ») d'un fichier.
const DATE_WIDTH: f32 = 130.0;
/// Début du nom d'un groupe et du chemin de ses copies, après le triangle et l'icône.
const NAME_LEFT: f32 = INDENT + 8.0 + CHIP + 7.0;
const ACTION_WIDTH: f32 = 110.0;
/// Sous cette largeur, « Relancer » remplace « Relancer la recherche ».
const SHORT_BELOW: f32 = 640.0;
/// Largeur du texte et des explications avant la première recherche.
const INTRO_WIDTH: f32 = 420.0;

/// Recherche en cours.
struct Job {
    progress: Arc<DuplicateProgress>,
    cancel: CancelToken,
    result: Receiver<(DuplicateReport, Places)>,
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
    /// Liste affichée ; « Fichiers personnels » après chaque recherche.
    pub(crate) side: Side,
    /// Emplacements qui servent au tri ; `None` : ceux de ce PC, relus à chaque recherche.
    pub(crate) places: Option<Places>,
    /// « Comment se fait la recherche ? » est déplié.
    method: bool,
    expanded: HashSet<usize>,
    pub selected: Option<NodeId>,
    /// Rectangles des lignes visibles au dernier affichage (tests).
    pub(crate) row_rects: Vec<(DupRow, Rect)>,
    /// Boutons des deux listes au dernier affichage (tests).
    pub(crate) side_rects: Vec<Rect>,
}

impl Default for DuplicatesView {
    fn default() -> DuplicatesView {
        DuplicatesView {
            min_size: "1 Mio".to_string(),
            job: None,
            report: None,
            elapsed: 0.0,
            side: Side::Personal,
            places: None,
            method: false,
            expanded: HashSet::new(),
            selected: None,
            row_rects: Vec::new(),
            side_rects: Vec::new(),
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
    /// c'est lui qu'on supprime. Une copie personnelle passe avant celle d'un programme.
    pub fn other_copy(&self, tree: &Tree, id: NodeId) -> Option<NodeId> {
        let report = self.report.as_ref()?;
        let group = report
            .groups
            .iter()
            .find(|group| group.files.contains(&id))?;
        let present = report.present(tree, group);
        present.into_iter().find(|&other| other != id)
    }

    /// Un programme peut avoir besoin de ce doublon à sa place. Ce qui est déjà dans la
    /// corbeille ne sert plus à rien.
    pub fn needed(&self, id: NodeId) -> bool {
        let why = self.report.as_ref().and_then(|report| report.why(id));
        why.is_some_and(|why| why != Why::Trash)
    }

    /// Ce que vaut l'exemplaire qui resterait, s'il ne remplace pas vraiment `id` : déjà dans
    /// la corbeille, ou hors des fichiers personnels alors que `id` en est la seule copie.
    /// `forever` : `id` sera supprimé sans passer par la corbeille.
    pub fn poor_copy_left(&self, tree: &Tree, id: NodeId, forever: bool) -> Option<String> {
        let report = self.report.as_ref()?;
        let other = report.why(self.other_copy(tree, id)?);
        if report.why(id) == Some(Why::Trash) {
            return None;
        }
        let only = report.only_personal(tree, id);
        let left = match other {
            Some(Why::Trash) if forever => Some(&text::GUI_DUP_OTHER_IN_TRASH_DELETE),
            Some(Why::Trash) => Some(&text::GUI_DUP_OTHER_IN_TRASH),
            _ => only.then_some(&text::GUI_DUP_OTHER_IN_PROGRAMS),
        }?;
        Some(if only {
            format!("{} {}", text::GUI_DUP_ONLY_WARNING.get(), left.get())
        } else {
            left.get().to_owned()
        })
    }

    /// Pourquoi l'exemplaire qui resterait n'est pas un fichier personnel.
    pub fn other_why(&self, tree: &Tree, id: NodeId) -> Option<Why> {
        let other = self.other_copy(tree, id)?;
        self.report.as_ref()?.why(other)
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
        let places = self.places.clone();
        std::thread::spawn(move || {
            let report = find_duplicates(candidates, &worker_cancel, &worker_progress);
            let _ = tx.send((report, places.unwrap_or_else(Places::read)));
            ctx.request_repaint();
        });
        self.job = Some(Job {
            progress,
            cancel,
            result: rx,
            started: Instant::now(),
        });
        self.report = None;
        self.side = Side::Personal;
        self.expanded.clear();
        self.selected = None;
    }

    /// Récupère le résultat si la recherche est finie. L'arbre a pu être réanalysé en partie
    /// pendant la lecture des fichiers.
    fn poll(&mut self, tree: &Tree) {
        let Some(job) = &self.job else { return };
        if let Ok((mut report, places)) = job.result.try_recv() {
            report.refresh(tree);
            report.arrange(tree, &places);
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
        self.side_rects.clear();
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
        // Avant la première recherche : ce qu'elle fait. Ensuite, ces explications et
        // le détail des lectures passent dans l'infobulle du résumé.
        if self.report.is_none() && self.job.is_none() {
            self.opening(ui, tree);
            return;
        }
        self.controls(ui, opts, tree);
        ui.add_space(8.0);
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

    /// Avant la première recherche : ce qu'elle fait, la taille minimale et le bouton.
    fn opening(&mut self, ui: &mut egui::Ui, tree: &Tree) {
        let known = ui.scope_id().with("hauteur");
        let height: f32 = ui.data(|data| data.get_temp(known)).unwrap_or_default();
        let above = ((ui.available_height() - height) / 2.0).max(8.0);
        egui::ScrollArea::vertical()
            .id_salt("duplicates-opening")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.add_space(above);
                let content = ui.vertical_centered(|ui| {
                    let (rect, _) =
                        ui.allocate_exact_size(Vec2::splat(widgets::BADGE), Sense::hover());
                    widgets::badge(
                        ui.painter(),
                        rect.center(),
                        Icon::Duplicates,
                        Palette::of(ui),
                    );
                    ui.add_space(8.0);
                    let title = egui::RichText::new(text::GUI_DUP_READY.get());
                    ui.label(title.size(style::BODY_SIZE + 2.0).semibold());
                    ui.add_space(4.0);
                    let intro = |ui: &mut egui::Ui, text: &str| {
                        ui.scope(|ui| {
                            ui.set_max_width(INTRO_WIDTH);
                            ui.label(egui::RichText::new(text).weak());
                        });
                    };
                    intro(ui, text::GUI_DUP_READY_DETAIL.get());
                    ui.add_space(12.0);
                    aligned(ui, "chercher", icons::PRIMARY, 0.5, |ui| {
                        self.search(ui, tree, text::GUI_DUP_START.get());
                    });
                    ui.add_space(12.0);
                    aligned(ui, "methode", 24.0, 0.5, |ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        let ink = Palette::of(ui).accent_ink;
                        let (rect, _) =
                            ui.allocate_exact_size(Vec2::splat(icons::SIZE), Sense::hover());
                        ui.painter().add(triangle(rect.center(), self.method, ink));
                        let label = egui::RichText::new(text::GUI_DUP_METHOD.get()).medium();
                        let button = egui::Button::new(label.color(ink)).frame(false);
                        if ui.add(button).clicked() {
                            self.method = !self.method;
                        }
                    });
                    if self.method {
                        ui.add_space(4.0);
                        intro(ui, text::GUI_DUP_INTRO.get());
                        ui.add_space(6.0);
                        intro(ui, text::GUI_DUP_NOTE.get());
                    }
                });
                let height = content.response.rect.height();
                ui.data_mut(|data| data.insert_temp(known, height));
            });
    }

    /// Taille minimale et bouton de recherche.
    fn search(&mut self, ui: &mut egui::Ui, tree: &Tree, label: &str) {
        ui.label(text::GUI_DUP_MIN.get());
        let invalid = parse_size(&self.min_size).is_none();
        let mut edit = egui::TextEdit::singleline(&mut self.min_size).desired_width(70.0);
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
            return;
        }
        let start = ui.add_enabled_ui(!invalid, |ui| icons::primary(ui, Some(Icon::Search), label));
        if start.inner.clicked() {
            let ctx = ui.ctx().clone();
            self.start(tree, &ctx);
        }
    }

    /// Place prise par la liste affichée (détails au survol), nouvelle recherche, puis le
    /// choix de la liste.
    fn controls(&mut self, ui: &mut egui::Ui, opts: DisplayOptions, tree: &Tree) {
        let report = self.report.as_ref().filter(|_| self.job.is_none());
        let found = report.filter(|report| !report.groups.is_empty());
        let size = |report: &DuplicateReport, bytes| report.space(format_size(bytes, opts.units));
        let summary = found.map(|report| {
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
            let (_, bytes) = report.total(self.side);
            let space = format!("{} {}", size(report, bytes), self.side.copies());
            (space, detail)
        });
        let sides = found.map(|report| {
            [
                (Side::Personal, Icon::User),
                (Side::Programs, Icon::Package),
            ]
            .map(|(side, icon)| {
                let (groups, bytes) = report.total(side);
                let content = format!("{} · {}", format::count(groups as u64), size(report, bytes));
                (side, icon, content)
            })
        });
        let again = match (&self.report, ui.available_width() < SHORT_BELOW) {
            (None, _) => text::GUI_DUP_START.get(),
            (Some(_), true) => text::GUI_DUP_RESTART_SHORT.get(),
            (Some(_), false) => text::GUI_DUP_RESTART.get(),
        };
        row(ui, icons::PRIMARY, |ui| {
            let mut place = 0.0;
            if let Some((space, detail)) = summary {
                ui.label(egui::RichText::new(space).semibold());
                let (rect, response) =
                    ui.allocate_exact_size(Vec2::splat(icons::SIZE), Sense::hover());
                icons::paint(
                    ui.painter(),
                    rect,
                    Icon::Info,
                    ui.visuals().weak_text_color(),
                );
                response.on_hover_text(detail);
                place = 1.0;
            }
            aligned(ui, "relancer", icons::PRIMARY, place, |ui| {
                self.search(ui, tree, again)
            });
        });
        if let Some(sides) = sides {
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                for (side, icon, content) in sides {
                    let chosen = self.side == side;
                    let choice = icons::choice(ui, chosen, icon, side.label(), content);
                    self.side_rects.push(choice.rect);
                    if choice.clicked() {
                        self.side = side;
                        self.selected = None;
                    }
                }
            });
        }
    }

    /// Lignes de la liste affichée : ses groupes, et les fichiers des groupes dépliés.
    /// Du côté personnel, la copie la plus ancienne, sans doute l'original, est celle à
    /// garder (renvoyées à part). Aucun conseil pour les programmes : chacun garde les siennes.
    fn rows(&self, tree: &Tree, report: &DuplicateReport) -> (Vec<DupRow>, HashSet<NodeId>) {
        let mut rows = Vec::new();
        let mut keep = HashSet::new();
        for (index, group) in report.groups.iter().enumerate() {
            if report.side(group) != self.side {
                continue;
            }
            rows.push(DupRow::Group(index, report.copies(group)));
            if self.expanded.contains(&index) {
                let present = report.present(tree, group);
                if self.side == Side::Personal {
                    keep.extend(present.first());
                }
                rows.extend(present.into_iter().map(DupRow::File));
            }
        }
        (rows, keep)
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
        if report.cancelled {
            ui.colored_label(ui.visuals().warn_fg_color, text::GUI_DUP_CANCELLED.get());
        }
        if report.outdated {
            ui.colored_label(ui.visuals().warn_fg_color, text::DUP_OUTDATED.get());
        }
        if report.groups.is_empty() {
            if !report.outdated {
                crate::view::empty_state(
                    ui,
                    Icon::Check,
                    text::GUI_DUP_NONE.get(),
                    Some(text::GUI_DUP_NONE_DETAIL.get()),
                );
            }
            return;
        }
        let (rows, keep) = self.rows(tree, report);
        if rows.is_empty() {
            let (none, other) = match self.side {
                Side::Personal => (&text::GUI_DUP_NONE_PERSONAL, Side::Programs),
                Side::Programs => (&text::GUI_DUP_NONE_PROGRAMS, Side::Personal),
            };
            let detail = text::GUI_DUP_OTHER_SIDE.fill(other.label());
            crate::view::empty_state(ui, Icon::Check, none.get(), Some(&detail));
            return;
        }
        if self.side == Side::Programs {
            let palette = Palette::of(ui);
            let frame = egui::Frame::new()
                .fill(palette.accent_soft)
                .corner_radius(8)
                .inner_margin(egui::Margin::symmetric(12, 8));
            let text = text::GUI_DUP_PROGRAMS_NOTE.get();
            widgets::message(ui, frame, Icon::Info, palette.accent_ink, palette.ink, text);
            ui.add_space(6.0);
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
                let first = report.present(tree, group).first().copied();
                let name = first
                    .map(|id| tree.get(id).name().to_string_lossy().into_owned())
                    .unwrap_or_default();
                let category = first.map(|id| category_of(tree, id));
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
                let left = rect.left() + NAME_LEFT;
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
                    Pos2::new(rect.right() - ACTION_WIDTH - 8.0, rect.center().y),
                    Align2::RIGHT_CENTER,
                    summary,
                    font.clone(),
                    visuals.weak_text_color(),
                );
                painter.text(
                    right,
                    Align2::RIGHT_CENTER,
                    report.space(format_size(report.extra(group), opts.units)),
                    FontId::proportional(14.0),
                    visuals.strong_text_color(),
                );
                if response.clicked() && !self.expanded.remove(&group_index) {
                    self.expanded.insert(group_index);
                }
            }
            DupRow::File(id) => {
                let node = tree.get(id);
                let left = rect.left() + NAME_LEFT;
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
                // Pourquoi ce fichier est du côté des programmes, à la suite de son chemin ; ou
                // qu'aucune autre copie personnelle ne reste.
                let only = report.only_personal(tree, id);
                let side = report.why(id);
                let note = side.map(Why::label);
                let why = note.or(only.then(|| text::GUI_DUP_ONLY.get())).map(|note| {
                    painter.layout_no_wrap(
                        note.to_owned(),
                        FontId::proportional(style::SMALL_SIZE),
                        visuals.weak_text_color(),
                    )
                });
                let after = why.as_ref().map_or(0.0, |why| why.size().x + 8.0);
                let room = path_clip.right() - left - 8.0 - after;
                let end = painter.with_clip_rect(path_clip).text(
                    Pos2::new(left, rect.center().y),
                    Align2::LEFT_CENTER,
                    elide(&painter, &shown, &font, room),
                    font.clone(),
                    color,
                );
                if let Some(why) = why {
                    let at = Pos2::new(end.right() + 8.0, rect.center().y - why.size().y / 2.0);
                    painter.galley(at, why, visuals.weak_text_color());
                }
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
                } else if only
                    || side == Some(Why::Trash)
                    || (self.side == Side::Personal && side.is_some())
                {
                    // Seule copie personnelle, fichier déjà jeté, ou copie d'un programme dans
                    // un groupe personnel : pas de bouton direct.
                    let more = Rect::from_center_size(
                        Pos2::new(right.x - 10.0, rect.center().y),
                        Vec2::new(28.0, action.height()),
                    );
                    let more = ui.interact(more, ui.scope_id().with(("plus", id)), Sense::click());
                    more.widget_info(|| {
                        let name = text::GUI_DUP_MORE_ACTIONS.get();
                        egui::WidgetInfo::labeled(egui::Role::Button, true, name)
                    });
                    if more.hovered() {
                        painter.rect_filled(more.rect, 4.0, visuals.widgets.hovered.weak_bg_fill);
                    }
                    let icon = Rect::from_center_size(more.rect.center(), Vec2::splat(18.0));
                    icons::paint(&painter, icon, Icon::More, visuals.text_color());
                    egui::Popup::menu(&more).show(|ui| {
                        context_menu(ui, id, false, false, tree, menu, actions);
                    });
                    more.on_hover_text(text::GUI_DUP_MORE_ACTIONS.get());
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

/// Contenu placé dans la largeur restante : 0 à gauche, 0,5 au milieu, 1 à droite. Sa largeur
/// est celle de l'image précédente.
fn aligned(
    ui: &mut egui::Ui,
    salt: &str,
    height: f32,
    place: f32,
    add: impl FnOnce(&mut egui::Ui),
) {
    let id = ui.scope_id().with(salt);
    let known: Option<f32> = ui.data(|data| data.get_temp(id));
    row(ui, height, |ui| {
        let room = (ui.available_width() - known.unwrap_or_default()).max(0.0);
        ui.add_space(room * place);
        let width = row(ui, height, |ui| {
            add(ui);
            ui.min_rect().width()
        });
        if known.is_none_or(|known| (known - width).abs() > 0.5) {
            ui.data_mut(|data| data.insert_temp(id, width));
            ui.ctx().request_discard("aligned-width");
        }
    });
}
