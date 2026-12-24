//! Écran « Migration », en étapes numérotées. « Avant la copie » : éléments à copier, durée
//! estimée (D4) et problèmes à régler avant de déplacer les données (chemins trop longs,
//! fichiers trop gros pour le FAT32, noms refusés par OneDrive, éléments illisibles). La copie
//! se fait hors de ScanDisk. « Après la copie » : vérification d'une copie contre la source
//! analysée (D6).

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use crossbeam_channel::Receiver;
use eframe::egui::text::CCursor;
use eframe::egui::{self, Align2, FontId, Pos2, Rect, Sense, Shape, Vec2, WidgetInfo};
use scandisk_core::analysis::sorted_children;
use scandisk_core::copy_check::{self, CopyCheck, Mismatch, Online, Refusal, Verdict};
use scandisk_core::copy_estimate::{self, CopyRate, Volume};
use scandisk_core::copy_issues::{self, CopyIssues};
use scandisk_core::{
    CancelToken, NodeId, Progress, ScanError, ScanOptions, SizeKind, Tree, format_size, scan,
    text::{self, COLON},
};

use crate::file_list::{FileList, header, row_background};
use crate::fonts::{Weight, Weighted};
use crate::format;
use crate::icons::{self, Icon};
use crate::palette::Palette;
use crate::style;
use crate::view::{
    DisplayOptions, HEADER_HEIGHT, MenuState, ROW_HEIGHT, UNKNOWN, ViewAction, context_menu,
    empty_state, triangle, unread,
};
use crate::widgets::{
    self, checkbox, elide, elide_label, elided_label, follow_focus, item_menu, whole_on_hover,
};

/// Place de la poignée de défilement de la page, à droite des tailles.
const PAGE_SCROLL: f32 = 10.0;
/// Colonne du nombre d'éléments.
const COLUMNS: [f32; 1] = [90.0];
/// Largeur minimale du libellé d'un problème.
const LABEL_MIN: f32 = 260.0;
/// Hauteur ajoutée à une ligne par le texte discret sous son libellé.
const DETAIL_HEIGHT: f32 = 17.0;
/// Éléments à cocher montrés d'abord, les plus gros ; un bouton montre les autres. Moins dans
/// une petite fenêtre.
const PICKS: usize = 8;
const PICKS_SMALL: usize = 5;
/// Hauteur sous laquelle la fenêtre est petite.
const LOW: f32 = 640.0;
/// Largeur à partir de laquelle durées et problèmes sont à droite des éléments à cocher ; part de
/// ceux-ci, et écart entre les deux.
const SIDE_BY_SIDE: f32 = 640.0;
const PICKS_PART: f32 = 0.37;
const COLUMN_GAP: f32 = 24.0;
/// Largeur à partir de laquelle les trois tuiles (volume et durées) sont côte à côte.
const TILES_ABREAST: f32 = 400.0;
const TILE_GAP: f32 = 8.0;
const VALUE_SIZE: f32 = 16.0;
/// Largeur à partir de laquelle l'étape de la copie est écrite en entier.
const WHOLE_STEPS: f32 = 640.0;
/// Problème de copie : place du triangle et de l'icône à gauche, du nombre à droite.
const ISSUE_LEFT: f32 = 58.0;
const ISSUE_RIGHT: f32 = 52.0;
const ISSUE_ICON: f32 = 38.0;
/// Mot expliqué au survol.
const FAT32: &str = "FAT32";
/// Colonnes de la date et de la taille d'un élément touché.
const DAY_WIDTH: f32 = 92.0;
const SIZE_WIDTH: f32 = 76.0;
const EMPTY_LEAST: f32 = 120.0;
/// Largeur d'un paragraphe facile à lire.
const READABLE: f32 = 680.0;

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
            Issue::LongPaths => text::COPY_LONG_PATHS.get(),
            Issue::LargeFiles => text::COPY_LARGE_FILES.get(),
            Issue::BadNames => text::COPY_BAD_NAMES.get(),
            Issue::Unreadable => text::COPY_UNREADABLE.get(),
        }
    }

    fn hint(self) -> &'static str {
        match self {
            Issue::LongPaths => text::COPY_LONG_PATHS_HINT.get(),
            Issue::LargeFiles => text::COPY_LARGE_FILES_HINT.get(),
            Issue::BadNames => text::COPY_BAD_NAMES_HINT.get(),
            Issue::Unreadable => text::COPY_UNREADABLE_HINT.get(),
        }
    }

    /// Conseil en une phrase, sous le nom.
    fn short(self) -> &'static str {
        match self {
            Issue::LongPaths => text::COPY_LONG_PATHS_SHORT.get(),
            Issue::LargeFiles => text::COPY_LARGE_FILES_SHORT.get(),
            Issue::BadNames => text::COPY_BAD_NAMES_SHORT.get(),
            Issue::Unreadable => text::COPY_UNREADABLE_SHORT.get(),
        }
    }

    /// Contrôle qui n'a rien trouvé.
    fn none(self) -> &'static str {
        match self {
            Issue::LongPaths => text::COPY_LONG_PATHS_NONE.get(),
            Issue::LargeFiles => text::COPY_LARGE_FILES_NONE.get(),
            Issue::BadNames => text::COPY_BAD_NAMES_NONE.get(),
            Issue::Unreadable => text::COPY_UNREADABLE_NONE.get(),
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

/// Problèmes trouvés, et nombre d'éléments touchés.
struct Found {
    issues: CopyIssues,
    count: usize,
}

impl Found {
    fn new(issues: CopyIssues) -> Found {
        let count = issues.count();
        Found { issues, count }
    }
}

/// Réglages de l'application dont l'écran a besoin.
pub struct Settings<'a> {
    /// Débits de l'estimation : clé USB 3 et réseau.
    pub rates: [CopyRate; 2],
    /// Options d'analyse, reprises pour analyser la copie.
    pub scan: &'a ScanOptions,
}

/// Volet de l'écran.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Pane {
    #[default]
    Before,
    After,
}

/// Vérification d'une copie en cours (analyse de la copie, puis relecture éventuelle).
struct CheckJob {
    cancel: CancelToken,
    scan: Arc<Progress>,
    /// Fichiers relus, sur `total` (relecture du contenu).
    done: Arc<AtomicU64>,
    total: Arc<AtomicU64>,
    /// Le téléchargement des fichiers en ligne a été accepté.
    download: bool,
    result: Receiver<Result<CopyCheck, ScanError>>,
}

/// Fichiers en ligne uniquement à télécharger pour comparer leur contenu avec `copy_root`, et
/// place libre si elle ne suffit pas.
struct ToDownload {
    copy_root: Option<PathBuf>,
    online: Online,
    too_little: Option<u64>,
    /// Lecture de la place libre en cours ; `None` avant la première.
    reading: Option<Receiver<Option<u64>>>,
}

impl ToDownload {
    /// Relit la place libre, dans un thread : un lecteur réseau déconnecté peut faire attendre.
    fn read_space(&mut self, tree: &Tree, ctx: &egui::Context) {
        let (tx, rx) = crossbeam_channel::bounded(1);
        let (online, ctx) = (self.online, ctx.clone());
        let (source, copy) = (tree.root_path().to_path_buf(), self.copy_root.clone());
        std::thread::spawn(move || {
            let _ = tx.send(online.too_little_space(&source, copy.as_deref()));
            ctx.request_repaint();
        });
        self.reading = Some(rx);
    }

    /// Prend la dernière lecture finie, et en lance une première s'il n'y en a pas eu.
    fn follow_space(&mut self, tree: &Tree, ctx: &egui::Context) {
        match &self.reading {
            None => self.read_space(tree, ctx),
            Some(reading) => {
                if let Ok(too_little) = reading.try_recv() {
                    self.too_little = too_little;
                }
            }
        }
    }

    /// Libellé de la case, avec « {size} » à remplacer.
    fn label(&self) -> String {
        let files = self.online.files;
        text::plural(
            files,
            &text::GUI_CHECK_DOWNLOAD_ONE,
            &text::GUI_CHECK_DOWNLOAD,
        )
        .replace("{n}", &format::count(files))
    }
}

/// Lignes de résultat affichées au plus par type d'écart.
const CHECK_ROWS_SHOWN: usize = 1000;

fn mismatch_icon(kind: Mismatch) -> Icon {
    match kind {
        Mismatch::Missing => Icon::Close,
        Mismatch::Link => Icon::Link,
        Mismatch::Extra => Icon::Copy,
        Mismatch::Size => Icon::Ruler,
        Mismatch::Date => Icon::Clock,
        Mismatch::Content => Icon::File,
        Mismatch::Unreadable => Icon::Shield,
        Mismatch::TooDeep => Icon::Info,
        Mismatch::Case => Icon::Compare,
        Mismatch::Unicode => Icon::Compare,
        Mismatch::Online => Icon::Globe,
    }
}

/// État de l'écran.
#[derive(Default)]
pub struct MigrationView {
    pub pane: Pane,
    /// Dossier de la copie à vérifier, et option de relecture du contenu.
    pub copy_root: Option<PathBuf>,
    pub verify_content: bool,
    /// Fichiers en ligne uniquement téléchargés pour comparer leur contenu ; jamais d'office.
    pub download: bool,
    to_download: Option<ToDownload>,
    /// La dernière vérification avait plus à télécharger que la taille acceptée.
    more_to_download: bool,
    check_job: Option<CheckJob>,
    /// Dernière vérification : copie vérifiée et résultat (ou erreur, mise en texte à
    /// l'affichage, dans la langue de ce moment).
    pub check: Option<(PathBuf, Result<CopyCheck, ScanError>)>,
    pub check_selected: Option<Mismatch>,
    /// Le résultat vient d'arriver : la page défile jusqu'à lui au prochain affichage.
    check_arrived: bool,
    /// Lignes des types d'écart au dernier affichage (tests).
    pub(crate) mismatch_rects: Vec<(Mismatch, Rect)>,
    /// Problèmes de toute l'analyse, et des seuls éléments cochés.
    issues: Option<Found>,
    checked_issues: Option<Found>,
    /// Problèmes des éléments décochés affichés aussi.
    pub(crate) all_issues: bool,
    /// Éléments de la racine décochés dans l'estimation de la copie.
    excluded: HashSet<NodeId>,
    /// Tous les éléments à cocher sont montrés, pas seulement les plus gros.
    pub(crate) all_picks: bool,
    /// Élément qui prend le clavier à la prochaine image.
    focus_pick: Option<NodeId>,
    /// Lignes à cocher au dernier affichage (tests).
    pub(crate) pick_rects: Vec<(NodeId, Rect)>,
    /// Problème déplié ; le premier l'est à l'ouverture.
    pub selected: Option<Issue>,
    first_unfolded: bool,
    /// Élément choisi parmi ceux du problème déplié.
    pub list: FileList,
    /// Rectangles des lignes et du nombre au dernier affichage (tests).
    pub(crate) issue_rects: Vec<(Issue, Rect)>,
    pub(crate) count_rect: Option<Rect>,
}

impl MigrationView {
    /// L'arbre a changé : tout sera recalculé au prochain affichage.
    pub fn invalidate(&mut self) {
        self.issues = None;
        self.checked_issues = None;
        self.all_issues = false;
        self.excluded.clear();
        self.all_picks = false;
        self.focus_pick = None;
        self.check = None;
        self.forget_download();
    }

    fn forget_download(&mut self) {
        self.download = false;
        self.to_download = None;
        self.more_to_download = false;
    }

    /// Fichiers à télécharger : ceux que la dernière vérification a laissés, sinon ceux de
    /// l'analyse d'origine, la copie n'étant pas encore connue.
    fn online_files(&mut self, tree: &Tree) -> &mut ToDownload {
        if self
            .to_download
            .as_ref()
            .is_some_and(|known| known.copy_root != self.copy_root)
        {
            self.forget_download();
        }
        let (copy_root, check) = (&self.copy_root, &self.check);
        self.to_download.get_or_insert_with(|| {
            let left = check
                .as_ref()
                .filter(|(root, _)| Some(root) == copy_root.as_ref())
                .and_then(|(_, result)| result.as_ref().ok())
                .map(|check| Online::among(&check.online))
                .filter(|online| online.files > 0);
            let online = left.unwrap_or_else(|| Online::in_source(tree));
            ToDownload {
                copy_root: copy_root.clone(),
                online,
                too_little: None,
                reading: None,
            }
        })
    }

    /// Le téléchargement est demandé, mais la place manque.
    pub(crate) fn download_blocked(&mut self, tree: &Tree) -> bool {
        self.verify_content && self.download && self.online_files(tree).too_little.is_some()
    }

    /// Comme si le disque était plein à la dernière lecture.
    #[cfg(test)]
    pub(crate) fn pretend_full(&mut self, tree: &Tree) {
        let found = self.online_files(tree);
        found.too_little = Some(0);
        found.reading = Some(crossbeam_channel::never());
    }

    /// Lance la vérification de `copy_root` contre `tree` (la source) : la copie est
    /// analysée, confrontée à la source, puis son contenu relu si demandé, dans un thread.
    pub fn start_check(&mut self, tree: &Tree, options: ScanOptions, ctx: &egui::Context) {
        let Some(copy_root) = self.copy_root.clone() else {
            return;
        };
        self.stop_check();
        let online = self.online_files(tree).online;
        let download = self.verify_content
            && self.download
            && online.files > 0
            && !self.download_blocked(tree);
        let agreed = download.then(|| online.bytes());
        self.more_to_download = false;
        let (cancel, scan_progress) = (CancelToken::new(), Arc::new(Progress::new()));
        let (done, total) = (Arc::new(AtomicU64::new(0)), Arc::new(AtomicU64::new(0)));
        let (tx, rx) = crossbeam_channel::bounded(1);
        let worker = (
            cancel.clone(),
            Arc::clone(&scan_progress),
            Arc::clone(&done),
            Arc::clone(&total),
        );
        let source = tree.clone();
        let content = self.verify_content;
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let (cancel, progress, done, total) = worker;
            let result = scan(&copy_root, &options, &cancel, &progress).map(|outcome| {
                let (mut check, same) = copy_check::check(&source, &outcome.tree);
                if content {
                    let candidates = copy_check::content_candidates(&check, &same);
                    total.store(candidates as u64, Ordering::Relaxed);
                    copy_check::compare_contents(
                        &mut check,
                        &same,
                        source.root_path(),
                        &copy_root,
                        agreed,
                        &cancel,
                        &done,
                    );
                }
                check
            });
            if !cancel.is_cancelled() {
                let _ = tx.send(result);
            }
            ctx.request_repaint();
        });
        self.check_job = Some(CheckJob {
            cancel,
            scan: scan_progress,
            done,
            total,
            download,
            result: rx,
        });
        self.check = None;
        self.check_selected = None;
    }

    pub fn stop_check(&mut self) {
        if let Some(job) = self.check_job.take() {
            job.cancel.cancel();
        }
    }

    /// Récupère le résultat si la vérification est finie.
    pub fn poll_check(&mut self) {
        let Some(job) = &self.check_job else { return };
        if let Ok(result) = job.result.try_recv() {
            let root = self.copy_root.clone().unwrap_or_default();
            self.check_selected = result
                .as_ref()
                .ok()
                .and_then(|check| check.kinds().find(|&kind| !check.items(kind).is_empty()));
            let check = result.as_ref().ok();
            self.more_to_download =
                check.is_some_and(|check| check.refused == Some(Refusal::Larger));
            // Accord non utilisé en entier : à redonner pour ce qui reste.
            self.download &= !(job.download && check.is_some_and(|check| !check.online.is_empty()));
            self.to_download = None;
            self.check = Some((root, result));
            self.check_arrived = true;
            self.check_job = None;
        }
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
        settings: Settings,
        menu: MenuState,
        actions: &mut Vec<ViewAction>,
    ) {
        self.issue_rects.clear();
        self.pick_rects.clear();
        self.list.rects.clear();
        self.mismatch_rects.clear();
        self.poll_check();
        if menu.busy() {
            empty_state(
                ui,
                Icon::Move,
                text::GUI_EMPTY_SCANNING.get(),
                Some(text::GUI_COPY_WAIT.get()),
            );
            return;
        }
        self.steps(ui);
        ui.add_space(6.0);
        let view = ui.available_height();
        egui::ScrollArea::vertical()
            .id_salt(("migration", self.pane == Pane::After))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_max_width(ui.available_width() - PAGE_SCROLL);
                if self.pane == Pane::After {
                    self.verification(ui, view, tree, opts, settings.scan);
                } else {
                    self.preparation(ui, tree, opts, settings.rates, menu, actions);
                }
                follow_focus(ui);
            });
    }

    /// Étapes dans l'ordre : les deux volets de ScanDisk, et entre eux la copie, faite ailleurs.
    fn steps(&mut self, ui: &mut egui::Ui) {
        let copy = if ui.available_width() < WHOLE_STEPS {
            text::GUI_MIGRATION_COPY_SHORT.get()
        } else {
            text::GUI_MIGRATION_COPY.get()
        };
        let muted = ui.visuals().weak_text_color();
        let place = |ui: &mut egui::Ui| {
            let side = Vec2::splat(icons::SIZE + 2.0);
            ui.allocate_exact_size(side, Sense::hover()).0
        };
        ui.horizontal_wrapped(|ui| {
            let before = self.pane == Pane::Before;
            if icons::step(ui, before, "1", text::GUI_MIGRATION_BEFORE.get()).clicked() {
                self.pane = Pane::Before;
            }
            let arrow = place(ui);
            icons::paint(ui.painter(), arrow, Icon::Next, muted);
            let number = place(ui);
            icons::paint_number(ui, number.center(), "2", false);
            ui.label(egui::RichText::new(copy).weak());
            let arrow = place(ui);
            icons::paint(ui.painter(), arrow, Icon::Next, muted);
            if icons::step(ui, !before, "3", text::GUI_MIGRATION_AFTER.get()).clicked() {
                self.pane = Pane::After;
            }
        });
    }

    /// Volet « Avant la copie » : éléments à copier, puis durées et problèmes, à leur droite si
    /// la place le permet.
    fn preparation(
        &mut self,
        ui: &mut egui::Ui,
        tree: &Tree,
        opts: DisplayOptions,
        rates: [CopyRate; 2],
        menu: MenuState,
        actions: &mut Vec<ViewAction>,
    ) {
        let width = ui.available_width();
        if width < SIDE_BY_SIDE {
            self.picks(ui, tree, opts);
            ui.add_space(14.0);
            self.estimate(ui, tree, opts, rates);
            self.problems(ui, tree, opts, menu, actions);
            return;
        }
        let picks = ((width - COLUMN_GAP) * PICKS_PART).round();
        let column = egui::Layout::top_down(egui::Align::Min);
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(Vec2::new(picks, 0.0), column, |ui| {
                ui.set_width(picks);
                self.picks(ui, tree, opts);
            });
            ui.add_space(COLUMN_GAP - ui.spacing().item_spacing.x);
            let rest = ui.available_width();
            ui.allocate_ui_with_layout(Vec2::new(rest, 0.0), column, |ui| {
                ui.set_width(rest);
                self.estimate(ui, tree, opts, rates);
                self.problems(ui, tree, opts, menu, actions);
            });
        });
    }

    /// Éléments de la racine à cocher, les plus gros d'abord.
    fn picks(&mut self, ui: &mut egui::Ui, tree: &Tree, opts: DisplayOptions) {
        let children = sorted_children(tree, NodeId::ROOT, SizeKind::Logical);
        ui.label(egui::RichText::new(text::GUI_ESTIMATE_TITLE.get()).semibold());
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            if icons::plain(ui, text::GUI_ESTIMATE_ALL.get()).clicked() {
                self.excluded.clear();
                self.checked_issues = None;
            }
            if icons::plain(ui, text::GUI_ESTIMATE_NONE.get()).clicked() {
                self.excluded = children.iter().copied().collect();
                self.checked_issues = None;
            }
        });
        ui.add_space(4.0);
        let window = ui.ctx().content_rect().size();
        let first = if window.x < widgets::SMALL || window.y < LOW {
            PICKS_SMALL
        } else {
            PICKS
        };
        let shown = if self.all_picks || children.len() <= first + 2 {
            children.len()
        } else {
            first
        };
        for &id in &children[..shown] {
            self.pick(ui, tree, id, opts);
        }
        if shown < children.len() {
            ui.add_space(4.0);
            let more = text::GUI_ESTIMATE_MORE.fill(format::count((children.len() - shown) as u64));
            if icons::plain(ui, more).clicked() {
                self.all_picks = true;
                // Le bouton disparaît : le clavier passe au premier élément ajouté.
                self.focus_pick = Some(children[shown]);
            }
        }
    }

    /// Un élément à cocher : son nom, coupé si la place manque, et sa taille.
    fn pick(&mut self, ui: &mut egui::Ui, tree: &Tree, id: NodeId, opts: DisplayOptions) {
        let node = tree.get(id);
        let name = node.name().to_string_lossy();
        let mut checked = !self.excluded.contains(&id);
        let font = FontId::proportional(style::BODY_SIZE);
        let size = ui.painter().layout_no_wrap(
            format_size(node.logical, opts.units),
            font.clone(),
            ui.visuals().weak_text_color(),
        );
        let spacing = ui.spacing();
        let taken = spacing.icon_width + spacing.icon_spacing + size.size().x + 12.0;
        let shown = elide(ui.painter(), &name, &font, ui.available_width() - taken);
        let response = ui
            .horizontal(|ui| {
                let response = checkbox(ui, &mut checked, shown.as_str());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(size);
                });
                response
            })
            .inner;
        if shown != name {
            let role = egui::Role::CheckBox;
            response.widget_info(|| WidgetInfo::selected(role, true, checked, name.as_ref()));
            whole_on_hover(&response, &shown, &name);
        }
        self.pick_rects.push((id, response.rect));
        if self.focus_pick.take_if(|pick| *pick == id).is_some() {
            response.request_focus();
        }
        if response.changed() {
            self.checked_issues = None;
            if checked {
                self.excluded.remove(&id);
            } else {
                self.excluded.insert(id);
            }
        }
    }

    /// Volume choisi et durée de copie estimée pour chaque support, puis d'où viennent ces durées.
    fn estimate(&self, ui: &mut egui::Ui, tree: &Tree, opts: DisplayOptions, rates: [CopyRate; 2]) {
        let chosen = self.chosen(tree);
        let rates = [
            (text::GUI_ESTIMATE_USB.get(), rates[0]),
            (text::GUI_ESTIMATE_NETWORK.get(), rates[1]),
        ];
        let [usb, network] = rates.map(|(label, rate)| {
            let time = copy_estimate::format_copy_time(rate.duration(chosen));
            (label, time)
        });
        let size = format_size(chosen.bytes, opts.units);
        tiles(
            ui,
            &[(text::GUI_ESTIMATE_SELECTION.get(), size), usb, network],
        );
        ui.add_space(2.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let note = format!(
                "{}\u{a0}{} {} {}\u{a0}{}. {}",
                format::count(chosen.files),
                text::plural(chosen.files, &text::FILE_ONE, &text::GUI_ESTIMATE_FILES),
                text::GUI_ESTIMATE_AND.get(),
                format::count(chosen.dirs),
                text::plural(chosen.dirs, &text::DIR_ONE, &text::GUI_ESTIMATE_DIRS),
                text::GUI_ESTIMATE_NOTE.get(),
            );
            ui.label(egui::RichText::new(note).weak().small());
            let (rect, response) = ui.allocate_exact_size(Vec2::splat(icons::SIZE), Sense::hover());
            icons::paint(
                ui.painter(),
                rect,
                Icon::Info,
                ui.visuals().weak_text_color(),
            );
            response.on_hover_ui(|ui| {
                for (label, rate) in rates {
                    ui.label(format!(
                        "{label}{COLON}{} {}, {} {}",
                        copy_estimate::format_number(rate.mb_per_s),
                        text::GUI_ESTIMATE_MB_S.get(),
                        copy_estimate::format_number(rate.ms_per_file),
                        text::GUI_ESTIMATE_MS_FILE.get(),
                    ));
                }
                ui.label(egui::RichText::new(text::GUI_ESTIMATE_HINT.get()).weak());
            });
        });
    }

    /// Problèmes des éléments cochés, ou de toute l'analyse à la demande. Le plus fréquent
    /// d'abord ; un clic en déplie un sur ses éléments.
    fn problems(
        &mut self,
        ui: &mut egui::Ui,
        tree: &Tree,
        opts: DisplayOptions,
        menu: MenuState,
        actions: &mut Vec<ViewAction>,
    ) {
        let all = self.issues.take();
        let all = all.unwrap_or_else(|| Found::new(copy_issues::find(tree, NodeId::ROOT)));
        let checked = self.checked_issues.take();
        let checked =
            checked.unwrap_or_else(|| Found::new(all.issues.without(tree, &self.excluded)));
        let shown = if self.all_issues { &all } else { &checked };
        let mut switch = false;
        ui.add_space(4.0);
        ui.scope(|ui| {
            let hidden = all.count > checked.count;
            let height = ui.spacing().interact_size.y;
            if hidden {
                ui.spacing_mut().interact_size.y = icons::BUTTON;
            }
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().interact_size.y = height;
                ui.label(egui::RichText::new(text::GUI_COPY_TITLE.get()).semibold());
                if shown.count > 0 {
                    self.count_rect = Some(count_pill(ui, shown.count as u64));
                }
                if !hidden {
                    return;
                }
                let label = if self.all_issues {
                    text::GUI_COPY_SEE_CHECKED.get().to_owned()
                } else {
                    text::GUI_COPY_SEE_ALL.fill(format::count(all.count as u64))
                };
                // À droite du titre, ou juste dessous si la place manque.
                let font = egui::TextStyle::Button.resolve(ui.style());
                let ink = ui.visuals().text_color();
                let galley = ui.painter().layout_no_wrap(label.clone(), font, ink);
                let width = galley.size().x + 2.0 * ui.spacing().button_padding.x + 2.0;
                let room = ui.available_size_before_wrap().x - width;
                if room >= 0.0 {
                    ui.add_space(room);
                } else {
                    ui.end_row();
                }
                // Même place pour le clavier, quel que soit le nombre de lignes en dessous.
                ui.push_id("all-issues", |ui| {
                    switch = icons::plain(ui, label).clicked()
                });
            });
        });
        ui.add_space(4.0);
        if shown.count == 0 {
            let none = if all.count == 0 {
                &text::GUI_COPY_NONE
            } else {
                &text::GUI_COPY_NONE_CHECKED
            };
            passed(ui, none.get());
            if all.count == 0 {
                let detail = text::GUI_COPY_NONE_DETAIL.get();
                ui.label(egui::RichText::new(detail).weak().small());
            }
        } else {
            let mut order = Issue::ALL;
            order.sort_by_key(|issue| std::cmp::Reverse(issue.items(&shown.issues).len()));
            if !std::mem::replace(&mut self.first_unfolded, true) {
                self.selected = Some(order[0]);
            }
            for issue in order {
                let items = issue.items(&shown.issues);
                if items.is_empty() {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    passed(ui, issue.none());
                    continue;
                }
                let open = self.selected == Some(issue);
                let response = issue_row(ui, issue, items.len() as u64, open);
                self.issue_rects.push((issue, response.rect));
                if response.clicked() {
                    self.selected = (!open).then_some(issue);
                    self.list.selected = None;
                }
                if open {
                    self.touched(ui, tree, issue, items, opts, menu, actions);
                }
            }
        }
        self.all_issues ^= switch;
        self.issues = Some(all);
        self.checked_issues = Some(checked);
    }

    /// Problème déplié : le conseil complet, puis chaque élément avec sa date et sa taille.
    /// Seules les lignes visibles sont dessinées.
    #[allow(clippy::too_many_arguments)]
    fn touched(
        &mut self,
        ui: &mut egui::Ui,
        tree: &Tree,
        issue: Issue,
        items: &[NodeId],
        opts: DisplayOptions,
        menu: MenuState,
        actions: &mut Vec<ViewAction>,
    ) {
        let margin = egui::Margin {
            left: ISSUE_LEFT as i8,
            right: 10,
            top: 2,
            bottom: 2,
        };
        egui::Frame::new().inner_margin(margin).show(ui, |ui| {
            ui.label(egui::RichText::new(issue.hint()).weak().small());
        });
        let size = Vec2::new(ui.available_width(), items.len() as f32 * ROW_HEIGHT);
        let (area, _) = ui.allocate_exact_size(size, Sense::hover());
        let seen = ui.clip_rect();
        let line = |y: f32| ((y - area.top()) / ROW_HEIGHT).max(0.0) as usize;
        // Une ligne de plus de chaque côté, pour que le clavier l'atteigne.
        let first = line(seen.top()).saturating_sub(1);
        let end = (line(seen.bottom()) + 2).min(items.len());
        for (index, &id) in items.iter().enumerate().take(end).skip(first) {
            let top = area.top() + index as f32 * ROW_HEIGHT;
            let rect = Rect::from_min_size(
                Pos2::new(area.left(), top),
                Vec2::new(area.width(), ROW_HEIGHT),
            );
            self.touched_row(ui, tree, id, rect, opts, menu, actions);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn touched_row(
        &mut self,
        ui: &mut egui::Ui,
        tree: &Tree,
        id: NodeId,
        rect: Rect,
        opts: DisplayOptions,
        menu: MenuState,
        actions: &mut Vec<ViewAction>,
    ) {
        let response = ui.interact(rect, ui.scope_id().with(("touched", id)), Sense::click());
        self.list.rects.push((id, rect));
        let node = tree.get(id);
        let path = tree.path(id);
        let name = path.strip_prefix(tree.root_path()).unwrap_or(&path);
        let name = name.to_string_lossy();
        let day = format::short_day(node.modified_secs());
        let size = if unread(tree, id) {
            UNKNOWN.to_owned()
        } else {
            format_size(node.logical, opts.units)
        };
        response.widget_info(|| {
            WidgetInfo::labeled(egui::Role::Button, true, format!("{name}, {day}, {size}"))
        });
        let visuals = ui.visuals().clone();
        let painter = ui.painter_at(rect);
        let selected = self.list.selected == Some(id);
        row_background(&painter, rect, selected, response.hovered(), &visuals);
        let (middle, weak) = (rect.center().y, visuals.weak_text_color());
        let icon = if node.is_dir() {
            Icon::Folder
        } else {
            Icon::File
        };
        let left = rect.left() + ISSUE_LEFT;
        let place = Rect::from_center_size(Pos2::new(left, middle), Vec2::splat(icons::SIZE));
        icons::paint(&painter, place, icon, weak);
        let font = FontId::proportional(style::BODY_SIZE);
        let right = rect.right() - 10.0;
        let end = right - SIZE_WIDTH - DAY_WIDTH;
        let left = left + 15.0;
        painter.text(
            Pos2::new(left, middle),
            Align2::LEFT_CENTER,
            elide(&painter, &name, &font, end - left),
            font.clone(),
            visuals.text_color(),
        );
        for (at, value) in [(right - SIZE_WIDTH, day), (right, size)] {
            let align = Align2::RIGHT_CENTER;
            painter.text(Pos2::new(at, middle), align, value, font.clone(), weak);
        }
        let response = response.on_hover_text(path.to_string_lossy());
        if response.clicked() || response.secondary_clicked() {
            self.list.selected = Some(id);
        }
        if response.double_clicked() {
            actions.push(ViewAction::ShowInTree(id));
        }
        item_menu(&response, |ui| {
            self.list.selected = Some(id);
            context_menu(ui, id, false, false, tree, menu, actions);
        });
    }

    /// Volet « Après la copie » : choix de la copie, option du contenu, vérification et
    /// écarts trouvés.
    fn verification(
        &mut self,
        ui: &mut egui::Ui,
        view: f32,
        tree: &Tree,
        opts: DisplayOptions,
        scan_options: &ScanOptions,
    ) {
        ui.add_space(6.0);
        ui.label(egui::RichText::new(text::GUI_CHECK_TITLE.get()).semibold());
        ui.add_space(4.0);
        ui.scope(|ui| {
            ui.set_max_width(ui.available_width().min(READABLE));
            let intro = text::GUI_CHECK_INTRO.get();
            let (start, end) = intro.split_once("{}").unwrap_or((intro, ""));
            let muted = ui.visuals().weak_text_color();
            let part = |text: &str, weight: Weight, color| {
                let font = weight.font(style::BODY_SIZE);
                (text.to_owned(), egui::TextFormat::simple(font, color))
            };
            let mut job = egui::text::LayoutJob::default();
            for (text, format) in [
                part(start, Weight::Regular, muted),
                part(
                    text::GUI_CHECK_WHOLE.get(),
                    Weight::SemiBold,
                    ui.visuals().text_color(),
                ),
                part(end, Weight::Regular, muted),
            ] {
                job.append(&text, 0.0, format);
            }
            ui.label(job);
        });
        ui.add_space(6.0);
        let running = self.check_job.is_some();
        ui.horizontal(|ui| {
            if icons::button_enabled(ui, !running, Icon::FolderOpen, text::GUI_CHECK_PICK.get())
                .clicked()
            {
                if let Some(path) = rfd::FileDialog::new().pick_folder() {
                    self.copy_root = Some(path);
                }
            }
            let shown = self
                .copy_root
                .as_ref()
                .map_or(text::GUI_CHECK_NO_COPY.get().to_string(), |p| {
                    p.display().to_string()
                });
            let color = if self.copy_root.is_some() {
                ui.visuals().text_color()
            } else {
                ui.visuals().weak_text_color()
            };
            elided_label(ui, &shown, color, ui.available_width());
        });
        ui.add_enabled_ui(!running, |ui| {
            let label = text::GUI_CHECK_CONTENT.get();
            let hint = text::GUI_CHECK_CONTENT_HINT.get();
            checkbox(ui, &mut self.verify_content, label);
            let spacing = ui.spacing();
            let margin = egui::Margin {
                left: (spacing.icon_width + spacing.icon_spacing) as i8,
                ..egui::Margin::ZERO
            };
            egui::Frame::new().inner_margin(margin).show(ui, |ui| {
                ui.label(egui::RichText::new(hint).weak().small());
                if self.verify_content {
                    self.download_choice(ui, tree, opts);
                }
            });
        });
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if running {
                if icons::button(ui, Icon::Stop, text::GUI_CHECK_STOP.get()).clicked() {
                    self.stop_check();
                }
            } else {
                let ready = self.copy_root.is_some() && !self.download_blocked(tree);
                let run = ui.add_enabled_ui(ready, |ui| {
                    icons::primary(ui, Some(Icon::Check), text::GUI_CHECK_RUN.get())
                });
                if run.inner.clicked() {
                    self.start_check(tree, scan_options.clone(), ui.ctx());
                }
            }
        });
        ui.add_space(6.0);
        if let Some(job) = &self.check_job {
            let total = job.total.load(Ordering::Relaxed);
            let status = if total == 0 {
                let p = job.scan.snapshot();
                format!(
                    "{}{COLON}{} {}",
                    text::GUI_CHECK_SCANNING.get(),
                    format::count(p.files + p.dirs),
                    text::plural(p.files + p.dirs, &text::ITEM_ONE, &text::GUI_CHECK_ITEMS)
                )
            } else {
                format!(
                    "{}{COLON}{} / {}",
                    text::GUI_CHECK_READING.get(),
                    format::count(job.done.load(Ordering::Relaxed)),
                    format::count(total)
                )
            };
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(status);
            });
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(200));
            return;
        }
        let Some((copy_root, result)) = &self.check else {
            return;
        };
        let copy_root = &copy_root.clone();
        let arrived = std::mem::take(&mut self.check_arrived);
        let check = match result {
            Ok(check) => check.clone(),
            Err(error) => {
                let failed = ui.label(
                    egui::RichText::new(format!("{}{COLON}{error}", text::GUI_CHECK_FAILED.get()))
                        .color(ui.visuals().error_fg_color),
                );
                if arrived {
                    failed.scroll_to_me(Some(egui::Align::Max));
                }
                return;
            }
        };
        let palette = Palette::of(ui);
        let warning = &palette.warning;
        let (icon, strong, ink) = match check.verdict() {
            Verdict::Complete => (Icon::Check, palette.good, palette.good),
            Verdict::Partial => (Icon::Info, palette.accent_ink, palette.accent_ink),
            Verdict::Incomplete => (Icon::Alert, warning.strong, warning.ink),
        };
        let title = ui.horizontal_top(|ui| {
            let (rect, _) = ui.allocate_exact_size(Vec2::splat(icons::SIZE), Sense::hover());
            icons::paint(ui.painter(), rect, icon, strong);
            let title = egui::RichText::new(check.title()).semibold().color(ink);
            ui.add(egui::Label::new(title).wrap());
        });
        if arrived {
            title.response.scroll_to_me(Some(egui::Align::Min));
        }
        ui.label(
            egui::RichText::new(copy_root.display().to_string())
                .weak()
                .small(),
        );
        if let Some(mut note) = check.online_note() {
            if self.verify_content && self.copy_root.as_ref() == Some(copy_root) {
                let label = self.online_files(tree).label().replace(" ({size})", "");
                let place = text::GUI_CHECK_DOWNLOAD_WHERE
                    .get()
                    .replace("{box}", &label);
                note.push(' ');
                note.push_str(&place.replace("{run}", text::GUI_CHECK_RUN.get()));
            }
            ui.add(egui::Label::new(note).wrap());
        }
        ui.add_space(6.0);
        if check.is_identical() {
            lower(ui, view, EMPTY_LEAST, |ui| {
                empty_state(ui, Icon::Check, text::GUI_CHECK_IDENTICAL.get(), None);
            });
            return;
        }
        let least = HEADER_HEIGHT + (check.kinds().count() + 1) as f32 * ROW_HEIGHT;
        lower(ui, view, least, |ui| self.mismatches(ui, &check, opts));
    }

    /// Sous l'option du contenu, s'il y a des fichiers en ligne uniquement : les télécharger ou non.
    fn download_choice(&mut self, ui: &mut egui::Ui, tree: &Tree, opts: DisplayOptions) {
        let found = self.online_files(tree);
        if found.online.files == 0 {
            return;
        }
        let size = |bytes| format_size(bytes, opts.units);
        let label = found.label().replace("{size}", &size(found.online.bytes()));
        ui.add_space(4.0);
        let ticked = checkbox(ui, &mut self.download, label).changed();
        // De la place a pu être libérée entre-temps.
        let back = ui.input(|input| {
            let focused = |event: &egui::Event| matches!(event, egui::Event::WindowFocused(true));
            input.events.iter().any(focused)
        });
        let found = self.online_files(tree);
        if ticked || back {
            found.read_space(tree, ui.ctx());
        }
        found.follow_space(tree, ui.ctx());
        let too_little = found.too_little;
        let hint = text::GUI_CHECK_DOWNLOAD_HINT.get();
        ui.label(egui::RichText::new(hint).weak().small());
        let tint = &Palette::of(ui).warning;
        let space = too_little.map(|free| {
            let space = text::GUI_CHECK_DOWNLOAD_SPACE.get();
            space.replace("{}", &size(free))
        });
        let more = self
            .more_to_download
            .then(|| text::GUI_CHECK_DOWNLOAD_MORE.get().to_owned());
        for warning in space.into_iter().chain(more) {
            ui.add_space(4.0);
            let frame = widgets::notice(tint);
            widgets::message(ui, frame, Icon::Alert, tint.strong, tint.ink, &warning);
        }
    }

    /// Types d'écart à gauche, éléments concernés à droite.
    fn mismatches(&mut self, ui: &mut egui::Ui, check: &CopyCheck, opts: DisplayOptions) {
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
                    let label_width =
                        (ui.available_width() - COLUMNS.iter().sum::<f32>()).max(LABEL_MIN);
                    header(
                        ui,
                        label_width,
                        &[text::GUI_COL_ITEMS.get()],
                        &COLUMNS,
                        text::GUI_COL_GAP.get(),
                    );
                    ui.spacing_mut().item_spacing.y = 0.0;
                    for kind in check.kinds() {
                        let selected = self.check_selected == Some(kind);
                        let count = check.items(kind).len();
                        let (rect, clicked) = kind_row(
                            ui,
                            mismatch_icon(kind),
                            kind.label(),
                            count,
                            selected,
                            label_width,
                            None,
                        );
                        self.mismatch_rects.push((kind, rect));
                        if clicked {
                            self.check_selected = Some(kind);
                        }
                    }
                },
            );
            ui.separator();
            ui.vertical(|ui| {
                if let Some(kind) = self.check_selected {
                    entries(ui, kind, check, opts);
                }
            });
        });
    }
}

/// Volume et durées, chacun dans une tuile : le nom, puis la valeur en gras.
fn tiles(ui: &mut egui::Ui, values: &[(&str, String)]) {
    let width = ui.available_width();
    let columns = if width < TILES_ABREAST {
        1
    } else {
        values.len()
    };
    let tile = (width - (columns - 1) as f32 * TILE_GAP) / columns as f32;
    let fill = Palette::of(ui).background;
    let inside = tile - 24.0;
    for line in values.chunks(columns) {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = TILE_GAP;
            for (label, value) in line {
                let frame = egui::Frame::new()
                    .fill(fill)
                    .corner_radius(8)
                    .inner_margin(egui::Margin::symmetric(12, 7));
                frame.show(ui, |ui| {
                    ui.vertical(|ui| {
                        ui.set_width(inside);
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.add(egui::Label::new(egui::RichText::new(*label).weak().small()));
                        let mut size = VALUE_SIZE;
                        let wide = |size: f32| {
                            let font = Weight::SemiBold.font(size);
                            let ink = egui::Color32::WHITE;
                            let galley = ui.painter().layout_no_wrap(value.clone(), font, ink);
                            galley.size().x > inside
                        };
                        while size > style::SMALL_SIZE && wide(size) {
                            size -= 0.5;
                        }
                        ui.label(egui::RichText::new(value).semibold().size(size));
                    });
                });
            }
        });
    }
}

/// Nombre d'éléments à vérifier, dans une pastille orange.
fn count_pill(ui: &mut egui::Ui, count: u64) -> Rect {
    let tint = &Palette::of(ui).warning;
    let word = text::plural(count, &text::ITEM_ONE, &text::GUI_CHECK_ITEMS);
    let text = format!("{}\u{a0}{word}", format::count(count));
    // Peinte à sa taille : un cadre prendrait toute la hauteur de la ligne.
    let font = Weight::Medium.font(style::SMALL_SIZE);
    let shown = ui.painter().layout_no_wrap(text.clone(), font, tint.ink);
    let size = shown.size() + Vec2::new(20.0, 4.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    response.widget_info(|| WidgetInfo::labeled(egui::Role::Label, true, &text));
    let line = egui::Stroke::new(1.0, tint.line);
    let inside = egui::StrokeKind::Inside;
    ui.painter().rect(rect, 10.0, tint.background, line, inside);
    ui.painter()
        .galley(rect.min + Vec2::new(10.0, 2.0), shown, tint.ink);
    rect
}

/// Contrôle sans problème : une coche verte et une phrase discrète.
fn passed(ui: &mut egui::Ui, label: &str) {
    let size = Vec2::new(ui.available_width(), ROW_HEIGHT);
    ui.allocate_ui_with_layout(
        size,
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.set_min_height(ROW_HEIGHT);
            ui.add_space(ISSUE_ICON - icons::SIZE / 2.0);
            let (rect, _) = ui.allocate_exact_size(Vec2::splat(icons::SIZE), Sense::hover());
            icons::paint(ui.painter(), rect, Icon::Check, Palette::of(ui).good);
            ui.add_space(ISSUE_LEFT - ISSUE_ICON - icons::SIZE / 2.0 - ui.spacing().item_spacing.x);
            ui.label(egui::RichText::new(label).weak());
        },
    );
}

/// Problème de copie : triangle, icône, nom et conseil en une phrase, nombre d'éléments.
fn issue_row(ui: &mut egui::Ui, issue: Issue, count: u64, open: bool) -> egui::Response {
    let palette = Palette::of(ui);
    let width = ui.available_width() - ISSUE_LEFT - ISSUE_RIGHT;
    let layout = |text: &str, font: FontId, ink| {
        let painter = ui.painter();
        painter.layout(text.to_owned(), font, ink, width)
    };
    let name = Weight::Medium.font(style::BODY_SIZE);
    let name = layout(issue.label(), name, palette.ink);
    let advice = FontId::proportional(style::SMALL_SIZE);
    let advice = layout(issue.short(), advice, palette.muted);
    let height = name.size().y + advice.size().y + 10.0;
    let size = Vec2::new(ui.available_width(), height);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let number = format::count(count);
    response.widget_info(|| {
        let text = format!("{}, {number}, {}", issue.label(), issue.short());
        WidgetInfo::selected(egui::Role::Button, true, open, text)
    });
    let painter = ui.painter_at(rect);
    row_background(&painter, rect, open, response.hovered(), ui.visuals());
    let middle = rect.center().y;
    let at = Pos2::new(rect.left() + 15.0, middle);
    painter.add(triangle(at, open, palette.ink));
    let at = Pos2::new(rect.left() + ISSUE_ICON, middle);
    let place = Rect::from_center_size(at, Vec2::splat(18.0));
    icons::paint(&painter, place, issue.icon(), palette.warning.strong);
    painter.text(
        Pos2::new(rect.right() - 10.0, middle),
        Align2::RIGHT_CENTER,
        number,
        Weight::SemiBold.font(style::BODY_SIZE),
        palette.ink,
    );
    let at = Pos2::new(rect.left() + ISSUE_LEFT, rect.top() + 4.0);
    let below = at + Vec2::new(0.0, name.size().y + 2.0);
    painter.galley(at, name, palette.ink);
    if issue == Issue::LargeFiles {
        explain(ui, &advice, below, FAT32, text::GUI_COPY_FAT32.get());
    }
    painter.galley(below, advice, palette.muted);
    response
}

/// Souligne `word` en pointillé dans un texte posé en `at` ; son sens s'affiche au survol.
fn explain(ui: &egui::Ui, text: &egui::Galley, at: Pos2, word: &str, meaning: &str) {
    let Some(start) = text.text().find(word) else {
        return;
    };
    let start = text.text()[..start].chars().count();
    let edge = |index: usize| text.pos_from_cursor(CCursor::new(index));
    let (first, last) = (edge(start), edge(start + word.chars().count()));
    if first.top() != last.top() {
        return;
    }
    let rect = Rect::from_min_max(first.min, last.max).translate(at.to_vec2());
    let ends = [rect.left_bottom(), rect.right_bottom()];
    let ink = ui.visuals().weak_text_color();
    ui.painter()
        .extend(Shape::dotted_line(&ends, ink, 2.5, 0.6));
    let id = ui.scope_id().with(("sens", word));
    ui.interact(rect, id, Sense::hover()).on_hover_text(meaning);
}

/// Bas d'une page qui défile : la hauteur encore visible sur `view`, au moins `least`.
fn lower(ui: &mut egui::Ui, view: f32, least: f32, add: impl FnOnce(&mut egui::Ui)) {
    let used = ui.min_rect().height() + ui.spacing().item_spacing.y + 1.0;
    let size = Vec2::new(ui.available_width(), (view - used).max(least));
    ui.allocate_ui_with_layout(size, egui::Layout::top_down(egui::Align::Min), |ui| {
        ui.set_min_height(size.y);
        add(ui);
    });
}

/// Ligne d'un type (problème de copie, écart) : icône, libellé et nombre d'éléments, avec
/// `detail` en texte discret sous le libellé.
/// Rend son rectangle et si elle a été cliquée.
pub(crate) fn kind_row(
    ui: &mut egui::Ui,
    icon: Icon,
    label: &str,
    count: usize,
    selected: bool,
    label_width: f32,
    detail: Option<&str>,
) -> (Rect, bool) {
    let height = ROW_HEIGHT + detail.map_or(0.0, |_| DETAIL_HEIGHT);
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::click());
    response.widget_info(|| {
        let text = format!("{label}, {}", format::count(count as u64));
        let text = detail.map_or(text.clone(), |detail| format!("{text}, {detail}"));
        WidgetInfo::selected(egui::Role::Button, true, selected, text)
    });
    let middle = rect.top() + ROW_HEIGHT / 2.0;
    let visuals = ui.visuals().clone();
    let painter = ui.painter_at(rect);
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
        Rect::from_center_size(Pos2::new(rect.left() + 14.0, middle), Vec2::splat(16.0)),
        icon,
        color,
    );
    let shown = elide_label(&painter, label, &font, label_width - 34.0);
    whole_on_hover(&response, &shown, label);
    painter.text(
        Pos2::new(rect.left() + 30.0, middle),
        Align2::LEFT_CENTER,
        shown,
        font.clone(),
        color,
    );
    if let Some(detail) = detail {
        painter.text(
            Pos2::new(rect.left() + 30.0, middle + DETAIL_HEIGHT),
            Align2::LEFT_CENTER,
            detail,
            FontId::proportional(style::SMALL_SIZE),
            visuals.weak_text_color(),
        );
    }
    painter.text(
        Pos2::new(rect.left() + label_width + COLUMNS[0] - 6.0, middle),
        Align2::RIGHT_CENTER,
        format::count(count as u64),
        font,
        color,
    );
    (rect, response.clicked())
}

/// Éléments d'un type d'écart : chemin relatif, taille dans la source et dans la copie.
fn entries(ui: &mut egui::Ui, kind: Mismatch, check: &CopyCheck, opts: DisplayOptions) {
    let items = check.items(kind);
    ui.label(
        egui::RichText::new(format!(
            "{} ({})",
            kind.label(),
            format::count(items.len() as u64)
        ))
        .semibold(),
    );
    ui.label(egui::RichText::new(check.hint(kind)).weak());
    ui.add_space(6.0);
    let side = |side: Option<copy_check::Side>| {
        side.map_or("—".to_string(), |s| {
            let size = format_size(s.size, opts.units);
            if s.files > 1 {
                format!(
                    "{size} · {} {}",
                    format::count(s.files),
                    text::plural(s.files, &text::FILE_ONE, &text::GUI_ESTIMATE_FILES)
                )
            } else {
                size
            }
        })
    };
    egui::ScrollArea::vertical()
        .id_salt("copy-check")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            egui::Grid::new("copy-check-grid")
                .striped(true)
                .num_columns(3)
                .show(ui, |ui| {
                    ui.label(egui::RichText::new(text::GUI_CHECK_COL_PATH.get()).weak());
                    ui.label(egui::RichText::new(text::GUI_CHECK_COL_SOURCE.get()).weak());
                    ui.label(egui::RichText::new(text::GUI_CHECK_COL_COPY.get()).weak());
                    ui.end_row();
                    for entry in items.iter().take(CHECK_ROWS_SHOWN) {
                        let mut path = entry.path.display().to_string();
                        if entry.is_dir {
                            path.push(std::path::MAIN_SEPARATOR);
                        }
                        if let Some(copy) = &entry.copy_path {
                            path = format!("{path} → {}", copy.display());
                        }
                        ui.label(path);
                        ui.label(side(entry.source));
                        ui.label(side(entry.copy));
                        ui.end_row();
                    }
                });
            if items.len() > CHECK_ROWS_SHOWN {
                ui.label(
                    egui::RichText::new(format!(
                        "… {} {}",
                        format::count((items.len() - CHECK_ROWS_SHOWN) as u64),
                        text::plural(
                            (items.len() - CHECK_ROWS_SHOWN) as u64,
                            &text::CLI_COPY_MORE_ONE,
                            &text::CLI_COPY_MORE
                        )
                    ))
                    .weak(),
                );
            }
        });
}
