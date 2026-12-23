//! Écran « Migration », en deux volets. « Avant la copie » : durée estimée de la copie
//! des éléments cochés (D4), puis problèmes de copie à régler avant de déplacer les
//! données (chemins trop longs, fichiers trop gros pour le FAT32, noms refusés par
//! OneDrive, éléments illisibles), et les éléments concernés. « Après la copie » :
//! vérification d'une copie contre la source analysée (D6).

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use crossbeam_channel::Receiver;
use eframe::egui::{self, Align2, FontId, Pos2, Rect, Sense, Vec2, WidgetInfo};
use scandisk_core::analysis::sorted_children;
use scandisk_core::copy_check::{self, CopyCheck, Entry, Mismatch};
use scandisk_core::copy_estimate::{self, CopyRate, Volume};
use scandisk_core::copy_issues::{self, CopyIssues};
use scandisk_core::{
    CancelToken, NodeId, Progress, ScanError, ScanOptions, SizeKind, Tree, format_size, scan,
    text::{self, COLON},
};

use crate::file_list::{FileList, header, row_background};
use crate::fonts::Weighted;
use crate::format;
use crate::icons::{self, Icon};
use crate::style;
use crate::view::{DisplayOptions, HEADER_HEIGHT, MenuState, ROW_HEIGHT, ViewAction, empty_state};
use crate::widgets::{
    FIELD, checkbox, elide_label, elided_label, follow_focus, row, whole_on_hover,
};

/// Place de la poignée de défilement de la page, à droite des tailles.
const PAGE_SCROLL: f32 = 10.0;
/// Colonne du nombre d'éléments.
const COLUMNS: [f32; 1] = [90.0];
/// Largeur minimale du libellé d'un problème.
const LABEL_MIN: f32 = 260.0;
/// Hauteur ajoutée à une ligne par le texte discret sous son libellé.
const DETAIL_HEIGHT: f32 = 17.0;
/// Éléments à cocher montrés d'abord, les plus gros ; un bouton montre les autres.
const PICKS: usize = 8;
/// Plus petite hauteur des problèmes de copie, sous l'estimation.
const ISSUES_LEAST: f32 = 240.0;
const EMPTY_LEAST: f32 = 120.0;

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
    result: Receiver<Result<CopyCheck, ScanError>>,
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
    }
}

/// État de l'écran.
#[derive(Default)]
pub struct MigrationView {
    pub pane: Pane,
    /// Dossier de la copie à vérifier, et option de relecture du contenu.
    pub copy_root: Option<PathBuf>,
    pub verify_content: bool,
    check_job: Option<CheckJob>,
    /// Dernière vérification : copie vérifiée et résultat (ou erreur, mise en texte à
    /// l'affichage, dans la langue de ce moment).
    pub check: Option<(PathBuf, Result<CopyCheck, ScanError>)>,
    pub check_selected: Option<Mismatch>,
    /// Lignes des types d'écart au dernier affichage (tests).
    pub(crate) mismatch_rects: Vec<(Mismatch, Rect)>,
    issues: Option<CopyIssues>,
    /// Éléments de la racine décochés dans l'estimation de la copie.
    excluded: HashSet<NodeId>,
    /// Tous les éléments à cocher sont montrés, pas seulement les plus gros.
    pub(crate) all_picks: bool,
    /// Élément qui prend le clavier à la prochaine image.
    focus_pick: Option<NodeId>,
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
        self.all_picks = false;
        self.focus_pick = None;
        self.check = None;
    }

    /// Lance la vérification de `copy_root` contre `tree` (la source) : la copie est
    /// analysée, confrontée à la source, puis son contenu relu si demandé, dans un thread.
    pub fn start_check(&mut self, tree: &Tree, options: ScanOptions, ctx: &egui::Context) {
        let Some(copy_root) = self.copy_root.clone() else {
            return;
        };
        self.stop_check();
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
            self.check_selected = result.as_ref().ok().and_then(|check| {
                Mismatch::ALL
                    .into_iter()
                    .find(|&kind| !check.items(kind).is_empty())
            });
            self.check = Some((root, result));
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
        ui.horizontal(|ui| {
            for (pane, icon, label) in [
                (Pane::Before, Icon::Move, text::GUI_MIGRATION_BEFORE.get()),
                (Pane::After, Icon::Check, text::GUI_MIGRATION_AFTER.get()),
            ] {
                if icons::selectable(ui, self.pane == pane, icon, label).clicked() {
                    self.pane = pane;
                }
            }
        });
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
                    self.estimate(ui, tree, opts, settings.rates);
                    self.problems(ui, view, tree, opts, menu, actions);
                }
                follow_focus(ui);
            });
    }

    /// Volet « Avant la copie » : problèmes de copie, sous l'estimation.
    fn problems(
        &mut self,
        ui: &mut egui::Ui,
        view: f32,
        tree: &Tree,
        opts: DisplayOptions,
        menu: MenuState,
        actions: &mut Vec<ViewAction>,
    ) {
        ui.add_space(6.0);
        ui.separator();
        ui.label(egui::RichText::new(text::GUI_COPY_TITLE.get()).semibold());
        ui.add_space(4.0);
        let issues = self
            .issues
            .get_or_insert_with(|| copy_issues::find(tree, NodeId::ROOT))
            .clone();
        if issues.is_empty() {
            let detail = Some(text::GUI_COPY_NONE_DETAIL.get());
            lower(ui, view, EMPTY_LEAST, |ui| {
                empty_state(ui, Icon::Check, text::GUI_COPY_NONE.get(), detail);
            });
            return;
        }
        if self.selected.is_none() {
            self.selected = Issue::ALL
                .into_iter()
                .find(|issue| !issue.items(&issues).is_empty());
        }
        lower(ui, view, ISSUES_LEAST, |ui| {
            self.issue_columns(ui, &issues, tree, opts, menu, actions);
        });
    }

    /// Types de problèmes à gauche, éléments concernés à droite.
    fn issue_columns(
        &mut self,
        ui: &mut egui::Ui,
        issues: &CopyIssues,
        tree: &Tree,
        opts: DisplayOptions,
        menu: MenuState,
        actions: &mut Vec<ViewAction>,
    ) {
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
                    self.table(ui, issues);
                },
            );
            ui.separator();
            ui.vertical(|ui| match self.selected {
                None => {
                    ui.add_space(12.0);
                    ui.label(text::GUI_COPY_PICK.get());
                }
                Some(issue) => {
                    let items = issue.items(issues);
                    ui.label(
                        egui::RichText::new(format!(
                            "{} ({})",
                            issue.label(),
                            format::count(items.len() as u64)
                        ))
                        .semibold(),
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
        row(ui, FIELD, |ui| {
            ui.label(egui::RichText::new(text::GUI_ESTIMATE_TITLE.get()).semibold());
            if icons::plain(ui, text::GUI_ESTIMATE_ALL.get()).clicked() {
                self.excluded.clear();
            }
            if icons::plain(ui, text::GUI_ESTIMATE_NONE.get()).clicked() {
                self.excluded = children.iter().copied().collect();
            }
        });
        let shown = if self.all_picks || children.len() <= PICKS + 2 {
            children.len()
        } else {
            PICKS
        };
        for &id in &children[..shown] {
            let node = tree.get(id);
            let mut checked = !self.excluded.contains(&id);
            let response = ui
                .horizontal(|ui| {
                    let response = checkbox(ui, &mut checked, node.name().to_string_lossy());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(egui::RichText::new(format_size(node.logical, opts.units)).weak());
                    });
                    response
                })
                .inner;
            self.pick_rects.push((id, response.rect));
            if self.focus_pick.take_if(|pick| *pick == id).is_some() {
                response.request_focus();
            }
            if response.changed() {
                if checked {
                    self.excluded.remove(&id);
                } else {
                    self.excluded.insert(id);
                }
            }
        }
        if shown < children.len() {
            let more = text::GUI_ESTIMATE_MORE.fill(format::count((children.len() - shown) as u64));
            if icons::plain(ui, more).clicked() {
                self.all_picks = true;
                // Le bouton disparaît : le clavier passe au premier élément ajouté.
                self.focus_pick = Some(children[shown]);
            }
        }
        let chosen = self.chosen(tree);
        ui.add_space(4.0);
        ui.label(format!(
            "{}{COLON}{} · {} {} · {} {}",
            text::GUI_ESTIMATE_SELECTION.get(),
            format_size(chosen.bytes, opts.units),
            format::count(chosen.files),
            text::plural(chosen.files, &text::FILE_ONE, &text::GUI_ESTIMATE_FILES),
            format::count(chosen.dirs),
            text::plural(chosen.dirs, &text::DIR_ONE, &text::GUI_ESTIMATE_DIRS),
        ));
        for (label, rate) in [
            (text::GUI_ESTIMATE_USB.get(), rates[0]),
            (text::GUI_ESTIMATE_NETWORK.get(), rates[1]),
        ] {
            ui.horizontal_wrapped(|ui| {
                ui.label(format!(
                    "{label} ({} {}, {} {}){}",
                    copy_estimate::format_number(rate.mb_per_s),
                    text::GUI_ESTIMATE_MB_S.get(),
                    copy_estimate::format_number(rate.ms_per_file),
                    text::GUI_ESTIMATE_MS_FILE.get(),
                    COLON.get().trim_end(),
                ));
                ui.label(
                    egui::RichText::new(copy_estimate::format_copy_time(rate.duration(chosen)))
                        .semibold(),
                );
            });
        }
        ui.label(
            egui::RichText::new(text::GUI_ESTIMATE_HINT.get())
                .weak()
                .small(),
        );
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
        ui.label(egui::RichText::new(text::GUI_CHECK_INTRO.get()).weak());
        ui.add_space(4.0);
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
            let color = ui.visuals().text_color();
            elided_label(ui, &shown, color, ui.available_width());
        });
        ui.add_enabled_ui(!running, |ui| {
            let label = text::GUI_CHECK_CONTENT.get();
            checkbox(ui, &mut self.verify_content, label);
        });
        ui.horizontal(|ui| {
            if running {
                if icons::button(ui, Icon::Stop, text::GUI_CHECK_STOP.get()).clicked() {
                    self.stop_check();
                }
            } else {
                let run = ui.add_enabled_ui(self.copy_root.is_some(), |ui| {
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
        let check = match result {
            Ok(check) => check.clone(),
            Err(error) => {
                ui.label(
                    egui::RichText::new(format!("{}{COLON}{error}", text::GUI_CHECK_FAILED.get()))
                        .color(ui.visuals().error_fg_color),
                );
                return;
            }
        };
        let verdict = if check.is_complete() {
            text::GUI_CHECK_COMPLETE.get()
        } else {
            text::GUI_CHECK_INCOMPLETE.get()
        };
        let method = if check.content_checked {
            text::GUI_CHECK_BY_CONTENT.get()
        } else {
            text::GUI_CHECK_BY_SIZE_DATE.get()
        };
        ui.label(
            egui::RichText::new(format!(
                "{verdict} · {} {} · {method}",
                format::count(check.compared),
                text::plural(
                    check.compared,
                    &text::GUI_CHECK_COMPARED_ONE,
                    &text::GUI_CHECK_COMPARED
                ),
            ))
            .semibold(),
        );
        ui.label(
            egui::RichText::new(copy_root.display().to_string())
                .weak()
                .small(),
        );
        ui.add_space(6.0);
        if check.is_identical() {
            lower(ui, view, EMPTY_LEAST, |ui| {
                empty_state(ui, Icon::Check, text::GUI_CHECK_IDENTICAL.get(), None);
            });
            return;
        }
        let least = HEADER_HEIGHT + (Mismatch::ALL.len() + 1) as f32 * ROW_HEIGHT;
        lower(ui, view, least, |ui| self.mismatches(ui, &check, opts));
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
                    for kind in Mismatch::ALL {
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
                    entries(ui, kind, check.items(kind), opts);
                }
            });
        });
    }

    fn table(&mut self, ui: &mut egui::Ui, issues: &CopyIssues) {
        let label_width = (ui.available_width() - COLUMNS.iter().sum::<f32>()).max(LABEL_MIN);
        header(
            ui,
            label_width,
            &[text::GUI_COL_ITEMS.get()],
            &COLUMNS,
            text::GUI_COL_PROBLEM.get(),
        );
        ui.spacing_mut().item_spacing.y = 0.0;
        for issue in Issue::ALL {
            let selected = self.selected == Some(issue);
            let (rect, clicked) = kind_row(
                ui,
                issue.icon(),
                issue.label(),
                issue.items(issues).len(),
                selected,
                label_width,
                None,
            );
            self.issue_rects.push((issue, rect));
            if clicked && !selected {
                self.selected = Some(issue);
                self.list.selected = None;
            }
        }
    }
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
fn entries(ui: &mut egui::Ui, kind: Mismatch, items: &[Entry], opts: DisplayOptions) {
    ui.label(
        egui::RichText::new(format!(
            "{} ({})",
            kind.label(),
            format::count(items.len() as u64)
        ))
        .semibold(),
    );
    ui.label(egui::RichText::new(kind.hint()).weak());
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
