//! Application : accueil, session d'analyse (scan complet ou réanalyse d'un dossier),
//! barre d'outils, barre d'état, menu contextuel et confirmation de mise à la corbeille.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use crossbeam_channel::{Receiver, TryRecvError};
use eframe::egui;
use scandisk_core::analysis::{SizeKind, error_nodes};
use scandisk_core::compare::{CompareOptions, compare};
use scandisk_core::duplicates::{DuplicateReport, Recheck, recheck};
use scandisk_core::export::{self, ExportMeta};
use scandisk_core::filter::now_secs;
use scandisk_core::health::{Health, Unavailable};
use scandisk_core::pdf_report::write_pdf;
use scandisk_core::platform::{self, FreeUpCount, FreeUpRefusal, NoRecycleBin, Volume, VolumeKind};
use scandisk_core::programs;
use scandisk_core::report::{Listing, ReportInput, write_html};
use scandisk_core::snapshot::{self, SnapshotMeta};
use scandisk_core::{
    CancelToken, Machine, NodeId, ProgressSnapshot, ScanError, ScanEvent, ScanHandle, ScanOptions,
    ScanSummary, Tree, UnitSystem, format_size, spawn_scan,
    text::{self, COLON},
};
use std::fs::File;
use std::io::{BufReader, BufWriter, Write};

mod reports;
mod sidebar;
mod toolbar;

use crate::actions;
use crate::age_view::AgeView;
use crate::changes_view::{ChangesView, Comparison};
use crate::chart_view::{ChartEvent, ChartMode, ChartView};
use crate::cleanup_view::CleanupView;
use crate::disk::DiskInfo;
use crate::duplicates_view::DuplicatesView;
use crate::fonts::Weighted;
use crate::format;
use crate::help;
use crate::home::{self, HomeAction};
use crate::icons::{self, Icon};
use crate::migration_view::MigrationView;
use crate::palette::Palette;
use crate::prefs::{LanguageChoice, Prefs, ThemeChoice};
use crate::programs_view::{ProgramsEvent, ProgramsView, in_background};
use crate::search_view::SearchView;
use crate::style;
use crate::treemap_view::{TreemapEvent, TreemapView};
use crate::types_view::TypesView;
use crate::updates::{Choice, Updates};
use crate::view::{DisplayOptions, MenuState, ReportFormat, TreeView, ViewAction};
use crate::widgets::{
    self, GAP, card, card_at, card_rest, dialog_buttons, elide, elided_label, focus, focus_ring,
    follow_focus, modal, note_keyboard, notice, page_margin,
};
use crate::window;
use scandisk_core::chart::DiskShare;
use scandisk_core::cleanup::Shortcut;
use scandisk_core::units::{format_size_input, localize_size_input, parse_size};

/// Délai avant d'enregistrer des préférences modifiées.
const PREFS_DELAY: Duration = Duration::from_secs(1);

/// Durée d'analyse classique au-delà de laquelle on suggère l'analyse rapide (Windows).
const SLOW_SCAN_HINT_AFTER: Duration = Duration::from_secs(5);

/// Fréquence des messages de progression et des rafraîchissements pendant un scan.
const TICK: Duration = Duration::from_millis(120);

/// Analyse en cours d'exécution.
struct Job {
    /// `None` : scan complet ; `Some(id)` : réanalyse du dossier `id`.
    rescan: Option<NodeId>,
    /// Réanalyse après une mise à la corbeille incertaine ou partielle : son bilan ne
    /// remplace pas l'avertissement affiché, et un dossier devenu illisible garde son
    /// contenu connu, marqué illisible.
    after_trash: bool,
    handle: ScanHandle,
    progress: ProgressSnapshot,
}

/// Un arbre affiché et son état.
/// Onglet affiché pour une session (aussi choisi au lancement : `--types`, `--ages`,
/// `--search`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Tree,
    Types,
    Ages,
    Search,
    Duplicates,
    Migration,
    Cleanup,
    Changes,
    Reports,
}

struct Session {
    tree: Arc<Mutex<Tree>>,
    tab: Tab,
    view: TreeView,
    types: TypesView,
    ages: AgeView,
    migration: MigrationView,
    cleanup: CleanupView,
    search: SearchView,
    duplicates: DuplicatesView,
    treemap: TreemapView,
    chart: ChartView,
    /// Carte des tailles affichée sous l'arborescence.
    show_treemap: bool,
    /// Diagramme circulaire affiché à droite de l'arborescence.
    show_chart: bool,
    /// Disque contenant le dossier analysé (`None` : analyse rouverte d'un fichier, ou
    /// espace illisible).
    disk: Option<DiskInfo>,
    /// Part de la hauteur occupée par la carte (réglable avec le séparateur).
    treemap_ratio: f32,
    job: Option<Job>,
    /// Bilan du dernier scan complet.
    summary: Option<ScanSummary>,
    /// Éléments inaccessibles (relevés à la demande, `None` = à recalculer), et celui choisi
    /// dans leur liste.
    unread: Option<Vec<NodeId>>,
    unread_chosen: Option<NodeId>,
    /// Pastille des éléments inaccessibles au dernier affichage (tests).
    errors_rect: egui::Rect,
    /// Comparaison avec une analyse enregistrée (onglet « Évolution »).
    changes: ChangesView,
    /// Date de l'analyse (secondes Unix) : fin du scan, ou date enregistrée.
    scanned_at: i64,
    /// Poste et session de l'analyse : ceux de ce PC, ou ceux enregistrés avec l'analyse.
    machine: Machine,
    /// Fichier d'où l'analyse a été rouverte, le cas échéant.
    loaded_from: Option<PathBuf>,
    /// Aperçu de l'écran « Rapports » (`None` = à recalculer).
    report_preview: Option<reports::ReportPreview>,
}

impl Session {
    /// Nouvelle session sur `tree`, avec les réglages d'affichage des préférences.
    fn new(tree: Arc<Mutex<Tree>>, job: Option<Job>, prefs: &Prefs) -> Session {
        let root = tree
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .root_path()
            .to_path_buf();
        Session {
            tree,
            tab: Tab::Tree,
            unread: None,
            unread_chosen: None,
            errors_rect: egui::Rect::NOTHING,
            view: TreeView::default(),
            types: TypesView::default(),
            ages: AgeView::default(),
            migration: MigrationView::default(),
            cleanup: CleanupView::default(),
            search: SearchView::default(),
            duplicates: DuplicatesView::with_min_size(format_size_input(
                prefs.duplicates_min_bytes,
            )),
            treemap: TreemapView::default(),
            chart: ChartView::with_mode(if prefs.chart_types {
                ChartMode::Types
            } else {
                ChartMode::Folders
            }),
            show_treemap: prefs.show_size_map,
            show_chart: prefs.show_chart,
            disk: DiskInfo::of(&root),
            treemap_ratio: prefs.treemap_ratio,
            job,
            summary: None,
            changes: ChangesView::default(),
            scanned_at: now_secs(),
            machine: Machine::current(),
            loaded_from: None,
            report_preview: None,
        }
    }

    fn lock(&self) -> MutexGuard<'_, Tree> {
        self.tree.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn menu_state(&self) -> MenuState<'static> {
        if self.job.is_some() {
            MenuState::Scanning
        } else if self.loaded_from.is_some() {
            MenuState::Snapshot
        } else {
            MenuState::Local
        }
    }

    /// Élément choisi dans l'écran affiché.
    fn chosen(&self) -> Option<NodeId> {
        let chosen = match self.tab {
            Tab::Tree => self.view.selected,
            Tab::Types => self.types.list.selected,
            Tab::Ages => self.ages.list.selected,
            Tab::Search => self.search.list.selected,
            Tab::Duplicates => self.duplicates.selected,
            Tab::Migration => self.migration.list.selected,
            Tab::Cleanup => self.cleanup.list.selected,
            Tab::Changes | Tab::Reports => None,
        };
        chosen.filter(|&id| self.lock().is_attached(id))
    }

    /// L'arbre a changé : vues et listes dérivées à recalculer.
    fn tree_changed(&mut self) {
        self.view.invalidate();
        self.types.invalidate();
        self.ages.invalidate();
        self.migration.invalidate();
        self.cleanup.invalidate();
        self.search.invalidate();
        self.treemap.invalidate();
        self.chart.invalidate();
        self.unread = None;
        self.report_preview = None;
    }
}

/// Bandeau d'information ou d'erreur.
struct Message {
    text: String,
    error: bool,
    /// Analyse qui n'a pas pu commencer : dossier demandé, et message du système.
    failure: Option<(PathBuf, String)>,
}

/// Pourquoi une analyse n'a pas pu commencer, en une phrase.
fn scan_problem(error: &ScanError) -> &'static text::Tr {
    use std::io::ErrorKind;
    let (path, source) = match error {
        ScanError::NotADirectory { .. } => return &text::GUI_FAIL_NOT_A_FOLDER,
        ScanError::Thread { .. } => return &text::GUI_FAIL_OTHER,
        ScanError::Root { path, source } => (path, source),
    };
    // Lecteur absent, sans disque ou débranché ; partage réseau qui ne répond plus.
    let gone: &[i32] = if cfg!(windows) {
        &[15, 21, 53, 55, 67, 1167, 1231]
    } else {
        &[5, 6, 19, 107, 112, 113, 123]
    };
    let missing_drive = cfg!(windows)
        && source.kind() == ErrorKind::NotFound
        && path.has_root()
        && path.ancestors().last().is_some_and(|root| !root.exists());
    if missing_drive
        || source
            .raw_os_error()
            .is_some_and(|code| gone.contains(&code))
    {
        return &text::GUI_FAIL_DRIVE;
    }
    match source.kind() {
        ErrorKind::NotFound => &text::GUI_FAIL_NOT_FOUND,
        ErrorKind::PermissionDenied => &text::GUI_FAIL_DENIED,
        _ => &text::GUI_FAIL_OTHER,
    }
}

enum FailureChoice {
    Copy,
    PickFolder,
    Close,
}

/// Largeur à partir de laquelle les boutons tiennent à droite de la phrase, sinon dessous.
const FAILURE_ROW: f32 = 640.0;

/// Analyse impossible : la phrase, le dossier, et ce qu'on peut faire.
fn failure_card(ui: &mut egui::Ui, text: &str, path: &Path) -> Option<FailureChoice> {
    let mut choice = None;
    let red = ui.visuals().error_fg_color;
    notice(&Palette::of(ui).danger).show(ui, |ui| {
        let beside = ui.available_width() >= FAILURE_ROW;
        let pick = |ui: &mut egui::Ui| {
            icons::primary(ui, None, text::GUI_FAIL_PICK.get())
                .clicked()
                .then_some(FailureChoice::PickFolder)
        };
        let copy = |ui: &mut egui::Ui| {
            icons::button(ui, Icon::Copy, text::GUI_FAIL_COPY.get())
                .clicked()
                .then_some(FailureChoice::Copy)
        };
        let size = egui::Vec2::new(ui.available_width(), 38.0);
        let layout = egui::Layout::right_to_left(egui::Align::Center);
        ui.allocate_ui_with_layout(size, layout, |ui| {
            if icons::icon_button(ui, Icon::Close, text::GUI_DISMISS.get()).clicked() {
                choice = Some(FailureChoice::Close);
            }
            if beside {
                choice = choice.take().or(pick(ui)).or(copy(ui));
            }
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                let (icon, _) =
                    ui.allocate_exact_size(egui::Vec2::splat(20.0), egui::Sense::hover());
                icons::paint(ui.painter(), icon, Icon::Alert, red);
                ui.vertical(|ui| {
                    ui.add(egui::Label::new(egui::RichText::new(text).medium()).wrap());
                    let width = ui.available_width();
                    elided_label(ui, &path.to_string_lossy(), red, width);
                });
            });
        });
        if !beside {
            ui.add_space(10.0 - ui.spacing().item_spacing.y);
            // Au même bord gauche que la phrase, après l'icône.
            let left = (20.0 + ui.spacing().item_spacing.x) as i8;
            let margin = egui::Margin {
                left,
                ..egui::Margin::ZERO
            };
            egui::Frame::new().inner_margin(margin).show(ui, |ui| {
                ui.spacing_mut().interact_size.y = icons::PRIMARY;
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::Vec2::splat(10.0);
                    choice = choice.take().or(copy(ui)).or(pick(ui));
                });
            });
        }
    });
    choice
}

/// Fin de « Libérer de l'espace » : le dossier, puis le bilan.
type FreeUpResult = (PathBuf, std::io::Result<FreeUpCount>);

pub struct ScanDiskApp {
    volumes: Option<Vec<Volume>>,
    volumes_rx: Option<Receiver<Vec<Volume>>>,
    /// Santé du disque de chaque lecteur local, lue après la liste des volumes (SMART).
    health: HashMap<PathBuf, Health>,
    health_rx: Option<Receiver<HashMap<PathBuf, Health>>>,
    session: Option<Session>,
    programs: ProgramsView,
    /// Écran « Programmes » proposé : sous Windows seulement (et dans les tests).
    programs_available: bool,
    options: ScanOptions,
    display: DisplayOptions,
    trash_request: Option<NodeId>,
    /// Cible vérifiée à l'ouverture de la confirmation, comparée au clic final.
    trash_seen: Option<actions::TrashTarget>,
    /// Avertissement de la confirmation de mise à la corbeille au dernier affichage (tests).
    trash_warning: Option<&'static str>,
    /// La confirmation ouverte est celle d'une suppression définitive : Windows ne mettrait
    /// pas l'élément à la corbeille, pour cette raison.
    trash_no_bin: Option<NoRecycleBin>,
    trash_armed: DeleteArming,
    /// Relecture du doublon à supprimer et de l'exemplaire qui resterait.
    trash_recheck: Option<TrashRecheck>,
    /// Vérifie, à l'ouverture de la confirmation, que Windows mettrait l'élément à la
    /// corbeille. Remplaçable dans les tests.
    recycle_check: fn(&Path, u64) -> Result<(), NoRecycleBin>,
    /// « Libérer de l'espace » (OneDrive) demandé sur cet élément, en attente de
    /// confirmation, puis la libération en cours.
    free_up_request: Option<NodeId>,
    free_up_rx: Option<Receiver<FreeUpResult>>,
    /// Vérifie, avant de demander confirmation, que « Libérer de l'espace » a un sens sur
    /// ce chemin (dossier synchronisé, sans lien). Remplaçable dans les tests.
    free_up_check: fn(&Path) -> Result<(), FreeUpRefusal>,
    message: Option<Message>,
    title: String,
    theme: egui::ThemePreference,
    /// Lancer la recherche de doublons dès la fin de l'analyse (`--duplicates`).
    auto_duplicates: bool,
    /// Préférences en vigueur (dernière version enregistrée) et enregistrement actif.
    prefs: Prefs,
    persist_prefs: bool,
    /// Les préférences ont changé depuis cet instant et ne sont pas encore écrites.
    prefs_dirty_since: Option<Instant>,
    /// Barre latérale ouverte par-dessus le contenu d'une fenêtre étroite.
    sidebar_over: bool,
    /// Elle vient de s'ouvrir ou de se fermer : son bouton reçoit le clavier.
    sidebar_moved: bool,
    /// Export en cours dans un autre thread : chemin écrit ou message d'erreur.
    /// Fichier écrit, ou fichier et cause de l'échec : le message est composé à la
    /// réception, dans la langue de ce moment.
    export_rx: Option<Receiver<Result<PathBuf, (PathBuf, String)>>>,
    /// Analyse enregistrée à comparer dès la fin du scan (`--compare`).
    pub auto_compare: Option<PathBuf>,
    /// Copie à vérifier dès la fin du scan, et relecture du contenu (`--verify-copy`,
    /// `--verify-content`).
    pub auto_verify: Option<(PathBuf, bool)>,
    /// Contenu des rapports HTML et PDF (arborescence complète, fichiers).
    export_listing: Listing,
    /// Écran « Rapports » : exporter seulement le dossier sélectionné.
    export_selection: bool,
    /// Lignes des écrans dans la barre latérale au dernier affichage (tests).
    screen_rects: Vec<(Tab, egui::Rect)>,
    /// Écran « Rapports » : client nommé en tête du rapport, et format choisi.
    report_client: String,
    report_format: ExportKind,
    /// Mode portable : préférences à côté de l'exécutable (voir `prefs`).
    portable: bool,
    /// Droits administrateur (Windows) : sans eux, pas de lecture directe de la MFT.
    elevated: bool,
    /// La fenêtre a été adaptée à son écran (une fois, dès que l'écran est connu).
    window_checked: bool,
    /// Dernière taille du contenu et position de la fenêtre, en pixels logiques.
    window_size: Option<[f32; 2]>,
    window_position: Option<[f32; 2]>,
    /// Dossier personnel, proposé en premier à l'accueil (Linux).
    personal: Option<PathBuf>,
    /// L'accueil s'ouvre : le bouton du dossier personnel doit prendre le clavier.
    home_focus: bool,
    /// Dialogue des nouveautés ouvert (annonce après une mise à jour, ou Réglages ›
    /// Nouveautés).
    news: Option<help::News>,
    /// Annonce d'une version plus récente.
    updates: Updates,
    /// La case « Vérifier automatiquement » a changé ici et n'est pas encore enregistrée.
    update_choice: bool,
}

impl ScanDiskApp {
    /// `initial` : dossier à analyser dès le démarrage ; `start_tab` : onglet ouvert ;
    /// `prefs` : préférences à appliquer ; `persist` : les enregistrer quand elles
    /// changent (désactivé dans les tests).
    pub fn with_prefs(
        initial: Option<PathBuf>,
        start_tab: Tab,
        ctx: &egui::Context,
        prefs: Prefs,
        persist: bool,
    ) -> ScanDiskApp {
        let theme = match prefs.theme {
            ThemeChoice::System => egui::ThemePreference::System,
            ThemeChoice::Light => egui::ThemePreference::Light,
            ThemeChoice::Dark => egui::ThemePreference::Dark,
        };
        ctx.set_theme(theme);
        style::set_zoom(ctx, prefs.zoom);
        let export_listing = Listing {
            full: prefs.export_full_tree,
            files: prefs.export_with_files,
            levels: (prefs.export_levels > 0).then_some(prefs.export_levels as usize),
        };
        let mut app = ScanDiskApp {
            volumes: None,
            volumes_rx: None,
            health: HashMap::new(),
            health_rx: None,
            session: None,
            programs: ProgramsView::default(),
            programs_available: cfg!(windows),
            options: ScanOptions {
                follow_links: prefs.follow_links,
                cross_mounts: prefs.cross_mounts,
                fast_ntfs: prefs.fast_ntfs,
                ..ScanOptions::default()
            },
            display: DisplayOptions {
                units: if prefs.decimal_units {
                    UnitSystem::Decimal
                } else {
                    UnitSystem::Binary
                },
                basis: if prefs.allocated_basis {
                    SizeKind::Allocated
                } else {
                    SizeKind::Logical
                },
            },
            trash_request: None,
            trash_seen: None,
            trash_warning: None,
            trash_no_bin: None,
            trash_armed: DeleteArming::default(),
            trash_recheck: None,
            recycle_check: platform::recycle_check,
            free_up_request: None,
            free_up_rx: None,
            free_up_check: platform::free_up_check,
            message: None,
            title: String::new(),
            theme,
            auto_duplicates: start_tab == Tab::Duplicates,
            prefs,
            persist_prefs: persist,
            prefs_dirty_since: None,
            export_rx: None,
            auto_compare: None,
            sidebar_over: false,
            sidebar_moved: false,
            auto_verify: None,
            export_listing,
            export_selection: false,
            screen_rects: Vec::new(),
            report_client: String::new(),
            report_format: ExportKind::Pdf,
            portable: crate::prefs::is_portable(),
            elevated: platform::is_elevated(),
            window_checked: false,
            window_size: None,
            window_position: None,
            personal: home::partage(),
            home_focus: true,
            news: None,
            updates: Updates::new(persist.then(crate::prefs::updates_file).flatten()),
            update_choice: false,
        };
        app.refresh_volumes();
        if app.programs_available {
            app.programs.refresh(ctx);
        }
        let is_snapshot = initial
            .as_ref()
            .and_then(|p| p.extension())
            .is_some_and(|e| e == snapshot::EXTENSION);
        if let (true, Some(path)) = (is_snapshot, initial.clone()) {
            // Un fichier .scandisk est rouvert plutôt qu'analysé.
            app.open_snapshot_file(path);
        } else if let Some(arg) = initial {
            // Une adresse smb:// devient le chemin du partage (déjà ouvert sous Linux).
            match platform::resolve_arg(&arg) {
                Ok(path) => app.start_scan(&path),
                Err(err) => app.error(format!("{}{COLON}{err}", text::GUI_SCAN_FAILED.get())),
            }
        }
        // L'onglet demandé vaut pour une analyse rouverte comme pour une nouvelle.
        if let Some(session) = app.session.as_mut() {
            session.tab = start_tab;
        }
        app
    }

    /// Ouvre l'écran « Programmes » (`--programs`), s'il existe sur ce système.
    pub fn show_programs(&mut self, open: bool) {
        self.programs.open = open && self.programs_available;
    }

    /// Au lancement : après une mise à jour, ouvre les nouveautés depuis la version vue.
    /// `existing_user` : des préférences existaient avant ce lancement.
    pub fn announce_news(&mut self, existing_user: bool) {
        let before = self.prefs.seen_version.clone();
        self.news = help::begin(&mut self.prefs.seen_version, existing_user);
        if self.prefs.seen_version != before {
            self.prefs_dirty_since.get_or_insert_with(Instant::now);
        }
    }

    /// Dialogue des nouveautés ; sa fermeture marque une annonce comme vue.
    fn news_dialog(&mut self, ctx: &egui::Context) {
        let Some(news) = &self.news else { return };
        if !help::show(ctx, news) {
            return;
        }
        if news.announcement && self.prefs.seen_version.as_deref() != Some(help::VERSION) {
            self.prefs.seen_version = Some(help::VERSION.to_owned());
            self.prefs_dirty_since.get_or_insert_with(Instant::now);
        }
        self.news = None;
    }

    /// Liste des volumes dans un thread : un montage réseau lent ne fige pas l'interface.
    /// La santé des disques locaux suit, une fois la liste affichée (sa lecture peut être lente).
    fn refresh_volumes(&mut self) {
        let (tx, rx) = crossbeam_channel::bounded(1);
        let (health_tx, health_rx) = crossbeam_channel::bounded(1);
        std::thread::spawn(move || {
            let volumes = platform::list_volumes();
            let local: Vec<PathBuf> = volumes
                .iter()
                .filter(|v| v.kind != VolumeKind::Network)
                .map(|v| v.mount_point.clone())
                .collect();
            let _ = tx.send(volumes);
            let health = local
                .into_iter()
                .map(|path| {
                    let health = platform::disk_health(&path);
                    (path, health)
                })
                .filter(|(_, health)| *health != Err(Unavailable::NotADisk))
                .collect();
            let _ = health_tx.send(health);
        });
        self.volumes = None;
        self.volumes_rx = Some(rx);
        self.health_rx = Some(health_rx);
    }

    fn busy(&self) -> bool {
        self.session.as_ref().is_some_and(|s| s.job.is_some())
    }

    fn info(&mut self, text: String) {
        self.message = Some(Message {
            text,
            error: false,
            failure: None,
        });
    }

    fn error(&mut self, text: String) {
        self.message = Some(Message {
            text,
            error: true,
            failure: None,
        });
    }

    /// Un dossier n'a pas pu être analysé : une phrase simple, et le détail à copier.
    fn scan_failed(&mut self, path: &Path, error: &ScanError) {
        self.message = Some(Message {
            text: scan_problem(error).get().to_owned(),
            error: true,
            failure: Some((path.to_path_buf(), error.to_string())),
        });
    }

    fn start_scan(&mut self, path: &Path) {
        if self.busy() {
            return;
        }
        match spawn_scan(path, self.options.clone(), TICK) {
            Ok(handle) => {
                let tree = Arc::clone(handle.tree());
                let job = Job {
                    rescan: None,
                    after_trash: false,
                    handle,
                    progress: ProgressSnapshot::default(),
                };
                self.session = Some(Session::new(tree, Some(job), &self.prefs));
                self.programs.open = false;
                self.trash_request = None;
                self.free_up_request = None;
                self.message = None;
            }
            Err(err) => self.scan_failed(path, &err),
        }
    }

    fn start_rescan(&mut self, id: NodeId) {
        self.start_rescan_job(id, false);
    }

    /// Après une mise à la corbeille incertaine ou partielle : réanalyse de l'élément s'il
    /// est encore un dossier, sinon de son dossier parent (emplacement d'origine). Le
    /// message affiché reste.
    fn rescan_after_trash(&mut self, id: NodeId, path: &Path) {
        let Some(session) = self.session.as_ref() else {
            return;
        };
        let still_dir = std::fs::symlink_metadata(path)
            .is_ok_and(|meta| meta.is_dir() && !meta.file_type().is_symlink());
        let target = if still_dir {
            id
        } else {
            session.lock().get(id).parent().unwrap_or(NodeId::ROOT)
        };
        self.start_rescan_job(target, true);
    }

    /// Ajoute `extra` au message affiché (avertissement ou bilan partiel d'une mise à la
    /// corbeille), au lieu de le remplacer.
    fn add_to_message(&mut self, extra: &str) {
        match self.message.as_mut() {
            Some(message) => {
                end_sentence(&mut message.text);
                message.text.push(' ');
                message.text.push_str(extra);
                message.error = true;
            }
            None => self.error(extra.to_string()),
        }
    }

    fn start_rescan_job(&mut self, id: NodeId, after_trash: bool) {
        if self.busy() {
            if after_trash {
                self.add_to_message(text::GUI_RESCAN_FAILED.get());
            }
            return;
        }
        let Some(session) = self.session.as_mut() else {
            return;
        };
        let (path, whole) = {
            let tree = session.lock();
            (tree.path(id), tree.root_real().map(Path::to_path_buf))
        };
        let options = ScanOptions {
            whole,
            ..self.options.clone()
        };
        match spawn_scan(&path, options, TICK) {
            Ok(handle) => {
                session.job = Some(Job {
                    rescan: Some(id),
                    after_trash,
                    handle,
                    progress: ProgressSnapshot::default(),
                });
            }
            Err(err) => {
                if after_trash {
                    self.add_to_message(&format!(
                        "{}{COLON}{}",
                        text::GUI_SCAN_FAILED.get(),
                        scan_problem(&err).get()
                    ));
                    if let Some(message) = self.message.as_mut() {
                        message.failure = Some((path, err.to_string()));
                    }
                } else {
                    self.scan_failed(&path, &err);
                }
            }
        }
    }

    fn pick_folder(&mut self) {
        let picked = rfd::FileDialog::new()
            .set_title(text::GUI_PICK_TITLE.get())
            .pick_folder();
        if let Some(path) = picked {
            self.start_scan(&path);
        }
    }

    /// Traite les messages des threads (volumes, export, progression, fin de scan).
    fn poll(&mut self) {
        if let Some(rx) = &self.export_rx {
            if let Ok(result) = rx.try_recv() {
                self.export_rx = None;
                match result {
                    Ok(path) => {
                        if path.extension().is_some_and(|e| e == snapshot::EXTENSION) {
                            self.remember_scan(&path, true);
                        } else {
                            self.remember_report(&path);
                        }
                        self.info(format!(
                            "{} {}",
                            text::GUI_EXPORT_DONE.get(),
                            path.display()
                        ));
                    }
                    Err((path, cause)) => self.error(format!(
                        "{} {}{COLON}{cause}",
                        text::GUI_EXPORT_FAILED.get(),
                        path.display()
                    )),
                }
            }
        }
        if let Some(rx) = &self.volumes_rx {
            if let Ok(list) = rx.try_recv() {
                self.volumes = Some(list);
                self.volumes_rx = None;
            }
        }
        if let Some(rx) = &self.health_rx {
            if let Ok(health) = rx.try_recv() {
                self.health = health;
                self.health_rx = None;
            }
        }
        if let Some(rx) = &self.free_up_rx {
            if let Ok((path, result)) = rx.try_recv() {
                self.free_up_rx = None;
                match result {
                    Ok(count) => {
                        let mut notes = Vec::new();
                        if count.failed > 0 {
                            notes.push(format!(
                                "{} {}",
                                format::count(count.failed),
                                text::GUI_FREE_UP_ITEMS_FAILED.get()
                            ));
                        }
                        if count.skipped > 0 {
                            notes.push(format!(
                                "{} {}",
                                format::count(count.skipped),
                                text::plural(
                                    count.skipped,
                                    &text::GUI_FREE_UP_ITEMS_SKIPPED_ONE,
                                    &text::GUI_FREE_UP_ITEMS_SKIPPED
                                )
                            ));
                        }
                        let notes = if notes.is_empty() {
                            String::new()
                        } else {
                            format!(" ({})", notes.join(", "))
                        };
                        self.info(format!(
                            "{} {}{COLON}{} {}{notes}. {}",
                            text::GUI_FREE_UP_DONE.get(),
                            path.display(),
                            format::count(count.marked),
                            text::plural(count.marked, &text::ITEM_ONE, &text::GUI_FREE_UP_ITEMS),
                            text::GUI_FREE_UP_RESCAN.get()
                        ));
                    }
                    Err(err) => self.error(format!(
                        "{} {}{COLON}{err}",
                        text::GUI_FREE_UP_FAILED.get(),
                        path.display()
                    )),
                }
            }
        }
        let Some(session) = self.session.as_mut() else {
            return;
        };
        let Some(job) = session.job.as_mut() else {
            return;
        };
        let mut finished = None;
        for event in job.handle.events().try_iter() {
            match event {
                ScanEvent::Progress(p) => job.progress = p,
                ScanEvent::Finished(s) => finished = Some(s),
            }
        }
        let Some(summary) = finished else { return };
        let Some(job) = session.job.take() else {
            return;
        };
        session.tree_changed();
        match job.rescan {
            None => {
                // L'espace libre a pu changer pendant le scan.
                let root = session.lock().root_path().to_path_buf();
                session.disk = DiskInfo::of(&root);
                // Parcours classique de plus de quelques secondes sous Windows sans droits
                // administrateur : signaler l'analyse rapide (lecture directe de la MFT), qui
                // ne sert à rien sur un partage réseau.
                let slow = SLOW_SCAN_HINT_AFTER < summary.progress.elapsed
                    && !summary.progress.fast_ntfs
                    && !summary.cancelled
                    && !self.elevated
                    && !session.disk.as_ref().is_some_and(|d| d.network);
                session.summary = Some(summary);
                session.scanned_at = now_secs();
                if slow {
                    self.info(text::GUI_SLOW_SCAN_HINT.get().to_string());
                }
            }
            Some(_) if summary.cancelled => {}
            Some(id) => {
                let sub = job.handle.join();
                let mut tree = session.lock();
                let path = tree.path(id);
                let unreadable = sub
                    .get(NodeId::ROOT)
                    .flags
                    .contains(scandisk_core::NodeFlags::ERROR)
                    && sub.children(NodeId::ROOT).next().is_none()
                    && tree.children(id).next().is_some();
                let grafted = if job.after_trash && unreadable {
                    tree.mark_unreadable(id);
                    true
                } else {
                    tree.graft(id, sub)
                };
                drop(tree);
                let tree = Arc::clone(&session.tree);
                session
                    .duplicates
                    .rescanned(&tree.lock().unwrap_or_else(PoisonError::into_inner));
                if job.after_trash {
                    if !grafted {
                        self.add_to_message(text::GUI_RESCAN_FAILED.get());
                    }
                } else if grafted {
                    self.info(format!(
                        "{} {}",
                        text::GUI_RESCAN_DONE.get(),
                        path.display()
                    ));
                } else {
                    self.error(text::GUI_RESCAN_FAILED.get().to_string());
                }
            }
        }
    }

    /// Préférences correspondant à l'état actuel de l'interface.
    fn current_prefs(&self, ctx: &egui::Context) -> Prefs {
        let mut prefs = Prefs {
            theme: match self.theme {
                egui::ThemePreference::System => ThemeChoice::System,
                egui::ThemePreference::Light => ThemeChoice::Light,
                egui::ThemePreference::Dark => ThemeChoice::Dark,
            },
            zoom: ctx.zoom_factor(),
            decimal_units: self.display.units == UnitSystem::Decimal,
            allocated_basis: self.display.basis == SizeKind::Allocated,
            follow_links: self.options.follow_links,
            cross_mounts: self.options.cross_mounts,
            fast_ntfs: self.options.fast_ntfs,
            export_full_tree: self.export_listing.full,
            export_with_files: self.export_listing.files,
            export_levels: self
                .export_listing
                .levels
                .map_or(0, |n| u32::try_from(n).unwrap_or(0)),
            ..self.prefs.clone()
        };
        if self.window_size.is_some() {
            prefs.window_size = self.window_size;
        }
        if self.window_position.is_some() {
            prefs.window_position = self.window_position;
        }
        if let Some(session) = &self.session {
            prefs.show_size_map = session.show_treemap;
            prefs.show_chart = session.show_chart;
            prefs.chart_types = session.chart.mode == ChartMode::Types;
            prefs.treemap_ratio = session.treemap_ratio;
            if let Some(bytes) = parse_size(&session.duplicates.min_size) {
                prefs.duplicates_min_bytes = bytes;
            }
        }
        prefs
    }

    /// Enregistre les préférences une seconde après leur dernier changement (le zoom à
    /// la molette en produit des dizaines), et à la fermeture.
    fn sync_prefs(&mut self, ctx: &egui::Context, force: bool) {
        let current = self.current_prefs(ctx);
        if current != self.prefs {
            self.prefs = current;
            self.prefs_dirty_since.get_or_insert_with(Instant::now);
        }
        let due = self
            .prefs_dirty_since
            .is_some_and(|t| force || t.elapsed() >= PREFS_DELAY);
        if due {
            if self.persist_prefs {
                let result = self.prefs.save(self.update_choice);
                self.prefs_saved(result.is_ok());
            }
            self.prefs_dirty_since = None;
        } else if self.prefs_dirty_since.is_some() {
            ctx.request_repaint_after(PREFS_DELAY);
        }
    }

    /// La case « Vérifier automatiquement » vient de changer : enregistrée tout de suite, pour
    /// qu'un échec se voie avant la fermeture.
    fn save_update_choice(&mut self, ctx: &egui::Context) {
        self.update_choice = true;
        self.prefs_dirty_since.get_or_insert_with(Instant::now);
        self.sync_prefs(ctx, true);
    }

    /// Seul le choix de la vérification automatique signale un échec. Il est alors gardé, et
    /// réessayé à l'enregistrement suivant ou à la fermeture.
    fn prefs_saved(&mut self, saved: bool) {
        if saved {
            self.update_choice = false;
        } else if self.update_choice {
            self.error(text::GUI_UPDATE_NOT_SAVED.get().to_owned());
        }
    }

    /// Exporte l'analyse affichée. L'arbre est copié sous le verrou (rapide), puis écrit
    /// dans un autre thread : un gros export (centaines de Mio) ne fige pas l'interface.
    /// Exporte l'analyse entière (`scope` = `None`) ou la seule arborescence `scope`,
    /// après le choix du fichier.
    fn export(&mut self, kind: ExportKind, scope: Option<NodeId>) {
        let Some(session) = self.session.as_ref() else {
            return;
        };
        let (label, extension) = kind.filter();
        let tree = export_tree(session, scope);
        let default_name = default_file_name(&tree, kind.prefix(), extension, session.scanned_at);
        let Some(path) = rfd::FileDialog::new()
            .add_filter(label, &[extension])
            .set_file_name(default_name)
            .save_file()
        else {
            return;
        };
        self.export_to(kind, path, scope);
    }

    /// Dossier exporté par l'écran « Rapports » : la sélection si l'option « dossier
    /// sélectionné » est cochée (dossier de la sélection pour un fichier), sinon l'analyse
    /// entière.
    fn export_scope(&self) -> Option<NodeId> {
        if !self.export_selection {
            return None;
        }
        let session = self.session.as_ref()?;
        let tree = session.lock();
        Some(chart_folder(&tree, session.view.selected)).filter(|&id| id != NodeId::ROOT)
    }

    /// Lance l'export vers `path` (sans boîte de dialogue).
    fn export_to(&mut self, kind: ExportKind, path: PathBuf, scope: Option<NodeId>) {
        let Some(session) = self.session.as_ref() else {
            return;
        };
        let whole = scope.is_none_or(|id| id == NodeId::ROOT);
        let tree = export_tree(session, scope);
        // Doublons : seulement pour l'analyse entière (leurs identifiants désignent les
        // nœuds de l'arbre complet). Erreurs : celles de l'arborescence exportée, comme à
        // l'écran, même après la réanalyse d'une partie.
        let duplicates = if whole {
            session.duplicates.current_report().cloned()
        } else {
            None
        };
        let errors = error_nodes(&tree).len() as u64;
        let scanned_at = session.scanned_at;
        let machine = session.machine.clone();
        let (units, kind_size) = (self.display.units, self.display.basis);
        let listing = self.export_listing;
        let client = Some(self.report_client.trim())
            .filter(|c| !c.is_empty())
            .map(str::to_owned);
        // Langue figée au départ : un changement de langue pendant l'écriture ne mélange
        // pas les libellés du fichier.
        let language = scandisk_core::lang::current();
        let (tx, rx) = crossbeam_channel::bounded(1);
        std::thread::spawn(move || {
            let _language = scandisk_core::lang::scoped(language);
            let options = ExportOptions {
                scanned_at,
                machine,
                client,
                errors,
                units,
                size_kind: kind_size,
                listing,
            };
            let result = write_export(kind, &tree, &path, options, duplicates.as_ref())
                .map(|()| path.clone())
                .map_err(|e| (path.clone(), e.to_string()));
            let _ = tx.send(result);
        });
        self.export_rx = Some(rx);
        self.info(text::GUI_EXPORT_RUNNING.get().to_string());
    }

    /// Choisit un fichier `.scandisk`.
    fn pick_snapshot() -> Option<PathBuf> {
        rfd::FileDialog::new()
            .add_filter(text::GUI_FILTER_SCAN.get(), &[snapshot::EXTENSION])
            .pick_file()
    }

    fn read_snapshot(path: &Path) -> Result<(Tree, SnapshotMeta), String> {
        File::open(path)
            .map_err(|e| e.to_string())
            .and_then(|f| snapshot::load(BufReader::new(f)).map_err(|e| e.to_string()))
    }

    /// Rouvre une analyse enregistrée à la place de l'analyse affichée.
    fn open_snapshot(&mut self) {
        if self.busy() {
            return;
        }
        if let Some(path) = ScanDiskApp::pick_snapshot() {
            self.open_snapshot_file(path);
        }
    }

    fn open_snapshot_file(&mut self, path: PathBuf) {
        match ScanDiskApp::read_snapshot(&path) {
            Ok((tree, meta)) => {
                let root = tree.root();
                let progress = ProgressSnapshot {
                    files: u64::from(root.files),
                    dirs: u64::from(root.dirs),
                    bytes: root.logical,
                    errors: meta.errors,
                    ..ProgressSnapshot::default()
                };
                let mut session = Session::new(Arc::new(Mutex::new(tree)), None, &self.prefs);
                session.summary = Some(ScanSummary {
                    cancelled: false,
                    progress,
                });
                session.scanned_at = meta.scanned_at;
                session.machine = meta.machine;
                self.remember_scan(&path, true);
                session.loaded_from = Some(path);
                // Analyse d'une autre date, voire d'une autre machine : l'espace actuel du
                // disque n'aurait pas de sens à côté.
                session.disk = None;
                self.session = Some(session);
                self.programs.open = false;
                self.trash_request = None;
                self.free_up_request = None;
                self.message = None;
            }
            Err(e) => {
                self.remember_scan(&path, false);
                self.error(format!(
                    "{} {}{COLON}{e}",
                    text::GUI_OPEN_FAILED.get(),
                    path.display()
                ));
            }
        }
    }

    /// Ajoute `path` en tête des analyses récentes (`keep`) ou l'en retire (fichier
    /// illisible ou disparu).
    fn remember_scan(&mut self, path: &Path, keep: bool) {
        let before = self.prefs.recent_scans.clone();
        if keep {
            self.prefs.remember_scan(path);
        } else {
            self.prefs.recent_scans.retain(|p| p != path);
        }
        if self.prefs.recent_scans != before {
            self.prefs_dirty_since.get_or_insert_with(Instant::now);
        }
    }

    /// Ajoute un rapport ou un export écrit en tête des rapports récents.
    fn remember_report(&mut self, path: &Path) {
        let before = self.prefs.recent_reports.clone();
        self.prefs.remember_report(path);
        if self.prefs.recent_reports != before {
            self.prefs_dirty_since.get_or_insert_with(Instant::now);
        }
    }

    /// Compare l'analyse affichée à une analyse enregistrée (onglet « Évolution »).
    fn compare_snapshot(&mut self) {
        if self.busy() {
            return;
        }
        if let Some(path) = ScanDiskApp::pick_snapshot() {
            self.compare_with_file(&path);
        }
    }

    fn compare_with_file(&mut self, path: &Path) {
        let (old, meta) = match ScanDiskApp::read_snapshot(path) {
            Ok(loaded) => loaded,
            Err(e) => {
                self.error(format!(
                    "{} {}{COLON}{e}",
                    text::GUI_OPEN_FAILED.get(),
                    path.display()
                ));
                return;
            }
        };
        let Some(session) = self.session.as_mut() else {
            return;
        };
        let diff = compare(
            &old,
            &session.lock(),
            self.display.basis,
            CompareOptions::default(),
        );
        session.changes.set(Comparison {
            diff,
            old_date: meta.scanned_at,
            old_root: old.root_path().to_path_buf(),
            old_machine: meta.machine,
            new_machine: session.machine.clone(),
        });
        session.tab = Tab::Changes;
        self.programs.open = false;
    }

    /// `--compare` : compare dès que l'analyse est terminée.
    fn auto_start_compare(&mut self) {
        if self.busy() || self.session.is_none() {
            return;
        }
        if let Some(path) = self.auto_compare.take() {
            self.compare_with_file(&path);
        }
    }

    /// `--verify-copy` : ouvre « Migration › Après la copie » et vérifie la copie dès que
    /// l'analyse de la source est terminée.
    fn auto_start_verify(&mut self, ctx: &egui::Context) {
        if self.busy() {
            return;
        }
        let Some(session) = self.session.as_mut() else {
            return;
        };
        let Some((copy, content)) = self.auto_verify.take() else {
            return;
        };
        match platform::resolve_arg(&copy) {
            Ok(copy) => {
                session.tab = Tab::Migration;
                session.migration.pane = crate::migration_view::Pane::After;
                session.migration.copy_root = Some(copy);
                session.migration.verify_content = content;
                let tree = Arc::clone(&session.tree);
                let tree = tree.lock().unwrap_or_else(PoisonError::into_inner);
                session
                    .migration
                    .start_check(&tree, self.options.clone(), ctx);
            }
            Err(err) => self.error(format!("{}{COLON}{err}", text::GUI_CHECK_FAILED.get())),
        }
    }

    /// `--duplicates` : démarre la recherche dès que l'analyse est terminée.
    fn auto_start_duplicates(&mut self, ctx: &egui::Context) {
        if !self.auto_duplicates || self.busy() {
            return;
        }
        if let Some(session) = self.session.as_mut() {
            self.auto_duplicates = false;
            let tree = Arc::clone(&session.tree);
            let tree = tree.lock().unwrap_or_else(PoisonError::into_inner);
            session.duplicates.start(&tree, ctx);
        }
    }

    fn handle_programs(&mut self, event: ProgramsEvent) {
        match event {
            ProgramsEvent::Message { text, error: true } => self.error(text),
            ProgramsEvent::Message { text, error: false } => self.info(text),
            ProgramsEvent::Launched => self.message = None,
            ProgramsEvent::Removed(folder) => self.update_removed(&folder),
        }
    }

    /// Un programme vient d'être désinstallé : son dossier est réanalysé s'il est encore là, ou
    /// retiré de l'arbre s'il a disparu. Le dossier parent n'est pas touché.
    fn update_removed(&mut self, folder: &Path) {
        let Some(session) = self.session.as_mut().filter(|s| s.menu_state().live()) else {
            return;
        };
        let Some(id) = programs::node_at(&session.lock(), folder).filter(|&id| id != NodeId::ROOT)
        else {
            return;
        };
        match std::fs::symlink_metadata(folder) {
            Ok(_) => self.start_rescan(id),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                forget_removed(session, id);
            }
            Err(_) => {}
        }
    }

    fn handle_action(&mut self, ctx: &egui::Context, action: ViewAction) {
        let Some(session) = self.session.as_ref() else {
            return;
        };
        match action {
            ViewAction::Reveal(id) => actions::reveal(&session.lock().path(id)),
            ViewAction::CopyPath(id) => {
                let path = session.lock().path(id).to_string_lossy().into_owned();
                ctx.copy_text(path.clone());
                self.info(format!("{} {path}", text::GUI_COPIED.get()));
            }
            ViewAction::CopyUnread => {
                let tree = session.lock();
                let unread = session.unread.as_deref().unwrap_or_default().iter();
                let paths: Vec<String> = unread
                    .map(|&id| tree.path(id).to_string_lossy().into_owned())
                    .collect();
                drop(tree);
                ctx.copy_text(paths.join("\n"));
                self.info(text::GUI_ERRORS_COPIED.get().to_owned());
            }
            ViewAction::Rescan(id) => self.start_rescan(id),
            ViewAction::Trash(id) => {
                if session.menu_state().can_trash(&session.lock(), id) {
                    let checked = actions::open_target(&session.lock(), id, &self.options);
                    match checked {
                        Ok(target) => {
                            let size = match target.shared {
                                Some(real) => real.logical,
                                None => session.lock().get(id).logical,
                            };
                            self.trash_no_bin = (self.recycle_check)(&target.path, size).err();
                            self.trash_seen = Some(target);
                            self.trash_request = Some(id);
                            self.trash_armed = DeleteArming::default();
                            self.start_recheck(ctx, id);
                        }
                        Err(reason) => {
                            let path = session.lock().path(id);
                            self.error(format!(
                                "{} {}{COLON}{reason}",
                                text::GUI_TRASH_FAILED.get(),
                                path.display()
                            ));
                        }
                    }
                }
            }
            ViewAction::ShowInTree(id) => {
                if let Some(session) = self.session.as_mut() {
                    let tree = Arc::clone(&session.tree);
                    let tree = tree.lock().unwrap_or_else(PoisonError::into_inner);
                    session.view.focus(&tree, id);
                    session.tab = Tab::Tree;
                }
            }
            ViewAction::Export(id, format) => self.export(format.into(), Some(id)),
            ViewAction::Uninstall(index) => {
                let list = self.programs.list();
                if let Some(program) = list.as_ref().and_then(|list| list.programs.get(index)) {
                    self.programs.request(program.clone(), ctx);
                }
            }
            ViewAction::TypesOf(id) => {
                if let Some(session) = self.session.as_mut() {
                    session.types.set_scope(id);
                    session.tab = Tab::Types;
                }
            }
            ViewAction::Shortcut(id, shortcut) => match shortcut {
                Shortcut::Uninstall => actions::open_uninstall(),
                Shortcut::DiskCleanup => actions::open_disk_cleanup(&session.lock().path(id)),
                Shortcut::FreeUpSpace => {
                    let path = session.lock().path(id);
                    match (self.free_up_check)(&path) {
                        Ok(()) => self.free_up_request = Some(id),
                        Err(refusal) => self.error(format!(
                            "{} {}{COLON}{refusal}",
                            text::GUI_FREE_UP_FAILED.get(),
                            path.display()
                        )),
                    }
                }
            },
        }
    }

    /// Lance « Libérer de l'espace » dans un thread ; le résultat arrive par `poll`.
    fn start_free_up(&mut self, id: NodeId) {
        let Some(session) = self.session.as_ref() else {
            return;
        };
        let path = session.lock().path(id);
        let (tx, rx) = crossbeam_channel::bounded(1);
        std::thread::spawn(move || {
            let result = platform::free_up_space(&path);
            let _ = tx.send((path, result));
        });
        self.free_up_rx = Some(rx);
    }

    /// Fichier à supprimer depuis l'écran « Doublons » : relit tout de suite ce fichier et
    /// l'exemplaire qui resterait, car l'un ou l'autre a pu changer depuis la recherche.
    fn start_recheck(&mut self, ctx: &egui::Context, id: NodeId) {
        self.trash_recheck = self
            .session
            .as_ref()
            .filter(|session| session.tab == Tab::Duplicates && !self.programs.open)
            .and_then(|session| {
                let tree = session.lock();
                let other = session.duplicates.other_copy(&tree, id)?;
                Some(TrashRecheck::start(ctx, tree.path(id), tree.path(other)))
            });
    }

    fn confirm_trash(&mut self, id: NodeId) {
        let seen = self.trash_seen.take();
        let no_bin = self.trash_no_bin.take();
        let Some(session) = self
            .session
            .as_mut()
            .filter(|s| s.menu_state().can_trash(&s.lock(), id))
        else {
            return;
        };
        let checked = match &seen {
            Some(seen) => actions::confirm_target(&session.lock(), id, seen, &self.options),
            None => Err(text::GUI_TRASH_CHANGED.get()),
        };
        let target = match checked {
            Ok(target) => target,
            Err(reason) => {
                let path = session.lock().path(id);
                self.error(format!(
                    "{} {}{COLON}{reason}",
                    text::GUI_TRASH_FAILED.get(),
                    path.display()
                ));
                return;
            }
        };
        let path = target.path.clone();
        let shared = match target.shared {
            Some(_) => format!(". {}", text::GUI_TRASH_SHARED_DONE.get()),
            None => String::new(),
        };
        if no_bin.is_some() {
            match actions::delete_permanently(&target) {
                Ok(()) => {
                    forget_removed(session, id);
                    self.info(format!(
                        "{} {}{shared}",
                        text::GUI_DELETE_DONE.get(),
                        path.display()
                    ));
                }
                Err(actions::TrashError::Changed) => self.error(format!(
                    "{} {}{COLON}{}",
                    text::GUI_DELETE_FAILED.get(),
                    path.display(),
                    text::GUI_TRASH_CHANGED.get()
                )),
                Err(err) => {
                    let err = match err {
                        actions::TrashError::Failed(err) => err,
                        other => format!("{other:?}"),
                    };
                    let partial = if path.is_dir() {
                        format!(" {}", text::GUI_DELETE_PARTIAL.get())
                    } else {
                        String::new()
                    };
                    self.error(format!(
                        "{} {}{COLON}{err}.{partial}",
                        text::GUI_DELETE_FAILED.get(),
                        path.display()
                    ));
                }
            }
            return;
        }
        match actions::trash(&target) {
            Ok(()) => {
                forget_removed(session, id);
                self.info(format!(
                    "{} {}{shared}",
                    text::GUI_TRASH_DONE.get(),
                    path.display()
                ));
            }
            // Windows l'aurait supprimé définitivement : rien n'est fait, et la confirmation
            // de suppression définitive s'ouvre à la place.
            Err(actions::TrashError::NotRecycled) => {
                let checked = actions::open_target(&session.lock(), id, &self.options);
                match checked {
                    Ok(target) => {
                        self.trash_seen = Some(target);
                        self.trash_no_bin = Some(NoRecycleBin::Refused);
                        self.trash_request = Some(id);
                        self.trash_armed = DeleteArming::default();
                    }
                    Err(reason) => self.error(trash_failed_message(&path, reason, true)),
                }
            }
            Err(actions::TrashError::Changed) => {
                self.error(trash_failed_message(
                    &path,
                    text::GUI_TRASH_CHANGED.get(),
                    false,
                ));
            }
            Err(actions::TrashError::Failed(err)) => {
                let still_there = std::fs::symlink_metadata(&path).is_ok();
                self.error(trash_failed_message(&path, &err, still_there));
            }
            // Le système n'a rendu compte de rien : ni réussite ni échec annoncés, et
            // l'élément (dossier) ou son emplacement d'origine (fichier) est réanalysé.
            Err(actions::TrashError::Unknown) => {
                self.error(text::GUI_TRASH_UNKNOWN.fill(path.display()));
                self.rescan_after_trash(id, &path);
            }
            // Une partie a déjà été traitée : le message dit quoi, et l'élément ou son
            // emplacement d'origine est réanalysé pour montrer ce qui reste.
            Err(actions::TrashError::Partial {
                recycled,
                deleted,
                reason,
            }) => {
                self.error(partial_trash_message(
                    &path,
                    reason.as_deref(),
                    recycled,
                    deleted,
                ));
                self.rescan_after_trash(id, &path);
            }
        }
    }

    fn update_title(&mut self, ctx: &egui::Context) {
        let app = if self.portable {
            format!("{} {}", text::GUI_APP_TITLE.get(), text::GUI_PORTABLE.get())
        } else {
            text::GUI_APP_TITLE.get().to_string()
        };
        let title = match &self.session {
            Some(s) => format!("{app} — {}", s.lock().root_path().display()),
            None => app,
        };
        if title != self.title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.title = title;
        }
    }

    /// Unités ou taille de référence changées : vues à recalculer.
    /// Langue choisie dans Réglages, appliquée tout de suite : les vues recalculent leurs
    /// libellés, et les tailles saisies (doublons, recherche) passent aux unités de la
    /// nouvelle langue. Le choix est enregistré, même « Système ».
    pub(crate) fn set_language(&mut self, choice: LanguageChoice) {
        let before = scandisk_core::lang::current();
        self.prefs.language = Some(choice);
        self.prefs_dirty_since.get_or_insert_with(Instant::now);
        let after = choice.resolve();
        scandisk_core::lang::set(after);
        if after == before {
            return;
        }
        // Le bandeau a été mis en forme dans l'ancienne langue : il est retiré.
        self.message = None;
        self.news = self.news.as_ref().map(help::News::relocalized);
        self.display_changed();
        if let Some(s) = self.session.as_mut() {
            for input in [&mut s.duplicates.min_size, &mut s.search.min_size] {
                *input = localize_size_input(input, before);
            }
        }
    }

    fn display_changed(&mut self) {
        if let Some(s) = self.session.as_mut() {
            s.view.invalidate();
            s.types.invalidate();
            s.ages.invalidate();
            s.search.invalidate();
            s.chart.invalidate();
            s.report_preview = None;
        }
    }

    /// Bandeau d'une version plus récente, et sa réponse.
    fn update_banner(&mut self, ui: &mut egui::Ui) {
        match self.updates.banner(ui) {
            Some(Choice::Open) => {
                self.updates.open(ui.ctx());
            }
            Some(Choice::Ignore) => {
                let saved = self.updates.ignore();
                if !saved {
                    self.error(text::GUI_UPDATE_NOT_SAVED.get().to_owned());
                }
            }
            None => {}
        }
    }

    fn message_bar(&mut self, ui: &mut egui::Ui) {
        let Some(message) = &self.message else { return };
        if let Some((path, detail)) = &message.failure {
            match failure_card(ui, &message.text, path) {
                Some(FailureChoice::Copy) => ui.ctx().copy_text(detail.clone()),
                Some(FailureChoice::PickFolder) => self.pick_folder(),
                Some(FailureChoice::Close) => self.message = None,
                None => {}
            }
            return;
        }
        let palette = Palette::of(ui);
        let (frame, icon, color) = if message.error {
            let ink = palette.danger.ink;
            (notice(&palette.danger), Icon::Alert, ink)
        } else {
            (news(palette), Icon::Info, palette.accent_ink)
        };
        let mut close = false;
        frame.show(ui, |ui| {
            ui.horizontal(|ui| {
                let (rect, _) =
                    ui.allocate_exact_size(egui::Vec2::splat(18.0), egui::Sense::hover());
                icons::paint(ui.painter(), rect, icon, color);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    close = icons::quiet(ui, Icon::Close, text::GUI_DISMISS.get()).clicked();
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.add(egui::Label::new(&message.text).wrap());
                    });
                });
            });
        });
        if close {
            self.message = None;
        }
    }

    /// Barre d'état : l'élément choisi et son chemin entier, à copier, ou l'avancement d'une
    /// analyse ; à droite, sa durée, puis l'ordinateur et la session. Ce qui n'a pas la place est
    /// au survol.
    fn status_bar(&self, ui: &mut egui::Ui, actions: &mut Vec<ViewAction>) {
        let Some(session) = &self.session else { return };
        let small = egui::TextStyle::Small.resolve(ui.style());
        let weak = ui.visuals().weak_text_color();
        let galley = |ui: &egui::Ui, text: &str| {
            let painter = ui.painter();
            painter.layout_no_wrap(text.to_owned(), small.clone(), weak)
        };
        let machine = session.machine.summary();
        let state = session.job.is_none().then(|| Self::scan_done(session));
        let state = state.unwrap_or_default();
        let chosen = session
            .chosen()
            .filter(|_| session.job.is_none() && !self.programs.open);
        let state_beside = chosen.is_some() && !state.is_empty();
        let machine_galley = galley(ui, &machine);
        let state_galley = galley(ui, &state);
        let mut room = ui.available_width() - STATUS_LEAST;
        if session.job.is_some() {
            room -= STATUS_LEAST;
        }
        let mut fits = |galley: &Arc<egui::Galley>| {
            room -= galley.size().x + 25.0;
            room >= 0.0
        };
        let state_shown = state_beside && fits(&state_galley);
        let machine_shown = fits(&machine_galley) && (state_shown || !state_beside);
        let mut hidden = Vec::new();
        if state_beside && !state_shown {
            hidden.push(state.as_str());
        }
        if !machine_shown {
            hidden.push(machine.as_str());
        }
        let size = egui::Vec2::new(ui.available_width(), STATUS_HEIGHT);
        let area = egui::Rect::from_min_size(ui.cursor().min, size);
        let whole = ui.interact(area, ui.scope_id().with("status"), egui::Sense::hover());
        if !hidden.is_empty() {
            whole.on_hover_text(hidden.join("\n"));
        }
        let layout = egui::Layout::right_to_left(egui::Align::Center);
        ui.allocate_ui_with_layout(size, layout, |ui| {
            ui.set_min_height(size.y);
            if machine_shown {
                ui.label(machine_galley);
                if state_shown || !state_beside {
                    let (line, _) =
                        ui.allocate_exact_size(egui::Vec2::new(1.0, 14.0), egui::Sense::hover());
                    let color = Palette::of(ui).neutral_soft;
                    ui.painter().rect_filled(line, 0.0, color);
                }
            }
            if state_shown {
                ui.label(state_galley);
            }
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                let Some(id) = chosen else {
                    match &session.job {
                        Some(job) => self.scan_running(ui, session, job),
                        None => {
                            ui.add(egui::Label::new(egui::RichText::new(&state).weak()).truncate());
                        }
                    }
                    return;
                };
                ui.label(egui::RichText::new(text::GUI_STATUS_CHOSEN.get()).weak());
                let path = session.lock().path(id).to_string_lossy().into_owned();
                let room = ui.available_width() - 40.0;
                elided_label(ui, &path, ui.visuals().text_color(), room);
                if icons::quiet(ui, Icon::Copy, text::GUI_MENU_COPY.get()).clicked() {
                    actions.push(ViewAction::CopyPath(id));
                }
            });
        });
    }

    /// Avancement de l'analyse.
    fn scan_running(&self, ui: &mut egui::Ui, session: &Session, job: &Job) {
        ui.add(egui::Spinner::new().size(14.0).color(Palette::of(ui).gauge));
        let p = &job.progress;
        let what = match job.rescan {
            None => text::GUI_STATUS_SCANNING.get().to_string(),
            Some(id) => format!(
                "{} {}",
                text::GUI_STATUS_RESCANNING.get(),
                session.lock().path(id).display()
            ),
        };
        let counts = format!(
            "{what} · {} {} · {} · {} {} · {} {}",
            format::count(p.files + p.dirs),
            text::plural(p.files + p.dirs, &text::ITEM_ONE, &text::GUI_STATUS_ITEMS),
            format_size(p.bytes, self.display.units),
            format::count(p.items_per_sec() as u64),
            text::GUI_STATUS_PER_SEC.get(),
            format::count(p.errors),
            text::plural(
                p.errors,
                &text::GUI_STATUS_ERROR_ONE,
                &text::GUI_STATUS_ERRORS
            ),
        );
        ui.add(egui::Label::new(counts).truncate());
        let path = p.current_path.to_string_lossy();
        if ui.available_width() > 40.0 {
            ui.add(egui::Label::new(egui::RichText::new(path).weak()).truncate());
        }
    }

    /// Durée de l'analyse terminée, ou son origine si elle a été rouverte.
    fn scan_done(session: &Session) -> String {
        if let Some(path) = &session.loaded_from {
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            return format!(
                "{} {} · {name}",
                text::GUI_LOADED_FROM.get(),
                format::date(Some(session.scanned_at))
            );
        }
        let Some(summary) = &session.summary else {
            return String::new();
        };
        // Les chiffres clés sont dans la ligne de résumé : ici, la durée seule.
        let head = if summary.cancelled {
            text::GUI_STATUS_CANCELLED.get()
        } else {
            text::GUI_STATUS_DONE.get()
        };
        let method = if summary.progress.fast_ntfs {
            format!(" ({})", text::CLI_FAST_NTFS.get())
        } else {
            String::new()
        };
        format!(
            "{head} {}{method}",
            format::duration(summary.progress.elapsed)
        )
    }

    fn trash_dialog(&mut self, ctx: &egui::Context) {
        let Some(id) = self.trash_request else {
            self.trash_recheck = None;
            return;
        };
        let Some(session) = self
            .session
            .as_ref()
            .filter(|s| s.menu_state().can_trash(&s.lock(), id))
        else {
            self.trash_request = None;
            self.trash_recheck = None;
            return;
        };
        let compared = self.trash_recheck.as_mut().map(|recheck| {
            let outcome = recheck.outcome();
            (outcome, recheck.other.display().to_string())
        });
        let comparing = matches!(compared, Some((None, _)));
        let no_bin = self.trash_no_bin;
        let (in_programs, of_program) = match no_bin {
            Some(_) => (
                &text::GUI_DELETE_PROGRAM_WARNING,
                &text::GUI_DELETE_INSTALLED_WARNING,
            ),
            None => (
                &text::GUI_TRASH_PROGRAM_WARNING,
                &text::GUI_TRASH_INSTALLED_WARNING,
            ),
        };
        let (path, size, is_dir, elsewhere, warning, installed, poor, other_why) = {
            let tree = session.lock();
            let node = tree.get(id);
            let needed = self.trash_recheck.is_some() && session.duplicates.needed(id);
            let warning = if crate::view::in_program_folder(&tree, id) {
                Some(in_programs.get())
            } else {
                needed.then(|| text::GUI_DUP_NEEDED.get())
            };
            let installed = tree
                .real_path(id)
                .and_then(|real| self.programs.uninstallable_at(&real))
                .map(|name| of_program.fill(name));
            let compared = self.trash_recheck.as_ref().map(|_| &session.duplicates);
            let poor = compared.and_then(|view| view.poor_copy_left(&tree, id, no_bin.is_some()));
            let other_why = compared.and_then(|view| view.other_why(&tree, id));
            (
                tree.path(id),
                node.logical,
                node.is_dir(),
                node.flags.contains(scandisk_core::NodeFlags::SKIPPED),
                warning,
                installed,
                poor,
                other_why,
            )
        };
        self.trash_warning = warning;
        // L'autre exemplaire est lui aussi dans la corbeille : « rien n'est supprimé » rassurerait
        // à tort.
        let both_in_trash = poor.is_some() && other_why == Some(scandisk_core::sides::Why::Trash);
        let warning = installed.or(warning.map(str::to_owned));
        let shared = self.trash_seen.as_ref().and_then(|target| target.shared);
        let mounts = self.trash_seen.as_ref().map(|target| target.mounts.clone());
        let mounts = mounts.unwrap_or_default();
        let again = self.trash_recheck.as_ref().is_some_and(|r| r.again);
        let (armed, first_frame) = if no_bin.is_some() || again {
            let (now, held) = ctx.input(|i| {
                (
                    i.time,
                    i.pointer.any_down()
                        || i.key_down(egui::Key::Enter)
                        || i.key_down(egui::Key::Space),
                )
            });
            let state = self.trash_armed.update(now, held);
            if !state.0 {
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
            }
            state
        } else {
            (true, false)
        };
        let armed = armed && !comparing;
        let mut decision = None;
        modal(ctx, "trash-confirm", 480.0, |ui| {
            ui.heading(match no_bin {
                Some(_) => text::GUI_DELETE_TITLE.get(),
                None => text::GUI_TRASH_TITLE.get(),
            });
            ui.add_space(6.0);
            // L'avertissement et les boutons restent visibles, même avec des chemins longs dans une
            // petite fenêtre : seul le détail défile.
            let mut other = None;
            if let Some((outcome, path)) = compared {
                other = recheck_notice(ui, outcome).map(|label| (label, path));
            }
            let used = ui.min_rect().height();
            egui::ScrollArea::vertical()
                .id_salt("trash-details")
                .max_height((ctx.content_rect().height() - used - DIALOG_REST).max(20.0))
                .show(ui, |ui| {
                    ui.label(egui::RichText::new(path.to_string_lossy()).medium());
                    if let Some(real) = shared {
                        let size = format_size(real.logical, self.display.units);
                        let counts = counts_label(real.files.into(), real.dirs.into());
                        ui.label(format!("{size} · {counts}"));
                        // Un second chemin monté dans le dossier garde son contenu à sa place
                        // d'origine : c'est l'avertissement sur les montages qui vaut alors.
                        if elsewhere || mounts.is_empty() {
                            ui.add_space(6.0);
                            let note = egui::RichText::new(text::GUI_TRASH_SHARED.get());
                            ui.label(note.color(ui.visuals().warn_fg_color));
                        }
                        if real.unread > 0 {
                            let note = egui::RichText::new(text::GUI_TRASH_SHARED_UNREAD.get());
                            ui.label(note.medium().color(ui.visuals().warn_fg_color));
                        }
                    } else {
                        ui.label(format_size(size, self.display.units));
                    }
                    ui.add_space(6.0);
                    if !mounts.is_empty() {
                        let note = egui::RichText::new(text::GUI_TRASH_MOUNTS.get());
                        ui.label(note.medium().color(ui.visuals().warn_fg_color));
                        for (place, _) in &mounts {
                            ui.label(egui::RichText::new(place.to_string_lossy()).weak());
                        }
                        ui.add_space(6.0);
                    }
                    if let Some((label, other)) = other {
                        let why = other_why.map(|why| format!(" ({})", why.label()));
                        let why = why.unwrap_or_default();
                        let line = format!("{} {other}{why}", label.get());
                        ui.label(egui::RichText::new(line).weak());
                        ui.add_space(6.0);
                    }
                    for warning in [poor, warning].into_iter().flatten() {
                        let tint = &Palette::of(ui).warning;
                        let frame = widgets::notice(tint);
                        widgets::message(ui, frame, Icon::Alert, tint.strong, tint.ink, &warning);
                        ui.add_space(6.0);
                    }
                    match no_bin {
                        Some(reason) => ui.label(
                            egui::RichText::new(reason.warning())
                                .strong()
                                .color(ui.visuals().error_fg_color),
                        ),
                        None if !mounts.is_empty() => ui.label(text::GUI_TRASH_MOUNTS_NOTE.get()),
                        None if is_dir => ui.label(text::GUI_TRASH_DIR_NOTE.get()),
                        None if both_in_trash => ui.label(text::GUI_DUP_RESTORE_NOTE.get()),
                        None => ui.label(text::GUI_TRASH_FILE_NOTE.get()),
                    };
                });
            if no_bin.is_some() {
                dialog_buttons(ui, |ui| {
                    let delete = ui
                        .add_enabled_ui(armed, |ui| {
                            icons::danger(ui, Icon::Trash, text::GUI_DELETE_CONFIRM.get())
                        })
                        .inner;
                    if armed && delete.clicked() {
                        decision = Some(true);
                    }
                    // Annuler a le focus à l'ouverture, y compris quand la boîte se rouvre
                    // après un refus tardif : Entrée n'efface rien.
                    let cancel = icons::wide(ui, text::GUI_TRASH_CANCEL.get());
                    if first_frame || ui.memory(|m| m.focused().is_none()) {
                        focus(&cancel);
                    }
                    if cancel.clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                        decision = Some(false);
                    }
                });
                return;
            }
            dialog_buttons(ui, |ui| {
                let label = text::GUI_TRASH_CONFIRM.get();
                let trash = ui.add_enabled_ui(armed, |ui| icons::danger(ui, Icon::Trash, label));
                if trash.inner.clicked() {
                    decision = Some(true);
                }
                let cancel = icons::wide(ui, text::GUI_TRASH_CANCEL.get());
                if ui.memory(|m| m.focused().is_none()) {
                    focus(&cancel);
                }
                if cancel.clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    decision = Some(false);
                }
            });
        });
        match decision {
            // Comparer de nouveau, et avertir s'il le faut, avant de supprimer.
            Some(true) if self.trash_recheck.as_ref().is_some_and(|r| r.outdated()) => {
                self.start_recheck(ctx, id);
                // Un double-clic ne doit pas confirmer avant que le résultat soit lu.
                self.trash_armed = DeleteArming::default();
                if let Some(recheck) = &mut self.trash_recheck {
                    recheck.again = true;
                }
            }
            Some(true) => {
                self.trash_request = None;
                self.trash_recheck = None;
                self.confirm_trash(id);
                // Rouverte en suppression définitive après un refus de Windows.
                if self.trash_request.is_some() {
                    self.start_recheck(ctx, id);
                }
            }
            Some(false) => {
                self.trash_request = None;
                self.trash_recheck = None;
                self.trash_no_bin = None;
            }
            None => {}
        }
    }

    fn free_up_dialog(&mut self, ctx: &egui::Context) {
        let Some(id) = self.free_up_request else {
            return;
        };
        let Some(session) = self.session.as_ref() else {
            self.free_up_request = None;
            return;
        };
        let (path, size) = {
            let tree = session.lock();
            (tree.path(id), tree.get(id).allocated)
        };
        let mut decision = None;
        modal(ctx, "free-up-confirm", 480.0, |ui| {
            ui.heading(text::GUI_FREE_UP_TITLE.get());
            ui.add_space(6.0);
            ui.label(egui::RichText::new(path.to_string_lossy()).medium());
            ui.label(format_size(size, self.display.units));
            ui.add_space(6.0);
            ui.label(text::GUI_FREE_UP_NOTE.get());
            dialog_buttons(ui, |ui| {
                let label = text::GUI_FREE_UP_CONFIRM.get();
                if icons::primary(ui, Some(Icon::Network), label).clicked() {
                    decision = Some(true);
                }
                if icons::wide(ui, text::GUI_CANCEL.get()).clicked()
                    || ui.input(|i| i.key_pressed(egui::Key::Escape))
                {
                    decision = Some(false);
                }
            });
        });
        match decision {
            Some(true) => {
                self.free_up_request = None;
                self.start_free_up(id);
            }
            Some(false) => self.free_up_request = None,
            None => {}
        }
    }
}

impl eframe::App for ScanDiskApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.frame_ui(ui);
        let ctx = ui.ctx().clone();
        self.track_window(&ctx);
        self.sync_prefs(&ctx, false);
    }

    fn on_exit(&mut self) {
        if (self.prefs_dirty_since.is_some() || self.update_choice) && self.persist_prefs {
            let _ = self.prefs.save(self.update_choice);
        }
    }
}

impl ScanDiskApp {
    /// Dès que l'écran est connu, une fois : fenêtre trop grande réduite et centrée,
    /// fenêtre perdue hors des écrans ramenée (voir [`window::fit`]). Ensuite, sa taille
    /// et sa position sont notées pour les préférences, sauf agrandie ou réduite.
    fn track_window(&mut self, ctx: &egui::Context) {
        let info = ctx.input(|i| i.viewport().clone());
        let inner = ctx.content_rect().size();
        if !self.window_checked {
            // Un zoom enregistré prend effet pendant la première image : egui lui donne alors
            // une taille fictive, et celle de l'écran est encore sans zoom.
            if ctx.cumulative_frame_nr() == 0 {
                ctx.request_repaint();
                return;
            }
            let Some(monitor) = info.monitor_size else {
                return;
            };
            self.window_checked = true;
            let ppp = ctx.pixels_per_point();
            let px = |v: f32| (v * ppp).round() as i32;
            let area = info.outer_rect.and_then(|o| {
                platform::work_area(
                    [px(o.min.x), px(o.min.y), px(o.width()), px(o.height())],
                    [px(o.center().x), px(o.min.y + window::TITLE_PROBE)],
                )
            });
            // Sans l'origine de l'écran (Linux), seule la taille est corrigée.
            let (screen, outer, reachable) = match area {
                Some((r, reachable)) => (
                    egui::Rect::from_min_size(
                        egui::pos2(r[0] as f32 / ppp, r[1] as f32 / ppp),
                        egui::vec2(r[2] as f32 / ppp, r[3] as f32 / ppp),
                    ),
                    info.outer_rect,
                    reachable,
                ),
                None => (
                    egui::Rect::from_min_size(egui::Pos2::ZERO, monitor),
                    None,
                    true,
                ),
            };
            // Le gestionnaire de fenêtres peut avoir agrandi à l'ouverture une fenêtre trop
            // grande : la taille enregistrée est corrigée quand même.
            let zoom = ctx.zoom_factor();
            let saved = self.prefs.window_size.map(|s| egui::Vec2::from(s) / zoom);
            if let Some((size, _)) = saved.and_then(|s| window::fit(s, None, screen, true)) {
                self.window_size = Some((size * zoom).into());
            }
            if let Some((size, position)) = window::fit(inner, outer, screen, reachable) {
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(size));
                if let Some(position) = position {
                    ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(position));
                }
            }
            return;
        }
        let special = [info.maximized, info.minimized, info.fullscreen]
            .into_iter()
            .any(|state| state == Some(true));
        if special {
            return;
        }
        let zoom = ctx.zoom_factor();
        self.window_size = Some((inner * zoom).into());
        if let Some(outer) = info.outer_rect {
            self.window_position = Some((outer.min.to_vec2() * zoom).into());
        }
    }

    /// Ctrl + F : le champ de recherche de « Programmes » s'il est affiché, sinon l'écran
    /// « Recherche » de l'analyse.
    fn open_search(&mut self) {
        self.sidebar_over = false;
        if self.programs.open {
            self.programs.focus_search = true;
        } else if let Some(session) = self.session.as_mut() {
            session.tab = Tab::Search;
            session.search.focus_name = true;
        }
    }

    /// Un dialogue ou un menu est ouvert : le clavier ne va pas à ce qui est derrière.
    fn dialog_open(&self, ctx: &egui::Context) -> bool {
        self.news.is_some()
            || ctx.memory(|memory| memory.top_modal_layer().is_some())
            || egui::Popup::is_any_open(ctx)
    }

    /// Une image complète de l'interface (séparée d'eframe pour les tests sans fenêtre).
    fn frame_ui(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        note_keyboard(&ctx);
        // Ctrl + molette (ou pincement sur pavé tactile) : zoom de toute l'interface.
        // Ctrl +, Ctrl − et Ctrl 0 sont gérés directement par eframe.
        let zoom_delta = ctx.input(|i| i.zoom_delta());
        if zoom_delta != 1.0 {
            style::set_zoom(&ctx, ctx.zoom_factor() * zoom_delta);
        }
        self.poll();
        for event in self.programs.poll(&ctx) {
            self.handle_programs(event);
        }
        let choice = self.update_choice;
        self.prefs.update_check = self.updates.poll(&ctx, self.prefs.update_check, || {
            choice || Prefs::stored_update_check() != Some(false)
        });
        if let Some(page) = self.updates.unopened() {
            self.info(text::GUI_UPDATE_PAGE.fill(page));
        }
        let find = egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, egui::Key::F);
        if !self.dialog_open(&ctx) && ctx.input_mut(|input| input.consume_shortcut(&find)) {
            self.open_search();
        }
        self.auto_start_duplicates(&ctx);
        self.auto_start_compare();
        self.auto_start_verify(&ctx);
        // Rafraîchit la progression d'un scan ou d'une recherche de doublons.
        let duplicates_running = self
            .session
            .as_ref()
            .is_some_and(|s| s.duplicates.is_running());
        let exporting = self.export_rx.is_some();
        let listing = self.volumes_rx.is_some() || self.health_rx.is_some();
        if self.busy() || listing || duplicates_running || exporting {
            ctx.request_repaint_after(TICK);
        }
        self.update_title(&ctx);

        self.sidebar_panel(ui);
        self.toolbar_panel(ui);
        self.update_banner(ui);
        if self.message.is_some() {
            banner_panel(ui, "message", |ui| self.message_bar(ui));
        }
        let blocked = self.dialog_open(&ctx);
        let mut view_actions = Vec::new();
        let margin = page_margin(&ctx);
        if self.session.is_some() {
            let frame = egui::Frame::new()
                .fill(Palette::of(ui).card)
                .inner_margin(egui::Margin::symmetric(margin.x as i8, 0));
            egui::Panel::bottom("status")
                .exact_size(STATUS_HEIGHT)
                .frame(frame)
                .show(ui, |ui| self.status_bar(ui, &mut view_actions));
        }

        let mut home_action = None;
        if let Some(session) = self.session.as_mut() {
            if session.tab == Tab::Changes && session.changes.comparison.is_none() {
                session.tab = Tab::Tree;
            }
        }
        let installed = self.programs.list();
        let inside = egui::Margin {
            left: margin.x as i8,
            right: margin.x as i8,
            top: 0,
            bottom: 14,
        };
        let page = egui::Frame::new()
            .fill(ui.visuals().panel_fill)
            .inner_margin(inside);
        egui::CentralPanel::default().frame(page).show(ui, |ui| {
            if self.programs.open {
                let busy = self.busy();
                let session = self.session.as_ref().filter(|s| s.menu_state().live());
                let tree = session.map(|session| session.lock());
                self.programs
                    .show(ui, tree.as_deref(), busy, self.display.units);
                return;
            }
            if self.session.as_ref().is_some_and(|s| s.tab == Tab::Reports) {
                self.reports_screen(ui);
                return;
            }
            match self.session.as_mut() {
                Some(session) => {
                    let menu = match (session.menu_state(), installed.as_deref()) {
                        (MenuState::Local, Some(list)) => MenuState::LocalWithPrograms(list),
                        (menu, _) => menu,
                    };
                    let busy = menu.busy();
                    // Fenêtre étroite (fort zoom) : le graphique passe sous le tableau, et toute la
                    // page défile quand la hauteur manque.
                    let stacked = session.tab == Tab::Tree
                        && session.show_chart
                        && chart_width(ui.available_width()) < CHART_LEAST;
                    let page_height = ui.available_height();
                    let mut page = |ui: &mut egui::Ui| {
                        summary_bar(ui, session, self.display, &mut view_actions);
                        ui.add_space(GAP - ui.spacing().item_spacing.y);
                        let tree = Arc::clone(&session.tree);
                        let tree = tree.lock().unwrap_or_else(PoisonError::into_inner);
                        match session.tab {
                            Tab::Tree => {
                                session.view.refresh(&tree, busy, self.display.basis);
                                // Arborescence à gauche, diagramme à droite ; carte des tailles en
                                // dessous (séparateur déplaçable) si elle est affichée.
                                let total = if stacked {
                                    (page_height - ui.min_rect().height() - GAP).max(0.0)
                                } else {
                                    ui.available_height()
                                };
                                let width = ui.available_width();
                                let top_height = if session.show_treemap {
                                    ((total - GAP) * (1.0 - session.treemap_ratio)).clamp(
                                        TREE_MIN_HEIGHT,
                                        (total - GAP - TREEMAP_MIN_HEIGHT).max(TREE_MIN_HEIGHT),
                                    )
                                } else {
                                    total
                                };
                                let show_chart = session.show_chart;
                                let (tree_size, chart_size) = if show_chart {
                                    tree_and_chart(width, top_height)
                                } else {
                                    (egui::Vec2::new(width, top_height), egui::Vec2::ZERO)
                                };
                                let height = if stacked {
                                    tree_size.y + CHART_GAP + chart_size.y
                                } else {
                                    top_height
                                };
                                let (area, _) = ui.allocate_exact_size(
                                    egui::Vec2::new(width, height),
                                    egui::Sense::hover(),
                                );
                                let mut chart_events = Vec::new();
                                let tree_rect = egui::Rect::from_min_size(area.min, tree_size);
                                card_at(ui, tree_rect, TREE_MARGIN, |ui| {
                                    session.view.show(
                                        ui,
                                        &tree,
                                        self.display,
                                        menu,
                                        blocked,
                                        &mut view_actions,
                                    );
                                });
                                if show_chart {
                                    let chart_rect = egui::Rect::from_min_size(
                                        area.max - chart_size,
                                        chart_size,
                                    );
                                    let folder = chart_folder(&tree, session.view.selected);
                                    let disk = session
                                        .disk
                                        .as_ref()
                                        .filter(|d| d.whole && !d.network && folder == NodeId::ROOT)
                                        .map(|d| DiskShare {
                                            // Place réelle sur le disque : taille allouée, quel que
                                            // soit l'affichage.
                                            unscanned: d
                                                .used()
                                                .saturating_sub(tree.root().allocated),
                                            free: d.space.free,
                                        });
                                    card_at(ui, chart_rect, CARD_MARGIN, |ui| {
                                        session.chart.show(
                                            ui,
                                            &tree,
                                            self.display,
                                            folder,
                                            disk,
                                            menu,
                                            &mut view_actions,
                                            &mut chart_events,
                                        );
                                    });
                                }
                                for ChartEvent::Select(id) in chart_events {
                                    session.view.focus(&tree, id);
                                }
                                if session.show_treemap {
                                    ui.spacing_mut().item_spacing.y = 0.0;
                                    splitter(ui, &mut session.treemap_ratio, total);
                                    let mut events = Vec::new();
                                    let mut size = ui.available_size();
                                    if stacked {
                                        size.y = (total - top_height - GAP).max(TREEMAP_MIN_HEIGHT);
                                    }
                                    let (rect, _) =
                                        ui.allocate_exact_size(size, egui::Sense::hover());
                                    card_at(ui, rect, CARD_MARGIN, |ui| {
                                        session.treemap.show(
                                            ui,
                                            &tree,
                                            self.display,
                                            session.view.selected,
                                            menu,
                                            &mut view_actions,
                                            &mut events,
                                        );
                                    });
                                    for event in events {
                                        match event {
                                            TreemapEvent::Select(id) => {
                                                session.view.focus(&tree, id)
                                            }
                                            TreemapEvent::Zoom(id) => session.treemap.set_root(id),
                                        }
                                    }
                                }
                            }
                            Tab::Ages => {
                                card_rest(ui, CARD_MARGIN, |ui| {
                                    session.ages.show(
                                        ui,
                                        &tree,
                                        self.display,
                                        menu,
                                        &mut view_actions,
                                    );
                                });
                            }
                            Tab::Changes => {
                                card_rest(ui, CARD_MARGIN, |ui| {
                                    session.changes.show(
                                        ui,
                                        &tree,
                                        self.display,
                                        &mut view_actions,
                                    );
                                });
                            }
                            Tab::Duplicates => {
                                card_rest(ui, CARD_MARGIN, |ui| {
                                    session.duplicates.show(
                                        ui,
                                        &tree,
                                        self.display,
                                        menu,
                                        &mut view_actions,
                                    );
                                });
                            }
                            Tab::Search => {
                                card_rest(ui, CARD_MARGIN, |ui| {
                                    session.search.show(
                                        ui,
                                        &tree,
                                        self.display,
                                        menu,
                                        &mut view_actions,
                                    );
                                });
                            }
                            Tab::Types => {
                                card_rest(ui, CARD_MARGIN, |ui| {
                                    session.types.show(
                                        ui,
                                        &tree,
                                        self.display,
                                        menu,
                                        &mut view_actions,
                                    );
                                });
                            }
                            Tab::Migration => {
                                card_rest(ui, CARD_MARGIN, |ui| {
                                    session.migration.show(
                                        ui,
                                        &tree,
                                        self.display,
                                        crate::migration_view::Settings {
                                            rates: [self.prefs.copy_usb, self.prefs.copy_network],
                                            scan: &self.options,
                                        },
                                        menu,
                                        &mut view_actions,
                                    );
                                });
                            }
                            Tab::Cleanup => {
                                card_rest(ui, CARD_MARGIN, |ui| {
                                    session.cleanup.show(
                                        ui,
                                        &tree,
                                        self.display,
                                        menu,
                                        &mut view_actions,
                                    );
                                });
                            }
                            Tab::Reports => {}
                        }
                    };
                    if stacked {
                        egui::ScrollArea::vertical()
                            .id_salt("tree-and-chart")
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                page(ui);
                                follow_focus(ui);
                            });
                    } else {
                        page(ui);
                    }
                }
                None => {
                    let focus = self.home_focus && !blocked;
                    home_action = home::show(
                        ui,
                        self.volumes.as_deref(),
                        self.display.units,
                        self.personal.as_deref(),
                        focus,
                        self.options.cross_mounts,
                    );
                    self.home_focus &= !focus;
                }
            }
        });

        for action in view_actions {
            self.handle_action(&ctx, action);
        }
        match home_action {
            Some(HomeAction::Scan(path)) => self.start_scan(&path),
            Some(HomeAction::PickFolder) => self.pick_folder(),
            Some(HomeAction::OpenScan) => self.open_snapshot(),
            Some(HomeAction::Refresh) => self.refresh_volumes(),
            None => {}
        }
        self.trash_dialog(&ctx);
        self.free_up_dialog(&ctx);
        self.programs.dialogs(&ctx, self.display.units);
        self.news_dialog(&ctx);
        focus_ring(&ctx);
    }
}

/// Formats d'export proposés par le menu « Exporter ».
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ExportKind {
    Pdf,
    Html,
    Csv,
    Json,
    Snapshot,
}

impl ExportKind {
    /// Libellé du filtre de la boîte d'enregistrement et extension.
    fn filter(self) -> (&'static str, &'static str) {
        match self {
            ExportKind::Pdf => (text::GUI_FILTER_PDF.get(), "pdf"),
            ExportKind::Html => (text::GUI_FILTER_HTML.get(), "html"),
            ExportKind::Csv => (text::GUI_FILTER_CSV.get(), "csv"),
            ExportKind::Json => (text::GUI_FILTER_JSON.get(), "json"),
            ExportKind::Snapshot => (text::GUI_FILTER_SCAN.get(), snapshot::EXTENSION),
        }
    }

    /// Début du nom de fichier proposé.
    fn prefix(self) -> &'static str {
        match self {
            ExportKind::Pdf | ExportKind::Html => text::GUI_FILE_PREFIX_REPORT.get(),
            ExportKind::Csv | ExportKind::Json => "scandisk",
            ExportKind::Snapshot => text::GUI_FILE_PREFIX_SNAPSHOT.get(),
        }
    }
}

/// Nom proposé : « rapport-scandisk-Documents-2026-11-11.html ».
fn default_file_name(tree: &Tree, prefix: &str, extension: &str, scanned_at: i64) -> String {
    let root = tree.root_path();
    let name: String = root
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| root.to_string_lossy().into_owned())
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let name = name.trim_matches('-');
    let date = chrono::DateTime::from_timestamp(scanned_at, 0)
        .map(|d| {
            d.with_timezone(&chrono::Local)
                .format("%Y-%m-%d")
                .to_string()
        })
        .unwrap_or_default();
    if name.is_empty() {
        format!("{prefix}-{date}.{extension}")
    } else {
        format!("{prefix}-{name}-{date}.{extension}")
    }
}

/// Écrit un export (appelé dans un thread, sur une copie de l'arbre).
#[allow(clippy::too_many_arguments)]
fn write_export(
    kind: ExportKind,
    tree: &Tree,
    path: &Path,
    options: ExportOptions,
    duplicates: Option<&DuplicateReport>,
) -> std::io::Result<()> {
    let mut out = BufWriter::new(File::create(path)?);
    let report = || ReportInput {
        tree,
        scanned_at: options.scanned_at,
        machine: options.machine.clone(),
        client: options.client.as_deref(),
        errors: options.errors,
        units: options.units,
        kind: options.size_kind,
        volume: platform::space_of_path(tree.root_path()),
        duplicates,
        listing: options.listing,
    };
    match kind {
        ExportKind::Pdf => write_pdf(&report(), &mut out)?,
        ExportKind::Html => write_html(&report(), &mut out)?,
        ExportKind::Csv => export::write_csv(
            tree,
            &options.machine,
            options.listing.max_depth(),
            &mut out,
        )
        .map_err(std::io::Error::other)?,
        ExportKind::Json => {
            let meta = ExportMeta {
                errors: options.errors,
                cancelled: false,
                scanned_at: options.scanned_at,
                machine: options.machine.clone(),
            };
            export::write_json(tree, meta, options.listing.max_depth(), &mut out)
                .map_err(std::io::Error::other)?;
        }
        ExportKind::Snapshot => snapshot::save(
            tree,
            &SnapshotMeta {
                scanned_at: options.scanned_at,
                errors: options.errors,
                machine: options.machine.clone(),
            },
            &mut out,
        )?,
    }
    out.flush()
}

/// Réglages d'un export, passés au thread d'écriture.
#[derive(Debug, Clone)]
struct ExportOptions {
    scanned_at: i64,
    machine: Machine,
    /// Client nommé en tête des rapports HTML et PDF.
    client: Option<String>,
    errors: u64,
    units: UnitSystem,
    size_kind: SizeKind,
    listing: Listing,
}

/// Arbre à exporter : copie de l'analyse entière, ou de la seule arborescence `scope`.
fn export_tree(session: &Session, scope: Option<NodeId>) -> Tree {
    let tree = session.lock();
    match scope.filter(|&id| id != NodeId::ROOT && tree.is_attached(id)) {
        Some(id) => tree.subtree(id),
        None => tree.clone(),
    }
}

impl From<ReportFormat> for ExportKind {
    fn from(format: ReportFormat) -> ExportKind {
        match format {
            ReportFormat::Pdf => ExportKind::Pdf,
            ReportFormat::Html => ExportKind::Html,
            ReportFormat::Csv => ExportKind::Csv,
            ReportFormat::Json => ExportKind::Json,
        }
    }
}

/// Hauteurs minimales de l'arborescence et de la carte quand les deux sont affichées.
const TREE_MIN_HEIGHT: f32 = 128.0;
/// Espace entre l'arborescence et le diagramme.
const CHART_GAP: f32 = GAP;
/// Marges d'une carte ; celles du tableau laissent les lignes aller presque jusqu'au bord.
const CARD_MARGIN: egui::Margin = egui::Margin::symmetric(14, 12);
const TREE_MARGIN: egui::Margin = egui::Margin {
    left: 6,
    right: 6,
    top: 0,
    bottom: 6,
};
/// Bord d'une carte et marges du tableau, des deux côtés.
const TREE_FRAME: f32 = 14.0;
/// Place des boutons et des marges d'une confirmation, sous son détail.
const DIALOG_REST: f32 = 130.0;
/// Hauteur de la barre d'état, et place gardée au chemin de l'élément choisi.
const STATUS_HEIGHT: f32 = 36.0;
const STATUS_LEAST: f32 = 240.0;

/// Plus petite largeur du diagramme quand il cède de la place au tableau.
const CHART_MIN_WIDTH: f32 = 230.0;

/// Largeur sous laquelle le diagramme n'est plus lisible à côté du tableau : il passe dessous.
const CHART_LEAST: f32 = 200.0;

/// Largeur du diagramme : un peu moins de la moitié de la fenêtre, réduite jusqu'à
/// `CHART_MIN_WIDTH` pour laisser au tableau ses colonnes obligatoires et un nom lisible, et
/// un peu plus dans une très petite fenêtre, pour que la taille, le pourcentage et le début du nom restent là.
fn chart_width(width: f32) -> f32 {
    (width * 0.42)
        .clamp(320.0, 760.0)
        .min(width * 0.5)
        .min(width - CHART_GAP - TREE_FRAME - crate::view::comfortable_width())
        .max((width * 0.345).max(CHART_MIN_WIDTH))
        .min((width - CHART_GAP - TREE_FRAME - crate::view::TABLE_MIN).max(0.0))
}

/// Hauteur du diagramme sous le tableau : son en-tête, l'anneau et quelques lignes de légende.
const CHART_MIN_HEIGHT: f32 = 284.0;

/// Place du tableau et du diagramme : côte à côte, ou l'un sous l'autre dans une fenêtre étroite
/// (fort zoom).
fn tree_and_chart(width: f32, height: f32) -> (egui::Vec2, egui::Vec2) {
    let chart = chart_width(width);
    if chart >= CHART_LEAST {
        let tree = (width - chart - CHART_GAP).max(0.0);
        return (
            egui::Vec2::new(tree, height),
            egui::Vec2::new(chart, height),
        );
    }
    let half = (height - CHART_GAP) / 2.0;
    (
        egui::Vec2::new(width, half.max(TREE_MIN_HEIGHT)),
        egui::Vec2::new(width, half.max(CHART_MIN_HEIGHT)),
    )
}

/// Dossier détaillé par le diagramme : la sélection si c'est un dossier, sinon le dossier
/// qui la contient, sinon la racine.
fn chart_folder(tree: &Tree, selected: Option<NodeId>) -> NodeId {
    let Some(id) = selected.filter(|&id| tree.is_attached(id)) else {
        return NodeId::ROOT;
    };
    if tree.get(id).is_dir() {
        id
    } else {
        tree.get(id).parent().unwrap_or(NodeId::ROOT)
    }
}
const TREEMAP_MIN_HEIGHT: f32 = 164.0;

/// Séparateur horizontal déplaçable entre l'arborescence et la carte.
fn splitter(ui: &mut egui::Ui, ratio: &mut f32, total: f32) {
    let (rect, response) = ui.allocate_exact_size(
        egui::Vec2::new(ui.available_width(), GAP),
        egui::Sense::drag(),
    );
    if response.dragged() && total > 0.0 {
        *ratio = (*ratio - response.drag_delta().y / total).clamp(0.15, 0.85);
    }
    let palette = Palette::of(ui);
    let color = if response.hovered() || response.dragged() {
        palette.accent
    } else {
        palette.neutral_soft
    };
    let handle = egui::Rect::from_center_size(rect.center(), egui::Vec2::new(44.0, 4.0));
    ui.painter().rect_filled(handle, 2.0, color);
    response.on_hover_cursor(egui::CursorIcon::ResizeVertical);
}

/// Loupe de la barre d'outils : réduire, pourcentage (clic = taille normale), agrandir.
/// Disposition de droite à gauche : « + » est ajouté en premier.
fn zoom_controls(ui: &mut egui::Ui) {
    let ctx = ui.ctx().clone();
    let zoom = ctx.zoom_factor();
    if ui
        .add_enabled_ui(zoom < style::ZOOM_MAX, |ui| {
            icons::icon_button(ui, Icon::ZoomIn, text::GUI_ZOOM_IN.get())
        })
        .inner
        .clicked()
    {
        style::set_zoom(&ctx, zoom + style::ZOOM_STEP);
    }
    if ui
        .add(
            egui::Button::new(format!("{:.0}{}", zoom * 100.0, text::PERCENT_SIGN.get()))
                .frame(false),
        )
        .on_hover_text(text::GUI_ZOOM_RESET.get())
        .clicked()
    {
        style::set_zoom(&ctx, 1.0);
    }
    if ui
        .add_enabled_ui(zoom > style::ZOOM_MIN, |ui| {
            icons::icon_button(ui, Icon::ZoomOut, text::GUI_ZOOM_OUT.get())
        })
        .inner
        .clicked()
    {
        style::set_zoom(&ctx, zoom - style::ZOOM_STEP);
    }
}

/// Éléments de la racine montrés un par un dans la barre d'occupation.
const BAR_ITEMS: usize = 8;
/// Hauteur de la barre d'occupation.
const BAR_HEIGHT: f32 = 10.0;
/// Plus petite largeur du dossier analysé dans cette barre.
const MIN_FOLDER_WIDTH: f32 = 4.0;
/// Liste des éléments inaccessibles : largeur, hauteur d'une ligne, et hauteur maximale.
const ERRORS_WIDTH: f32 = 400.0;
const ERROR_ROW: f32 = 42.0;
const ERRORS_HEIGHT: f32 = 252.0;

/// Part de la barre d'occupation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Segment {
    /// N-ième plus gros élément de la racine.
    Item(usize),
    /// Le reste de l'analyse.
    Rest,
    /// Espace occupé du disque, hors de l'analyse.
    Unscanned,
    /// Espace libre du disque.
    Free,
}

/// Parts de la barre d'occupation, en octets : les plus gros éléments de la racine
/// (`sizes`, du plus gros au plus petit), le reste de l'analyse (`analysed` en tout),
/// puis, si le disque est connu, l'espace occupé hors de l'analyse (sauf sur un partage
/// réseau) et l'espace libre.
fn bar_segments(sizes: &[u64], analysed: u64, disk: Option<&DiskInfo>) -> Vec<(Segment, u64)> {
    let mut segments: Vec<(Segment, u64)> = sizes
        .iter()
        .take(BAR_ITEMS)
        .enumerate()
        .map(|(i, &size)| (Segment::Item(i), size))
        .collect();
    let shown: u64 = segments.iter().map(|&(_, size)| size).sum();
    segments.push((Segment::Rest, analysed.saturating_sub(shown)));
    if let Some(disk) = disk {
        // Partage réseau : le volume du serveur contient bien d'autres choses ; seul son
        // espace libre a un sens ici.
        if !disk.network {
            segments.push((Segment::Unscanned, disk.used().saturating_sub(analysed)));
        }
        segments.push((Segment::Free, disk.space.free));
    }
    segments.retain(|&(_, size)| size > 0);
    segments
}

/// Couleur d'une part : le même bleu pour tout le dossier analysé, les mêmes gris que l'anneau
/// pour le reste du disque.
fn segment_color(segment: Segment, palette: &Palette) -> egui::Color32 {
    match segment {
        Segment::Item(_) | Segment::Rest => palette.gauge,
        Segment::Unscanned => palette.neutral,
        Segment::Free => palette.neutral_soft,
    }
}

/// Largeurs des parts dans une barre de `width` points : proportionnelles, mais le dossier
/// analysé en garde au moins `MIN_FOLDER_WIDTH` s'il n'est pas vide.
fn segment_widths(segments: &[(Segment, u64)], width: f32) -> Vec<f32> {
    let total: u64 = segments.iter().map(|&(_, size)| size).sum();
    let inside = |segment| matches!(segment, Segment::Item(_) | Segment::Rest);
    let folder: u64 = segments
        .iter()
        .filter(|(segment, _)| inside(*segment))
        .map(|&(_, size)| size)
        .sum();
    let others = total - folder;
    let share = width * folder as f32 / total.max(1) as f32;
    let folder_width = if folder > 0 && others > 0 {
        share.clamp(MIN_FOLDER_WIDTH, width)
    } else {
        share
    };
    segments
        .iter()
        .map(|&(segment, size)| {
            if inside(segment) {
                folder_width * size as f32 / folder.max(1) as f32
            } else {
                (width - folder_width) * size as f32 / others.max(1) as f32
            }
        })
        .collect()
}

/// « 12 fichiers · 3 dossiers ».
fn counts_label(files: u64, dirs: u64) -> String {
    format!(
        "{} {} · {} {}",
        format::count(files),
        text::plural(files, &text::FILE_ONE, &text::GUI_SUM_FILES_LOWER),
        format::count(dirs),
        text::plural(dirs, &text::DIR_ONE, &text::GUI_SUM_DIRS_LOWER)
    )
}

/// Place gardée au chemin du dossier analysé, dans le résumé, avant de passer à deux lignes.
const PATH_LEAST: f32 = 60.0;

/// Résumé d'une analyse : dossier analysé (taille, chemin, contenu, éléments inaccessibles),
/// puis le disque entier avec sa barre d'occupation et sa légende.
fn summary_bar(
    ui: &mut egui::Ui,
    session: &mut Session,
    display: DisplayOptions,
    actions: &mut Vec<ViewAction>,
) {
    let margin = egui::Margin::symmetric(16, 12);
    card(ui).inner_margin(margin).show(ui, |ui| {
        ui.set_width(ui.available_width());
        summary(ui, session, display, actions);
    });
}

fn summary(
    ui: &mut egui::Ui,
    session: &mut Session,
    display: DisplayOptions,
    actions: &mut Vec<ViewAction>,
) {
    let busy = session.job.is_some();
    let (root_path, logical, allocated, files, dirs, items) = {
        let tree = session.lock();
        let root = tree.root();
        let mut items: Vec<(u64, String)> = tree
            .children(NodeId::ROOT)
            .map(|id| {
                let node = tree.get(id);
                (node.allocated, node.name().to_string_lossy().into_owned())
            })
            .collect();
        items.sort_unstable_by_key(|item| std::cmp::Reverse(item.0));
        items.truncate(BAR_ITEMS);
        (
            tree.root_path().to_string_lossy().into_owned(),
            root.logical,
            root.allocated,
            u64::from(root.files),
            u64::from(root.dirs),
            items,
        )
    };
    if !busy && session.unread.is_none() {
        let unread = error_nodes(&session.lock());
        session.unread = Some(unread);
    }
    let errors = match (&session.job, &session.unread) {
        (Some(job), _) => job.progress.errors,
        (None, unread) => unread.as_ref().map_or(0, |unread| unread.len() as u64),
    };
    let units = display.units;
    // Un dossier analysé qui n'a pas pu être lu n'a pas de taille connue.
    let known = busy || !crate::view::unread(&session.lock(), NodeId::ROOT);
    let folder_size = |size| {
        if known {
            format_size(size, units)
        } else {
            crate::view::UNKNOWN.to_owned()
        }
    };
    let key = match display.basis {
        SizeKind::Logical => logical,
        SizeKind::Allocated => allocated,
    };
    let disk = session.disk.clone();
    let whole = disk.as_ref().is_some_and(|disk| disk.whole);
    let warning = crate::view::Tone::Warning.ink(ui.visuals());

    let title = if whole {
        text::GUI_SUM_DRIVE_TITLE.get()
    } else {
        text::GUI_SUM_FOLDER_TITLE.get()
    };
    let galley = |ui: &egui::Ui, text: egui::RichText, style: egui::TextStyle| {
        let extend = Some(egui::TextWrapMode::Extend);
        egui::WidgetText::from(text).into_galley(ui, extend, f32::INFINITY, style)
    };
    let size = egui::RichText::new(folder_size(key))
        .size(style::KEY_SIZE)
        .semibold()
        .extra_letter_spacing(-0.3);
    let size = galley(ui, size, egui::TextStyle::Body);
    let note = if busy {
        let accent = Palette::of(ui).accent_ink;
        Some((text::GUI_SUM_SCANNING.get(), accent, None))
    } else {
        let hint = text::GUI_SUM_PARTIAL_HINT.get();
        (errors > 0).then(|| (text::GUI_SUM_PARTIAL.get(), warning, Some(hint)))
    };
    let note = note.map(|(text, color, hint)| {
        let text = egui::RichText::new(text).medium().color(color);
        (galley(ui, text, egui::TextStyle::Small), hint)
    });
    let counts = egui::RichText::new(counts_label(files, dirs)).weak();
    let counts = galley(ui, counts, egui::TextStyle::Body);
    let reserved = note
        .as_ref()
        .map_or(0.0, |(galley, _)| galley.size().x + 10.0);
    let pill = if errors > 0 {
        errors_width(ui, session, errors) + 8.0
    } else {
        0.0
    };
    // Fenêtre étroite : les nombres passent à la ligne au lieu de recouvrir le chemin.
    let needed = size.size().x + PATH_LEAST + reserved + counts.size().x + pill + 16.0;
    let two_lines = needed > ui.available_width();
    let left = |ui: &mut egui::Ui| {
        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.label(size).on_hover_text(format!(
                "{title}{COLON}{root_path}\n{} {}",
                text::GUI_SUM_ALLOCATED_HINT.get(),
                folder_size(allocated)
            ));
            let weak = ui.visuals().weak_text_color();
            let room = ui.available_width() - reserved;
            elided_label(ui, &root_path, weak, room);
            if let Some((note, hint)) = note {
                let note = ui.label(note);
                if let Some(hint) = hint {
                    note.on_hover_text(hint);
                }
            }
        });
    };
    let line = egui::Vec2::new(ui.available_width(), 26.0);
    if two_lines {
        ui.allocate_ui(line, left);
        ui.horizontal(|ui| {
            ui.label(counts);
            if errors > 0 {
                errors_button(ui, session, errors, actions);
            }
        });
    } else {
        let layout = egui::Layout::right_to_left(egui::Align::Center);
        ui.allocate_ui_with_layout(line, layout, |ui| {
            if errors > 0 {
                errors_button(ui, session, errors, actions);
            }
            ui.label(counts);
            left(ui);
        });
    }
    ui.add_space(4.0);

    // Barre d'occupation : taille allouée, comme la place réelle sur le disque.
    let sizes: Vec<u64> = items.iter().map(|&(size, _)| size).collect();
    let segments = bar_segments(&sizes, allocated, disk.as_ref());
    let palette = Palette::of(ui);
    let rest = if whole {
        text::GUI_SUM_UNSCANNED.get()
    } else {
        text::GUI_SUM_REST_OF_DISK.get()
    };
    let (rect, response) = ui.allocate_exact_size(
        egui::Vec2::new(ui.available_width(), BAR_HEIGHT),
        egui::Sense::hover(),
    );
    let widths = segment_widths(&segments, rect.width());
    let mut hovered = None;
    // Le dossier analysé d'un seul tenant, puis le reste du disque, séparés d'un filet.
    let mut blocks: Vec<(egui::Rect, egui::Color32)> = Vec::new();
    let mut lit = None;
    let mut x = rect.left();
    for (&(segment, size), width) in segments.iter().zip(widths) {
        let part = egui::Rect::from_min_max(
            egui::pos2(x, rect.top()),
            egui::pos2(x + width, rect.bottom()),
        );
        x += width;
        let color = segment_color(segment, palette);
        match blocks.last_mut() {
            Some((block, same)) if *same == color => *block = block.union(part),
            _ => blocks.push((part, color)),
        }
        if response
            .hover_pos()
            .is_some_and(|p| part.x_range().contains(p.x))
        {
            hovered = Some((segment, size));
            lit = matches!(segment, Segment::Item(_)).then_some(part);
        }
    }
    let last = blocks.len().saturating_sub(1);
    for (i, (mut block, color)) in blocks.into_iter().enumerate() {
        if i < last {
            block.max.x = (block.max.x - 2.0).max(block.min.x + 2.0);
        }
        let radius = (block.width() / 2.0).min(BAR_HEIGHT / 2.0);
        ui.painter().rect_filled(block, radius, color);
        // L'élément survolé se détache dans le dossier.
        if let Some(lit) = lit.filter(|_| i == 0) {
            let part = lit.intersect(block);
            let radius = (part.width() / 2.0).min(BAR_HEIGHT / 2.0);
            ui.painter().rect_filled(part, radius, palette.accent_ink);
        }
    }
    if let Some((segment, size)) = hovered {
        let total: u64 = segments.iter().map(|&(_, size)| size).sum();
        let name = match segment {
            Segment::Item(i) => items[i].1.as_str(),
            Segment::Rest => text::GUI_CHART_OTHERS.get(),
            Segment::Unscanned => rest,
            Segment::Free => text::GUI_SUM_FREE_LEGEND.get(),
        };
        response.on_hover_text(format!(
            "{name}{COLON}{} ({})",
            format_size(size, units),
            scandisk_core::units::format_percent(size, total)
        ));
    }
    ui.add_space(4.0);
    if let Some(disk) = &disk {
        let state = if disk.network {
            format!(
                "{} {} · {} {}",
                text::GUI_SUM_SHARE.get(),
                disk.mount.display(),
                format_size(disk.space.free, units),
                text::GUI_SUM_FREE_ON_SERVER.get(),
            )
        } else {
            format!(
                "{} · {} {} {}",
                text::GUI_SUM_DISK.get(),
                format_size(disk.used(), units),
                text::GUI_SUM_USED_OF.get(),
                format_size(disk.space.total, units),
            )
        };
        let mut legend = vec![(
            Segment::Item(0),
            allocated,
            if whole {
                text::GUI_SUM_THIS_SCAN.get()
            } else {
                text::GUI_SUM_THIS_FOLDER.get()
            },
        )];
        legend.extend(
            segments
                .iter()
                .filter_map(|&(segment, size)| match segment {
                    Segment::Unscanned => Some((segment, size, rest)),
                    Segment::Free => Some((segment, size, text::GUI_SUM_FREE_LEGEND.get())),
                    _ => None,
                }),
        );
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::Vec2::new(5.0, 2.0);
            let font = egui::TextStyle::Small.resolve(ui.style());
            let weak = ui.visuals().weak_text_color();
            let legend: Vec<_> = legend
                .into_iter()
                .map(|(segment, size, label)| {
                    let size = if segment == Segment::Item(0) {
                        folder_size(size)
                    } else {
                        format_size(size, units)
                    };
                    let label = format!("{label} {size}");
                    let galley = ui.painter().layout_no_wrap(label, font.clone(), weak);
                    (segment_color(segment, palette), galley)
                })
                .collect();
            let gaps = 12.0 * legend.len().saturating_sub(1) as f32;
            let labels: f32 = legend.iter().map(|(_, label)| 14.0 + label.size().x).sum();
            // À droite de l'état du disque si elle y tient, au besoin sans le début de la phrase
            // (elle reste entière au survol), sinon sur la ligne suivante.
            let width = |text: &str| {
                let painter = ui.painter();
                painter
                    .layout_no_wrap(text.to_owned(), font.clone(), weak)
                    .size()
                    .x
            };
            let free = ui.available_width() - gaps - labels - 14.0;
            let head = format!("{} · ", text::GUI_SUM_DISK.get());
            let short = state
                .strip_prefix(&head)
                .filter(|short| width(&state) > free && width(short) <= free);
            let mut tip = disk.mount.to_string_lossy().into_owned();
            if short.is_some() {
                tip = format!("{state}\n{tip}");
            }
            let shown = short.unwrap_or(&state);
            ui.label(egui::RichText::new(shown).small().weak())
                .on_hover_text(tip);
            let room = ui.available_size_before_wrap().x - gaps - labels - 1.0;
            if room >= 8.0 {
                ui.add_space(room);
            } else {
                ui.end_row();
            }
            for (i, (color, label)) in legend.into_iter().enumerate() {
                if i > 0 {
                    ui.add_space(7.0);
                }
                let size = egui::Vec2::new(14.0 + label.size().x, label.size().y);
                let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                let square = egui::Rect::from_center_size(
                    egui::pos2(rect.left() + 4.5, rect.center().y),
                    egui::Vec2::splat(9.0),
                );
                ui.painter().rect_filled(square, 3.0, color);
                let at = rect.min + egui::vec2(14.0, 0.0);
                ui.painter().galley(at, label, weak);
            }
        });
    }
}

/// Marges de cette pastille, et place de son point.
const PILL_MARGIN: f32 = 13.0;
const PILL_DOT: f32 = 14.0;
const PILL_HEIGHT: f32 = 26.0;

fn warn_ink(ui: &egui::Ui) -> egui::Color32 {
    Palette::of(ui).warning.ink
}

/// Texte de la pastille « 3 éléments inaccessibles ».
fn errors_label(errors: u64) -> String {
    format!(
        "{} {}",
        format::count(errors),
        text::plural(errors, &text::GUI_SUM_ERROR_ONE, &text::GUI_SUM_ERROR_MANY)
    )
}

/// Largeur de cette pastille, avec sa flèche quand la liste existe.
fn errors_width(ui: &egui::Ui, session: &Session, errors: u64) -> f32 {
    let listed = session.unread.is_some() && session.job.is_none();
    let arrow = if listed { 18.0 } else { 0.0 };
    let label = crate::view::pill_galley(ui.painter(), &errors_label(errors), warn_ink(ui));
    label.size().x + 2.0 * PILL_MARGIN + PILL_DOT + arrow
}

/// Bandeau sous le titre de la page.
pub(crate) fn banner_panel(ui: &mut egui::Ui, name: &'static str, add: impl FnOnce(&mut egui::Ui)) {
    let side = page_margin(ui.ctx()).x as i8;
    let frame = egui::Frame::new()
        .fill(ui.visuals().panel_fill)
        .inner_margin(egui::Margin {
            left: side,
            right: side,
            top: 0,
            bottom: GAP as i8,
        });
    egui::Panel::top(name)
        .show_separator_line(false)
        .frame(frame)
        .show(ui, add);
}

/// Bandeau d'information ou de mise à jour, sur fond bleu pâle.
pub(crate) fn news(palette: &Palette) -> egui::Frame {
    egui::Frame::new()
        .fill(palette.accent_soft)
        .corner_radius(10)
        .inner_margin(egui::Margin::symmetric(14, 8))
}

/// Pastille « 3 éléments inaccessibles », et leur liste quand on la choisit.
fn errors_button(
    ui: &mut egui::Ui,
    session: &mut Session,
    errors: u64,
    actions: &mut Vec<ViewAction>,
) {
    let label = errors_label(errors);
    let listed = session.unread.is_some() && session.job.is_none();
    let width = errors_width(ui, session, errors);
    let sense = if listed {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(egui::Vec2::new(width, PILL_HEIGHT), sense);
    let tint = &Palette::of(ui).warning;
    let stroke = egui::Stroke::new(1.0, tint.line);
    let middle = rect.center().y;
    let galley = crate::view::pill_galley(ui.painter(), &label, tint.ink);
    let text_at = egui::pos2(
        rect.left() + PILL_MARGIN + PILL_DOT,
        middle - galley.size().y / 2.0,
    );
    let painter = ui.painter();
    painter.rect(
        rect,
        PILL_HEIGHT / 2.0,
        tint.background,
        stroke,
        egui::StrokeKind::Inside,
    );
    let dot = egui::pos2(rect.left() + PILL_MARGIN + 3.0, middle);
    painter.circle_filled(dot, 4.0, tint.strong);
    painter.galley(text_at, galley, tint.ink);
    session.errors_rect = rect;
    if !listed {
        return;
    }
    let x = rect.right() - 17.0;
    let chevron =
        [(-4.0, -2.0), (0.0, 2.0), (4.0, -2.0)].map(|(dx, dy)| egui::pos2(x + dx, middle + dy));
    ui.painter()
        .line(chevron.to_vec(), egui::Stroke::new(1.5, tint.ink));
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    // Ouverte à la souris aussi, la liste est la suite de Tab.
    if response.clicked() {
        response.request_focus();
    }
    let tree = Arc::clone(&session.tree);
    let unread = session.unread.as_deref().unwrap_or_default();
    egui::Popup::from_toggle_button_response(&response)
        .align(egui::RectAlign::BOTTOM_END)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .width(ERRORS_WIDTH)
        .show(|ui| {
            ui.set_width(ERRORS_WIDTH);
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(&label).semibold());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if icons::icon_button(ui, Icon::Close, text::GUI_DISMISS.get()).clicked() {
                        ui.close();
                    }
                });
            });
            let tree = tree.lock().unwrap_or_else(PoisonError::into_inner);
            let chosen = session
                .unread_chosen
                .filter(|id| unread.contains(id))
                .or(unread.first().copied());
            let mut show = false;
            egui::ScrollArea::vertical()
                .max_height(ERRORS_HEIGHT)
                .show_rows(ui, ERROR_ROW, unread.len(), |ui, range| {
                    for &id in &unread[range] {
                        let response = error_row(ui, &tree, id, chosen == Some(id));
                        if response.clicked() {
                            session.unread_chosen = Some(id);
                        }
                        show |= response.double_clicked();
                    }
                });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                show |= icons::button(ui, Icon::Tree, text::GUI_ERRORS_SHOW.get()).clicked();
                if icons::button(ui, Icon::Copy, text::GUI_ERRORS_COPY.get()).clicked() {
                    actions.push(ViewAction::CopyUnread);
                    ui.close();
                }
            });
            if let Some(id) = chosen.filter(|_| show) {
                actions.push(ViewAction::ShowInTree(id));
                ui.close();
            }
        });
}

/// Un élément inaccessible : son chemin, et ce qui manque au total.
fn error_row(ui: &mut egui::Ui, tree: &Tree, id: NodeId, chosen: bool) -> egui::Response {
    let size = egui::Vec2::new(ui.available_width(), ERROR_ROW);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    let visuals = ui.visuals();
    let painter = ui.painter_at(rect);
    crate::file_list::row_background(&painter, rect, chosen, response.hovered(), visuals);
    let node = tree.get(id);
    let (icon, explanation) = if !node.is_dir() {
        (Icon::File, &text::GUI_ERRORS_ITEM)
    } else if tree.children(id).next().is_none() {
        (Icon::Folder, &text::GUI_ERRORS_FOLDER)
    } else {
        (Icon::Folder, &text::GUI_ERRORS_PARTIAL)
    };
    let icon_rect = egui::Rect::from_center_size(
        egui::pos2(rect.left() + 18.0, rect.center().y),
        egui::Vec2::splat(icons::SIZE),
    );
    let ink = if chosen {
        visuals.selection.stroke.color
    } else {
        visuals.text_color()
    };
    icons::paint(&painter, icon_rect, icon, ink);
    let left = rect.left() + 34.0;
    let width = rect.right() - 8.0 - left;
    let path = tree.path(id).to_string_lossy().into_owned();
    let font = egui::FontId::proportional(style::BODY_SIZE);
    let shown = elide(&painter, &path, &font, width);
    let left_center = egui::Align2::LEFT_CENTER;
    painter.text(
        egui::pos2(left, rect.top() + 14.0),
        left_center,
        shown,
        font,
        ink,
    );
    let small = egui::FontId::proportional(style::SMALL_SIZE);
    painter.text(
        egui::pos2(left, rect.top() + 30.0),
        left_center,
        elide(&painter, explanation.get(), &small, width),
        small,
        visuals.weak_text_color(),
    );
    response.on_hover_text(path)
}

/// Élément mis à la corbeille ou supprimé : retiré de l'arbre et de toutes les listes.
fn forget_removed(session: &mut Session, id: NodeId) {
    session.lock().detach(id);
    session.view.forget(id);
    session.tree_changed();
    session.types.list.forget(id);
    session.ages.list.forget(id);
    session.migration.list.forget(id);
    session.cleanup.list.forget(id);
    session.cleanup.cancel_empty();
    session.search.list.forget(id);
    let tree = Arc::clone(&session.tree);
    session
        .duplicates
        .forget_removed(&tree.lock().unwrap_or_else(PoisonError::into_inner));
}

/// Échec d'une mise à la corbeille, en précisant que l'élément est toujours à son emplacement
/// quand il y est encore : on ne l'affirme pas sans l'avoir constaté.
fn trash_failed_message(path: &Path, reason: &str, still_there: bool) -> String {
    let mut message = format!("{} {}", text::GUI_TRASH_FAILED.get(), path.display());
    if !reason.trim().is_empty() {
        message.push_str(&format!("{COLON}{reason}"));
    }
    if still_there {
        end_sentence(&mut message);
        message.push(' ');
        message.push_str(text::GUI_TRASH_STILL_THERE.get());
    }
    message
}

/// Termine la phrase par un point, sauf si la raison en a déjà un (« Erreur Windows
/// (code 0x…). »).
fn end_sentence(message: &mut String) {
    if !message.ends_with('.') {
        message.push('.');
    }
}

/// Mise à la corbeille arrêtée après un effet partiel : la raison, puis ce qui a déjà été
/// fait d'après le compte rendu du système. Jamais « rien n'a été supprimé ».
fn partial_trash_message(path: &Path, reason: Option<&str>, recycled: u32, deleted: u32) -> String {
    let mut message = format!("{} {}", text::GUI_TRASH_FAILED.get(), path.display());
    if let Some(reason) = reason {
        message.push_str(&format!("{COLON}{reason}"));
    }
    end_sentence(&mut message);
    if recycled > 0 {
        message.push(' ');
        message.push_str(&text::GUI_TRASH_PARTIAL_RECYCLED.fill(recycled));
    }
    if deleted > 0 {
        message.push(' ');
        message.push_str(&text::GUI_TRASH_PARTIAL_DELETED.fill(deleted));
    }
    message
}

/// Relecture, dans un autre thread, d'un doublon à supprimer et de l'exemplaire qui
/// resterait. Elle s'arrête dès que la confirmation se ferme.
struct TrashRecheck {
    other: PathBuf,
    cancel: CancelToken,
    /// État de l'autre exemplaire avant la lecture, et résultat.
    result: Receiver<(Option<CopyState>, Option<Recheck>)>,
    seen: Option<CopyState>,
    outcome: Option<Recheck>,
    /// Relancée au moment du clic : la suppression demande un nouvel appui, après un délai.
    again: bool,
}

/// Identité, taille et date d'un exemplaire.
type CopyState = (Option<platform::FileId>, u64, Option<std::time::SystemTime>);

fn copy_state(path: &Path) -> Option<CopyState> {
    let meta = std::fs::symlink_metadata(path).ok()?;
    Some((platform::entry_id(path), meta.len(), meta.modified().ok()))
}

impl TrashRecheck {
    fn start(ctx: &egui::Context, target: PathBuf, other: PathBuf) -> TrashRecheck {
        let cancel = CancelToken::new();
        let (worker_cancel, kept) = (cancel.clone(), other.clone());
        TrashRecheck {
            other,
            cancel,
            result: in_background(ctx, move || {
                let state = copy_state(&kept);
                (state, recheck(&target, &kept, &worker_cancel))
            }),
            seen: None,
            outcome: None,
            again: false,
        }
    }

    /// Résultat, ou `None` pendant la lecture. Un thread arrêté sans réponse n'a rien
    /// prouvé : la comparaison est annoncée comme impossible.
    fn outcome(&mut self) -> Option<Recheck> {
        if self.outcome.is_none() {
            self.outcome = match self.result.try_recv() {
                Ok((state, outcome)) => {
                    self.seen = state;
                    Some(outcome.unwrap_or(Recheck::Unreadable))
                }
                Err(TryRecvError::Disconnected) => Some(Recheck::Unreadable),
                Err(TryRecvError::Empty) => None,
            };
        }
        self.outcome
    }

    /// L'autre exemplaire, trouvé identique, a changé ou disparu depuis sa lecture.
    fn outdated(&self) -> bool {
        self.outcome == Some(Recheck::Identical) && copy_state(&self.other) != self.seen
    }
}

impl Drop for TrashRecheck {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

/// Dans la confirmation : comparaison en cours, ou ce qui empêche de tenir les deux fichiers
/// pour identiques. Rien s'ils le sont. Rend ce qui précède le nom de l'autre exemplaire.
fn recheck_notice(ui: &mut egui::Ui, outcome: Option<Recheck>) -> Option<&'static text::Tr> {
    let warning = match outcome {
        None => {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(text::DUP_RECHECK_RUNNING.get());
            });
            ui.add_space(6.0);
            return None;
        }
        Some(Recheck::Identical) => return Some(&text::DUP_CHECKED_COPY),
        Some(Recheck::Different) => text::DUP_RECHECK_DIFFERENT.get(),
        Some(Recheck::OtherMissing) => text::DUP_RECHECK_MISSING.get(),
        Some(Recheck::Unreadable) => text::DUP_RECHECK_UNREADABLE.get(),
    };
    let color = ui.visuals().error_fg_color;
    ui.label(egui::RichText::new(warning).medium().color(color));
    ui.add_space(6.0);
    Some(&text::DUP_OTHER_COPY)
}

/// Bouton « Supprimer définitivement » armé seulement après un délai et une fois tout
/// relâché (souris, Entrée, Espace) depuis l'ouverture de la boîte : un double-clic sur
/// « Envoyer à la corbeille », ou une touche maintenue ou répétée, ne doit pas confirmer la
/// boîte rouverte après un refus tardif. Il faut un nouvel appui.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct DeleteArming {
    /// Instant d'ouverture (temps d'egui), relevé à la première image.
    opened: Option<f64>,
    /// Tout a été relâché au moins une fois depuis l'ouverture.
    released: bool,
}

/// Délai avant que « Supprimer définitivement » réponde.
const DELETE_ARM_SECS: f64 = 1.0;

impl DeleteArming {
    /// Met à jour l'état pour cette image ; rend `(armé, première image)`.
    fn update(&mut self, now: f64, held: bool) -> (bool, bool) {
        let first = self.opened.is_none();
        let opened = *self.opened.get_or_insert(now);
        if !held && !first {
            self.released = true;
        }
        (self.released && now - opened >= DELETE_ARM_SECS, first)
    }
}

/// Tests de l'interface sans fenêtre : egui exécuté avec des entrées simulées.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::view::Column;
    use eframe::egui::{Event, Key, Modifiers, PointerButton, Pos2, RawInput, Rect, Vec2};
    use scandisk_core::sides::{Places, Side, Why};
    use std::fs;

    struct Harness {
        ctx: egui::Context,
        app: ScanDiskApp,
        time: f64,
        /// Taille de la fenêtre simulée.
        size: Vec2,
    }

    impl Harness {
        fn new(dir: &Path) -> Harness {
            let mut h = Harness {
                ctx: egui::Context::default(),
                app: ScanDiskApp::with_prefs(
                    Some(dir.to_path_buf()),
                    Tab::Tree,
                    &egui::Context::default(),
                    Prefs::default(),
                    false,
                ),
                time: 0.0,
                size: Vec2::new(1200.0, 800.0),
            };
            // Les polices et les tailles du logiciel, comme dans la vraie fenêtre.
            style::apply(&h.ctx);
            h.wait_idle();
            // Le dossier d'essai compte comme un disque et un dossier personnel : sinon, tout
            // ce qui est dans le dossier temporaire irait avec les programmes.
            if let Some(session) = h.app.session.as_mut() {
                let dir = || vec![dir.to_path_buf()];
                session.duplicates.places = Some(Places::new(dir(), Vec::new(), dir(), Vec::new()));
            }
            h
        }

        fn frame(&mut self, events: Vec<Event>) {
            self.time += 0.05;
            let raw = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)),
                time: Some(self.time),
                events,
                ..Default::default()
            };
            let app = &mut self.app;
            let mut output = self.ctx.run_ui(raw, |ui| app.frame_ui(ui));
            // Pas de moteur de rendu : les textures produites sont jetées volontairement.
            output.textures_delta.clear();
        }

        /// Textes dessinés par une image (sans fenêtre : formes produites par egui).
        fn shown_texts(&mut self) -> Vec<String> {
            fn collect(shape: &egui::Shape, out: &mut Vec<String>) {
                match shape {
                    egui::Shape::Text(text) => out.push(text.galley.text().to_owned()),
                    egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| collect(s, out)),
                    _ => {}
                }
            }
            self.time += 0.05;
            let raw = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)),
                time: Some(self.time),
                ..Default::default()
            };
            let app = &mut self.app;
            let mut output = self.ctx.run_ui(raw, |ui| app.frame_ui(ui));
            output.textures_delta.clear();
            let mut texts = Vec::new();
            for clipped in &output.shapes {
                collect(&clipped.shape, &mut texts);
            }
            texts
        }

        /// Textes coupés à droite ou à gauche par le bord de leur zone.
        fn cut_texts(&mut self) -> Vec<String> {
            fn collect(shape: &egui::Shape, clip: Rect, out: &mut Vec<String>) {
                match shape {
                    egui::Shape::Text(text) => {
                        let rect = text.galley.rect.translate(text.pos.to_vec2());
                        let visible = rect.y_range().intersects(clip.y_range());
                        let inside = clip.expand(1.0).x_range().contains(rect.left())
                            && clip.expand(1.0).x_range().contains(rect.right());
                        if visible && !inside {
                            out.push(format!("{} {rect:?} {clip:?}", text.galley.text()));
                        }
                    }
                    egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| collect(s, clip, out)),
                    _ => {}
                }
            }
            self.time += 0.05;
            let screen = Rect::from_min_size(Pos2::ZERO, self.size);
            let raw = RawInput {
                screen_rect: Some(screen),
                time: Some(self.time),
                ..Default::default()
            };
            let app = &mut self.app;
            let mut output = self.ctx.run_ui(raw, |ui| app.frame_ui(ui));
            output.textures_delta.clear();
            let mut cut = Vec::new();
            for clipped in &output.shapes {
                collect(
                    &clipped.shape,
                    clipped.clip_rect.intersect(screen),
                    &mut cut,
                );
            }
            cut
        }

        /// Centre du texte affiché `label` (dernier trouvé), s'il est à l'écran.
        fn text_center(&mut self, label: &str) -> Option<Pos2> {
            self.text_rect(label).map(|rect| rect.center())
        }

        /// Rectangle du texte affiché `label` (dernier trouvé).
        fn text_rect(&mut self, label: &str) -> Option<Rect> {
            fn find(shape: &egui::Shape, label: &str, out: &mut Option<Rect>) {
                match shape {
                    egui::Shape::Text(text) if text.galley.text() == label => {
                        *out = Some(text.galley.rect.translate(text.pos.to_vec2()));
                    }
                    egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| find(s, label, out)),
                    _ => {}
                }
            }
            self.time += 0.05;
            let raw = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)),
                time: Some(self.time),
                ..Default::default()
            };
            let app = &mut self.app;
            let mut output = self.ctx.run_ui(raw, |ui| app.frame_ui(ui));
            output.textures_delta.clear();
            let mut found = None;
            for clipped in &output.shapes {
                find(&clipped.shape, label, &mut found);
            }
            found
        }

        fn click(&mut self, pos: Pos2, button: PointerButton) {
            let press = |pressed| Event::PointerButton {
                pos,
                button,
                pressed,
                modifiers: Modifiers::NONE,
            };
            self.frame(vec![Event::PointerMoved(pos)]);
            self.frame(vec![press(true)]);
            self.frame(vec![press(false)]);
            // Laisse passer le délai du double-clic avant toute autre action.
            self.time += 1.0;
            self.frame(vec![]);
        }

        fn double_click(&mut self, pos: Pos2) {
            let press = |pressed| Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            };
            self.frame(vec![Event::PointerMoved(pos)]);
            self.frame(vec![press(true), press(false)]);
            self.frame(vec![press(true), press(false)]);
            self.time += 1.0;
            self.frame(vec![]);
        }

        fn key(&mut self, key: Key) {
            self.key_with(key, Modifiers::NONE);
        }

        fn key_with(&mut self, key: Key, modifiers: Modifiers) {
            self.frame(vec![Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers,
            }]);
            self.frame(vec![]);
        }

        /// Laisse finir un défilement animé.
        fn settle(&mut self) {
            for _ in 0..12 {
                self.frame(vec![]);
            }
        }

        /// L'élément qui a le clavier.
        fn focused(&self) -> egui::Response {
            let id = self.ctx.memory(egui::Memory::focused).expect("clavier");
            self.ctx.read_response(id).expect("élément")
        }

        /// Appuie sur Tab jusqu'à l'élément placé en `rect`, qui doit alors être visible.
        fn tab_to(&mut self, what: &str, rect: impl Fn(&Harness) -> Rect) {
            for _ in 0..80 {
                self.key(Key::Tab);
                self.settle();
                let reached = self.focused();
                let wanted = rect(self);
                if reached.rect == wanted {
                    let seen = reached.interact_rect.expand(1.0);
                    assert!(seen.contains_rect(wanted), "{what} : {seen:?}, {wanted:?}");
                    return;
                }
            }
            panic!("{what} : jamais atteint");
        }

        /// Octets, fichiers et dossiers comptés dans l'estimation.
        fn migration_total(&self) -> (u64, u64, u64) {
            let session = self.session();
            let chosen = session.migration.chosen(&session.lock());
            (chosen.bytes, chosen.files, chosen.dirs)
        }

        fn wait_idle(&mut self) {
            for _ in 0..1000 {
                self.frame(vec![]);
                if !self.app.busy() {
                    self.frame(vec![]);
                    return;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            panic!("le scan ne se termine pas");
        }

        fn session(&self) -> &Session {
            self.app.session.as_ref().expect("pas de session")
        }

        fn id_of(&self, name: &str) -> NodeId {
            let tree = self.session().lock();
            tree.descendants(NodeId::ROOT)
                .find(|&id| tree.get(id).name() == name)
                .expect("nœud introuvable")
        }

        /// `path` figure-t-il dans l'arbre tel qu'il est maintenant (nœuds rattachés) ?
        fn has_path(&self, path: &Path) -> bool {
            let tree = self.session().lock();
            tree.descendants(NodeId::ROOT)
                .any(|id| tree.path(id) == path)
        }

        fn row_rect(&self, name: &str) -> Rect {
            let id = self.id_of(name);
            self.session()
                .view
                .row_rects
                .iter()
                .find(|(r, _)| *r == id)
                .map(|(_, rect)| *rect)
                .expect("ligne non affichée")
        }

        fn visible_names(&self) -> Vec<String> {
            let tree = self.session().lock();
            self.session()
                .view
                .row_rects
                .iter()
                .skip(1)
                .map(|(id, _)| tree.get(*id).name().to_string_lossy().into_owned())
                .collect()
        }

        fn total(&self, name: Option<&str>) -> u64 {
            let id = name.map_or(NodeId::ROOT, |n| self.id_of(n));
            self.session().lock().get(id).logical
        }
    }

    fn sample_dir(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("scandisk-ui-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("Beta/inner")).expect("création");
        fs::create_dir_all(dir.join("alpha")).expect("création");
        fs::write(dir.join("Beta/inner/big.bin"), vec![1u8; 5000]).expect("écriture");
        fs::write(dir.join("alpha/small.bin"), vec![1u8; 10]).expect("écriture");
        fs::write(dir.join("Gamma.txt"), vec![1u8; 100]).expect("écriture");
        dir
    }

    #[test]
    fn tree_interactions() {
        let dir = sample_dir("tree");
        let mut h = Harness::new(&dir);
        assert_eq!(h.total(None), 5110);
        assert_eq!(
            h.visible_names(),
            ["Beta", "Gamma.txt", "alpha"],
            "tri par taille"
        );

        // Clic sur le triangle de « Beta » : déplié.
        let beta = h.row_rect("Beta");
        h.click(
            Pos2::new(beta.left() + 6.0 + 16.0 + 5.0, beta.center().y),
            PointerButton::Primary,
        );
        assert_eq!(h.visible_names(), ["Beta", "inner", "Gamma.txt", "alpha"]);

        // Clic sur l'en-tête « Nom » : tri alphabétique, casse ignorée.
        let name_header = h
            .session()
            .view
            .header_rects
            .iter()
            .find(|(c, _)| *c == Column::Name)
            .map(|(_, r)| *r)
            .expect("en-tête");
        h.click(name_header.center(), PointerButton::Primary);
        assert_eq!(h.visible_names(), ["alpha", "Beta", "inner", "Gamma.txt"]);

        // Clavier : « Beta » (cliqué plus haut) est sélectionné ; ↓ passe à « inner »,
        // ← remonte au parent puis ← replie « Beta ».
        assert_eq!(h.session().view.selected, Some(h.id_of("Beta")));
        h.key(Key::ArrowDown);
        assert_eq!(h.session().view.selected, Some(h.id_of("inner")));
        h.key(Key::ArrowLeft);
        assert_eq!(h.session().view.selected, Some(h.id_of("Beta")));
        h.key(Key::ArrowLeft);
        assert_eq!(h.visible_names(), ["alpha", "Beta", "Gamma.txt"]);

        // Clic droit : sélectionne la ligne et ouvre le menu sans planter.
        let gamma = h.row_rect("Gamma.txt");
        h.click(gamma.center(), PointerButton::Secondary);
        assert_eq!(h.session().view.selected, Some(h.id_of("Gamma.txt")));

        fs::remove_dir_all(&dir).expect("nettoyage");
    }

    /// Agrandir la fenêtre ne recalcule pas la carte à chaque image : la disposition est
    /// étirée pendant le mouvement, puis recalculée une fois la taille stable.
    #[test]
    fn treemap_follows_a_resize_without_a_layout_per_frame() {
        let dir = sample_dir("treemap-resize");
        let mut h = Harness::new(&dir);
        h.app.session.as_mut().expect("session").show_treemap = true;
        h.frame(vec![]);
        h.time += 1.0;
        h.frame(vec![]);
        let before = h.session().treemap.layouts;
        let gamma = h.id_of("Gamma.txt");
        let start = h.session().treemap.tile_rect(gamma).expect("Gamma.txt");
        for step in 1..=20u8 {
            h.size = Vec2::new(
                1200.0 + f32::from(step) * 10.0,
                800.0 + f32::from(step) * 5.0,
            );
            h.frame(vec![]);
        }
        assert_eq!(
            h.session().treemap.layouts,
            before,
            "aucun recalcul pendant le redimensionnement"
        );
        let stretched = h.session().treemap.tile_rect(gamma).expect("Gamma.txt");
        assert!(
            stretched.width() > start.width() && stretched.height() > start.height(),
            "la carte suit la fenêtre : {start:?} → {stretched:?}"
        );
        h.time += 1.0;
        h.frame(vec![]);
        assert_eq!(
            h.session().treemap.layouts,
            before + 1,
            "un seul recalcul, taille stable"
        );
        let settled = h.session().treemap.tile_rect(gamma).expect("Gamma.txt");
        assert!(
            settled.right() <= 1400.0 && settled.bottom() <= 900.0,
            "{settled:?}"
        );
        fs::remove_dir_all(&dir).expect("nettoyage");
    }

    #[test]
    fn treemap_back_to_its_size_before_settling_matches_a_direct_layout() {
        let dir = sample_dir("treemap-back");
        let mut h = Harness::new(&dir);
        h.app.session.as_mut().expect("session").show_treemap = true;
        // Un chemin très long change la hauteur de l'en-tête à la deuxième image : la carte de
        // départ est calculée après.
        for _ in 0..3 {
            h.frame(vec![]);
            h.time += 1.0;
        }
        h.frame(vec![]);
        let names = ["Gamma.txt", "big.bin", "Beta"];
        let ids: Vec<NodeId> = names.iter().map(|n| h.id_of(n)).collect();
        let direct: Vec<Rect> = ids
            .iter()
            .map(|&id| h.session().treemap.tile_rect(id).expect("rectangle"))
            .collect();
        let start = h.size;
        h.size = Vec2::new(start.x + 200.0, start.y + 100.0);
        h.frame(vec![]);
        assert_ne!(
            h.session().treemap.tile_rect(ids[0]),
            Some(direct[0]),
            "étirée pendant le redimensionnement"
        );
        h.size = start;
        h.frame(vec![]);
        let back: Vec<Rect> = ids
            .iter()
            .map(|&id| h.session().treemap.tile_rect(id).expect("rectangle"))
            .collect();
        assert_eq!(back, direct, "revenue à sa taille avant 150 ms");
        h.time += 1.0;
        h.frame(vec![]);
        let settled: Vec<Rect> = ids
            .iter()
            .map(|&id| h.session().treemap.tile_rect(id).expect("rectangle"))
            .collect();
        assert_eq!(settled, direct, "après stabilisation");
        fs::remove_dir_all(&dir).expect("nettoyage");
    }

    #[test]
    fn treemap_selection_zoom_and_breadcrumb() {
        let dir = sample_dir("treemap");
        let mut h = Harness::new(&dir);
        assert!(!h.session().show_treemap, "carte masquée par défaut");
        h.app.session.as_mut().expect("session").show_treemap = true;
        h.frame(vec![]);
        assert!(h.session().treemap.tile_count() > 0, "carte vide");

        // Clic sur un fichier de la carte : il est sélectionné dans l'arborescence.
        let gamma = h.id_of("Gamma.txt");
        let rect = h
            .session()
            .treemap
            .tile_rect(gamma)
            .expect("Gamma.txt absent de la carte");
        h.click(rect.center(), PointerButton::Primary);
        assert_eq!(h.session().view.selected, Some(gamma));

        // Clic sur un type de la légende : mis en évidence ; un second clic l'enlève.
        let (category, legend) = h.session().treemap.legend_rects[0];
        h.click(legend.center(), PointerButton::Primary);
        assert_eq!(h.session().treemap.highlight, Some(category));
        let legend = h.session().treemap.legend_rects[0].1;
        h.click(legend.center(), PointerButton::Primary);
        assert_eq!(h.session().treemap.highlight, None);

        // Double-clic sur un fichier : la carte entre dans son dossier, l'arborescence
        // se déplie jusqu'à lui.
        let big = h.id_of("big.bin");
        let rect = h
            .session()
            .treemap
            .tile_rect(big)
            .expect("big.bin absent de la carte");
        h.double_click(rect.center());
        assert_eq!(h.session().treemap.root, h.id_of("inner"));
        assert!(h.visible_names().contains(&"big.bin".to_string()));

        // Fil d'Ariane : racine › Beta › inner ; clic sur la racine pour remonter.
        let crumbs: Vec<NodeId> = h
            .session()
            .treemap
            .crumb_rects
            .iter()
            .map(|(id, _)| *id)
            .collect();
        assert_eq!(crumbs, [NodeId::ROOT, h.id_of("Beta"), h.id_of("inner")]);
        let root_crumb = h.session().treemap.crumb_rects[0].1;
        h.click(root_crumb.center(), PointerButton::Primary);
        assert_eq!(h.session().treemap.root, NodeId::ROOT);

        // Carte masquée : plus aucun calcul ni dessin.
        h.app.session.as_mut().expect("session").show_treemap = false;
        h.frame(vec![]);
        assert!(
            h.session()
                .view
                .row_rects
                .iter()
                .all(|(_, r)| r.height() > 0.0)
        );
        fs::remove_dir_all(&dir).expect("nettoyage");
    }

    #[test]
    fn pie_chart_drills_down_and_shows_free_space() {
        use crate::chart_view::Item;
        use scandisk_core::chart::SliceKind;
        use scandisk_core::platform::Space;
        let dir = sample_dir("chart");
        let mut h = Harness::new(&dir);
        assert!(h.session().show_chart, "diagramme affiché par défaut");
        let kinds = |h: &Harness| -> Vec<SliceKind> {
            h.session()
                .chart
                .placed
                .iter()
                .filter_map(|p| match p.item {
                    Item::Folder(kind) => Some(kind),
                    _ => None,
                })
                .collect()
        };
        // Racine : Beta (5 000), fichiers directs (100), alpha (10) : alpha reste seul
        // dans « Autres », donc garde sa propre part.
        assert_eq!(
            kinds(&h),
            [
                SliceKind::Node(h.id_of("Beta")),
                SliceKind::Files { count: 1 },
                SliceKind::Node(h.id_of("alpha")),
            ]
        );
        // L'arborescence garde une largeur confortable à côté du diagramme.
        let tree_right = h.row_rect("Beta").right();
        assert!(tree_right > 500.0 && tree_right < h.session().chart.center.x - 100.0);
        // Dossier temporaire, pas un disque entier : bandeau du disque, sans espace libre.
        let disk = h.session().disk.clone().expect("disque lu");
        assert!(!disk.whole);

        // Clic sur la part de Beta : Beta sélectionné et détaillé, puis inner.
        let point = h.session().chart.slice_point(0);
        h.click(point, PointerButton::Primary);
        assert_eq!(h.session().view.selected, Some(h.id_of("Beta")));
        assert_eq!(kinds(&h), [SliceKind::Node(h.id_of("inner"))]);
        let point = h.session().chart.slice_point(0);
        h.click(point, PointerButton::Primary);
        assert_eq!(h.session().view.selected, Some(h.id_of("inner")));
        assert_eq!(kinds(&h), [SliceKind::Files { count: 1 }]);
        // Fichier sélectionné : le diagramme montre son dossier.
        let big = h.id_of("big.bin");
        h.app.session.as_mut().expect("session").view.selected = Some(big);
        h.frame(vec![]);
        assert_eq!(kinds(&h), [SliceKind::Files { count: 1 }]);

        // Disque entier : l'espace libre s'ajoute à la racine, et peut être masqué.
        {
            let session = h.app.session.as_mut().expect("session");
            session.view.selected = None;
            session.disk = Some(DiskInfo {
                mount: dir.clone(),
                space: Space {
                    total: 100_000,
                    free: 40_000,
                },
                whole: true,
                network: false,
            });
        }
        h.frame(vec![]);
        assert_eq!(kinds(&h).last(), Some(&SliceKind::Free));
        assert!(
            kinds(&h).contains(&SliceKind::Unscanned),
            "occupé mais hors analyse"
        );
        h.app.session.as_mut().expect("session").chart.show_free = false;
        h.frame(vec![]);
        assert!(!kinds(&h).contains(&SliceKind::Free));
        assert!(!kinds(&h).contains(&SliceKind::Unscanned));

        // « Tout le lecteur » : tailles allouées, pour que les parts fassent le disque.
        h.app.session.as_mut().expect("session").chart.show_free = true;
        h.frame(vec![]);
        let sum: u64 = h.session().chart.placed.iter().map(|p| p.size).sum();
        assert_eq!(sum, 100_000, "les parts font la capacité du disque");

        // Fenêtre étroite : l'anneau et sa légende gardent une taille lisible.
        h.size = Vec2::new(700.0, 800.0);
        h.frame(vec![]);
        let chart = &h.session().chart;
        assert!(chart.radius >= 40.0, "anneau trop petit : {}", chart.radius);
        h.size = Vec2::new(1200.0, 800.0);
        h.frame(vec![]);

        // Une ligne de la légende se clique comme sa part ; le trou de l'anneau, non.
        let center = h.session().chart.center;
        h.click(center, PointerButton::Primary);
        assert_eq!(h.session().view.selected, None);
        let point = h.session().chart.legend_point(0);
        h.click(point, PointerButton::Primary);
        assert_eq!(h.session().view.selected, Some(h.id_of("Beta")));
        h.app.session.as_mut().expect("session").view.selected = None;
        h.frame(vec![]);

        // Mode « Types de fichiers » : une part par catégorie, sans l'espace du disque ;
        // clic sur une part : onglet Types sur ce dossier.
        h.app.session.as_mut().expect("session").chart.mode = ChartMode::Types;
        h.frame(vec![]);
        let placed = h.session().chart.placed.clone();
        assert!(!placed.is_empty());
        assert!(
            placed
                .iter()
                .all(|p| matches!(p.item, Item::Type(_) | Item::OtherTypes { .. }))
        );
        assert_eq!(placed.iter().map(|p| p.size).sum::<u64>(), 5110);
        let point = h.session().chart.slice_point(0);
        h.click(point, PointerButton::Primary);
        assert_eq!(h.session().tab, Tab::Types);
        {
            let session = h.app.session.as_mut().expect("session");
            session.tab = Tab::Tree;
            session.chart.mode = ChartMode::Folders;
        }

        // Diagramme masqué : l'arborescence reprend toute la largeur.
        h.app.session.as_mut().expect("session").show_chart = false;
        h.frame(vec![]);
        assert!(h.row_rect("Beta").right() > 1100.0);
        fs::remove_dir_all(&dir).expect("nettoyage");
    }

    #[test]
    fn migration_screen_lists_copy_problems_by_kind() {
        use crate::migration_view::Issue;
        let clean = sample_dir("migration-rien");
        let mut h = Harness::new(&clean);
        h.app.session.as_mut().expect("session").tab = Tab::Migration;
        h.frame(vec![]);
        assert!(h.session().migration.issue_rects.is_empty(), "état vide");
        fs::remove_dir_all(&clean).expect("nettoyage");

        let dir = sample_dir("migration");
        // Dossier parent court : le chemin temporaire de Windows est plus long que /tmp,
        // et seul le dossier « b… » doit dépasser MAX_PATH.
        let long = dir.join("a".repeat(100)).join("b".repeat(200));
        fs::create_dir_all(&long).expect("création");
        fs::write(long.join("dedans.txt"), b"x").expect("écriture");
        // « ? » est interdit sous Windows : un nom finissant par un point, que OneDrive
        // refuse aussi, s'y écrit par un chemin \\?\.
        let bad = if cfg!(windows) {
            "devis.txt."
        } else {
            "devis?.txt"
        };
        let bad_path = if cfg!(windows) {
            PathBuf::from(format!(r"\\?\{}", dir.join(bad).display()))
        } else {
            dir.join(bad)
        };
        fs::write(bad_path, b"x").expect("écriture");
        let mut h = Harness::new(&dir);
        h.app.session.as_mut().expect("session").tab = Tab::Migration;
        h.frame(vec![]);
        h.frame(vec![]);
        let names = |h: &Harness| -> Vec<String> {
            let tree = h.session().lock();
            h.session()
                .migration
                .list
                .rects
                .iter()
                .map(|(id, _)| tree.get(*id).name().to_string_lossy().into_owned())
                .collect()
        };
        assert_eq!(h.session().migration.selected, Some(Issue::LongPaths));
        assert_eq!(names(&h), ["b".repeat(200)]);
        let bad_names = h
            .session()
            .migration
            .issue_rects
            .iter()
            .find(|(issue, _)| *issue == Issue::BadNames)
            .expect("ligne")
            .1;
        h.click(bad_names.center(), PointerButton::Primary);
        h.frame(vec![]);
        assert_eq!(names(&h), [bad]);
        fs::remove_dir_all(&dir).expect("nettoyage");
    }

    #[test]
    fn migration_screen_estimates_the_checked_items() {
        use scandisk_core::copy_estimate::Volume;
        let dir = sample_dir("estimation");
        let mut h = Harness::new(&dir);
        h.app.session.as_mut().expect("session").tab = Tab::Migration;
        h.frame(vec![]);
        h.frame(vec![]);
        let chosen = |h: &Harness| {
            let tree = h.session().lock();
            h.session().migration.chosen(&tree)
        };
        assert_eq!(
            chosen(&h),
            Volume {
                bytes: 5110,
                files: 3,
                dirs: 3
            }
        );
        let beta = {
            let tree = h.session().lock();
            h.session()
                .migration
                .pick_rects
                .iter()
                .find(|(id, _)| tree.get(*id).name() == "Beta")
                .expect("ligne de Beta")
                .1
        };
        h.click(
            beta.left_center() + Vec2::new(6.0, 0.0),
            PointerButton::Primary,
        );
        h.frame(vec![]);
        assert_eq!(
            chosen(&h),
            Volume {
                bytes: 110,
                files: 2,
                dirs: 1
            },
            "Beta décoché"
        );
        fs::remove_dir_all(&dir).expect("nettoyage");
    }

    /// Les problèmes suivent les cases cochées ; un bouton montre les autres sans rien recocher.
    #[test]
    fn copy_problems_follow_the_checked_items() {
        use crate::migration_view::Issue;
        let _fr = scandisk_core::lang::scoped(scandisk_core::lang::Lang::Fr);
        let dir = sample_dir("problemes-coches");
        fs::write(dir.join("alpha/~$note.docx"), b"x").expect("écriture");
        fs::write(dir.join("Beta/~$bilan.docx"), b"x").expect("écriture");
        let mut h = Harness::new(&dir);
        h.app.session.as_mut().expect("session").tab = Tab::Migration;
        h.settle();
        let listed = |h: &Harness| h.session().migration.list.rects.len();
        assert_eq!(h.session().migration.selected, Some(Issue::BadNames));
        assert_eq!(listed(&h), 2);
        assert!(h.text_center("2\u{a0}éléments").is_some());
        let beta = h.id_of("Beta");
        let rects = &h.session().migration.pick_rects;
        let (_, rect) = rects.iter().find(|(id, _)| *id == beta).expect("Beta");
        let check = rect.left_center() + Vec2::new(6.0, 0.0);
        h.click(check, PointerButton::Primary);
        h.settle();
        let chosen = h.migration_total();
        assert_eq!(listed(&h), 1, "Beta décoché");
        let all = h
            .text_center("Voir tous les problèmes (2)")
            .expect("bouton");
        let title = h.text_rect(text::GUI_COPY_TITLE.get()).expect("titre");
        assert!((all.y - title.center().y).abs() < 2.0, "{all:?} {title:?}");
        assert!(all.x > title.right(), "{all:?} {title:?}");
        // La pastille du nombre garde sa hauteur, centrée elle aussi.
        let count = h.session().migration.count_rect.expect("pastille");
        assert!((all.y - count.center().y).abs() < 2.0, "{all:?} {count:?}");
        assert!(count.height() < 24.0, "{count:?}");
        h.click(all, PointerButton::Primary);
        h.settle();
        assert_eq!(listed(&h), 2);
        assert_eq!(h.migration_total(), chosen, "rien n'est recoché");
        // Un second clic sur le problème déplié le replie.
        let row = h.session().migration.issue_rects[0].1;
        h.click(
            row.left_center() + Vec2::new(12.0, 0.0),
            PointerButton::Primary,
        );
        h.settle();
        assert_eq!(h.session().migration.selected, None);
        assert_eq!(listed(&h), 0);
        fs::remove_dir_all(&dir).expect("nettoyage");
    }

    /// À 1100 × 700, les cases, les durées et les problèmes se voient sans défiler.
    #[test]
    fn the_migration_page_shows_problems_at_once() {
        let _fr = scandisk_core::lang::scoped(scandisk_core::lang::Lang::Fr);
        let dir = sample_dir("migration-visible");
        for index in 0..12 {
            fs::create_dir_all(dir.join(format!("dossier-{index}"))).expect("création");
        }
        fs::write(dir.join("alpha/~$note.docx"), b"x").expect("écriture");
        let mut h = Harness::new(&dir);
        h.size = Vec2::new(1100.0, 700.0);
        h.app.session.as_mut().expect("session").tab = Tab::Migration;
        h.settle();
        assert_eq!(h.session().migration.pick_rects.len(), 8);
        for label in [
            text::GUI_MIGRATION_COPY.get(),
            text::GUI_ESTIMATE_USB.get(),
            text::COPY_BAD_NAMES.get(),
            text::COPY_UNREADABLE_NONE.get(),
        ] {
            let rect = h.text_rect(label).unwrap_or_else(|| panic!("{label}"));
            assert!(rect.bottom() < h.size.y - 60.0, "{label} : {rect:?}");
        }
        assert_eq!(h.cut_texts(), Vec::<String>::new());
        fs::remove_dir_all(&dir).expect("nettoyage");
    }

    #[test]
    fn migration_screen_checks_a_copy_against_the_source() {
        use crate::migration_view::Pane;
        use scandisk_core::copy_check::Mismatch;
        let dir = sample_dir("verif-source");
        let copy = sample_dir("verif-copie");
        fs::remove_file(copy.join("alpha/small.bin")).expect("suppression");
        fs::write(copy.join("Gamma.txt"), vec![1u8; 99]).expect("écriture");
        let mut h = Harness::new(&dir);
        {
            let session = h.app.session.as_mut().expect("session");
            session.tab = Tab::Migration;
            session.migration.pane = Pane::After;
            session.migration.copy_root = Some(copy.clone());
            session.migration.verify_content = true;
        }
        h.size = Vec2::new(1100.0, 700.0);
        h.frame(vec![]);
        let tree = h.session().lock().clone();
        let options = h.app.options.clone();
        let ctx = h.ctx.clone();
        h.app
            .session
            .as_mut()
            .expect("session")
            .migration
            .start_check(&tree, options, &ctx);
        for _ in 0..1000 {
            h.frame(vec![]);
            if h.session().migration.check.is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        // La page défile jusqu'à la réponse, qui se voit en entier sans autre geste.
        h.settle();
        let title = h
            .shown_texts()
            .into_iter()
            .find(|text| text.starts_with(text::GUI_CHECK_INCOMPLETE.get()))
            .expect("résultat");
        let title = h.text_rect(&title).expect("résultat");
        let last = h
            .session()
            .migration
            .mismatch_rects
            .last()
            .expect("écarts")
            .1;
        assert!(
            title.top() > 0.0 && last.bottom() < h.size.y - 40.0,
            "{title:?} {last:?}"
        );
        let paths = |kind| -> Vec<String> {
            let (_, result) = h.session().migration.check.as_ref().expect("résultat");
            let check = result.as_ref().expect("vérification");
            check
                .items(kind)
                .iter()
                .map(|e| e.path.to_string_lossy().replace('\\', "/"))
                .collect()
        };
        assert_eq!(paths(Mismatch::Missing), ["alpha/small.bin"]);
        assert_eq!(paths(Mismatch::Size), ["Gamma.txt"]);
        assert!(paths(Mismatch::Content).is_empty(), "big.bin identique");
        h.frame(vec![]);
        assert_eq!(
            h.session().migration.check_selected,
            Some(Mismatch::Missing),
            "premier écart choisi"
        );
        assert_eq!(
            h.session().migration.mismatch_rects.len(),
            Mismatch::ALL.len()
        );
        fs::remove_dir_all(&dir).expect("nettoyage");
        fs::remove_dir_all(&copy).expect("nettoyage");
    }

    #[test]
    fn online_files_are_downloaded_only_with_the_box() {
        use crate::migration_view::Pane;
        use scandisk_core::NodeFlags;
        use scandisk_core::copy_check::Verdict;
        use scandisk_core::lang::{Lang, scoped};
        let _fr = scoped(Lang::Fr);
        let dir = sample_dir("enligne-source");
        let copy = sample_dir("enligne-copie");
        let mut h = Harness::new(&dir);
        h.size = Vec2::new(1100.0, 700.0);
        {
            let session = h.app.session.as_mut().expect("session");
            session.tab = Tab::Migration;
            session.migration.pane = Pane::After;
            session.migration.copy_root = Some(copy.clone());
        }
        let label = "Télécharger le fichier en ligne";
        let offered = |h: &mut Harness| {
            h.settle();
            h.shown_texts().iter().any(|text| text.starts_with(label))
        };
        h.app
            .session
            .as_mut()
            .expect("session")
            .migration
            .verify_content = true;
        assert!(!offered(&mut h), "aucun fichier en ligne");
        {
            let session = h.app.session.as_mut().expect("session");
            let mut tree = session.lock();
            let id = tree
                .iter()
                .find(|(_, node)| node.logical == 100 && !node.is_dir())
                .map(|(id, _)| id)
                .expect("Gamma.txt");
            tree.add_flags(id, NodeFlags::CLOUD);
            drop(tree);
            session.migration.invalidate();
            session.migration.verify_content = false;
        }
        assert!(!offered(&mut h), "contenu non demandé");
        h.app
            .session
            .as_mut()
            .expect("session")
            .migration
            .verify_content = true;
        assert!(offered(&mut h));
        let verdict = |h: &mut Harness| {
            let tree = h.session().lock().clone();
            let options = h.app.options.clone();
            let ctx = h.ctx.clone();
            let session = h.app.session.as_mut().expect("session");
            session.migration.start_check(&tree, options, &ctx);
            for _ in 0..1000 {
                h.frame(vec![]);
                if h.session().migration.check.is_some() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            h.settle();
            let (_, result) = h.session().migration.check.as_ref().expect("résultat");
            result.as_ref().expect("vérification").verdict()
        };
        assert!(!h.session().migration.download, "jamais cochée d'office");
        assert_eq!(verdict(&mut h), Verdict::Partial);
        assert!(
            h.shown_texts().iter().any(
                |text| text == "Aucun fichier manquant · contenu comparé pour 2 fichiers sur 3"
            )
        );
        // La page a défilé jusqu'au résultat : la case est au-dessus.
        let pos = Pos2::new(h.size.x * 0.6, h.size.y / 2.0);
        for _ in 0..20 {
            h.frame(vec![
                Event::PointerMoved(pos),
                Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: Vec2::new(0.0, 100.0),
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Unknown,
                    modifiers: Modifiers::NONE,
                },
            ]);
        }
        assert!(offered(&mut h));
        // Place manquante : rien ne se lance avant d'en avoir libéré et d'être revenu.
        let blocked = |h: &mut Harness| {
            let tree = h.session().lock().clone();
            let session = h.app.session.as_mut().expect("session");
            session.migration.download_blocked(&tree)
        };
        let tree = h.session().lock().clone();
        let migration = &mut h.app.session.as_mut().expect("session").migration;
        migration.pretend_full(&tree);
        assert!(!blocked(&mut h), "case non cochée");
        h.app.session.as_mut().expect("session").migration.download = true;
        h.settle();
        assert!(blocked(&mut h));
        assert_eq!(verdict(&mut h), Verdict::Partial);
        let migration = &mut h.app.session.as_mut().expect("session").migration;
        migration.pretend_full(&tree);
        h.frame(vec![Event::WindowFocused(true)]);
        for _ in 0..1000 {
            if !blocked(&mut h) {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
            h.frame(vec![]);
        }
        assert!(!blocked(&mut h), "place relue au retour");
        assert_eq!(verdict(&mut h), Verdict::Complete);
        fs::remove_dir_all(&dir).expect("nettoyage");
        fs::remove_dir_all(&copy).expect("nettoyage");
    }

    #[test]
    fn a_failed_copy_check_is_written_in_the_language_shown() {
        use crate::migration_view::Pane;
        use scandisk_core::lang::{Lang, scoped};
        let _fr = scoped(Lang::Fr);
        let dir = sample_dir("verif-erreur");
        let mut h = Harness::new(&dir);
        {
            let session = h.app.session.as_mut().expect("session");
            session.tab = Tab::Migration;
            session.migration.pane = Pane::After;
            session.migration.copy_root = Some(dir.join("absente"));
        }
        h.frame(vec![]);
        let tree = h.session().lock().clone();
        let options = h.app.options.clone();
        let ctx = h.ctx.clone();
        h.app
            .session
            .as_mut()
            .expect("session")
            .migration
            .start_check(&tree, options, &ctx);
        for _ in 0..1000 {
            h.frame(vec![]);
            if h.session().migration.check.is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(matches!(h.session().migration.check, Some((_, Err(_)))));
        h.app.set_language(LanguageChoice::En);
        h.frame(vec![]);
        let texts = h.shown_texts().join("\n");
        let english = format!(
            "{}{}",
            text::GUI_CHECK_FAILED.in_lang(Lang::En),
            text::COLON.in_lang(Lang::En)
        );
        let failure = texts
            .lines()
            .find(|line| line.starts_with(&english))
            .unwrap_or_else(|| panic!("échec en anglais absent : {texts}"));
        assert!(
            failure.contains(text::ERR_ROOT_UNREADABLE.in_lang(Lang::En)),
            "{failure}"
        );
        fs::remove_dir_all(&dir).expect("nettoyage");
    }

    #[test]
    fn ages_and_search_tabs() {
        use scandisk_core::filter::AgeBucket;
        let dir = sample_dir("ages-search");
        let mut h = Harness::new(&dir);
        let names = |h: &Harness, rects: &[(NodeId, egui::Rect)]| -> Vec<String> {
            let tree = h.session().lock();
            rects
                .iter()
                .map(|(id, _)| tree.get(*id).name().to_string_lossy().into_owned())
                .collect()
        };

        // Âge : tous les fichiers de test sont récents ; clic sur la tranche → ses fichiers.
        h.app.session.as_mut().expect("session").tab = Tab::Ages;
        h.frame(vec![]);
        let first = h.session().ages.bucket_rects[0];
        assert_eq!(first.0, AgeBucket::LessThanMonth);
        assert!(first.1.width() > 300.0);
        h.click(first.1.center(), PointerButton::Primary);
        let listed = names(&h, &h.session().ages.list.rects);
        assert_eq!(listed, ["big.bin", "Gamma.txt", "small.bin"]);

        // Recherche : motif, puis taille minimale ; une taille illisible ne relance rien.
        let session = h.app.session.as_mut().expect("session");
        session.tab = Tab::Search;
        session.search.pattern = "*.BIN".into();
        h.frame(vec![]);
        h.frame(vec![]);
        assert_eq!(
            names(&h, &h.session().search.list.rects),
            ["big.bin", "small.bin"]
        );
        h.app.session.as_mut().expect("session").search.min_size = "1 Kio".into();
        h.frame(vec![]);
        h.frame(vec![]);
        assert_eq!(names(&h, &h.session().search.list.rects), ["big.bin"]);
        h.app.session.as_mut().expect("session").search.min_size = "douze".into();
        h.frame(vec![]);
        h.frame(vec![]);
        assert_eq!(
            names(&h, &h.session().search.list.rects),
            ["big.bin"],
            "résultat conservé"
        );
        fs::remove_dir_all(&dir).expect("nettoyage");
    }

    #[test]
    fn duplicates_tab() {
        use crate::duplicates_view::DupRow;
        let dir = sample_dir("duplicates");
        fs::write(dir.join("alpha/gamma_copie.txt"), vec![1u8; 100]).expect("écriture");
        let mut h = Harness::new(&dir);
        let ctx = h.ctx.clone();
        {
            let session = h.app.session.as_mut().expect("session");
            session.tab = Tab::Duplicates;
            session.duplicates.min_size = "1".into();
            let tree = Arc::clone(&session.tree);
            let tree = tree.lock().unwrap_or_else(PoisonError::into_inner);
            session.duplicates.start(&tree, &ctx);
        }
        for _ in 0..500 {
            h.frame(vec![]);
            if h.session().duplicates.current_report().is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        h.frame(vec![]);
        let report = h
            .session()
            .duplicates
            .current_report()
            .expect("recherche terminée")
            .clone();
        assert_eq!(report.groups.len(), 1, "Gamma.txt et sa copie");
        assert_eq!(report.wasted(), 100);

        // Clic sur le groupe : il se déplie et montre les deux fichiers.
        let group = h.session().duplicates.row_rects[0];
        assert!(matches!(group.0, DupRow::Group(0, 2)));
        h.click(group.1.center(), PointerButton::Primary);
        let files: Vec<NodeId> = h
            .session()
            .duplicates
            .row_rects
            .iter()
            .filter_map(|(row, _)| match row {
                DupRow::File(id) => Some(*id),
                DupRow::Group(..) => None,
            })
            .collect();
        assert_eq!(files.len(), 2);

        // Double-clic sur un fichier : affiché dans l'arborescence.
        let file_rect = h.session().duplicates.row_rects[1].1;
        h.double_click(file_rect.center());
        assert_eq!(h.session().tab, Tab::Tree);
        assert_eq!(h.session().view.selected, Some(files[0]));

        // Un exemplaire à la corbeille : le groupe n'a plus lieu d'être.
        let copy = h.id_of("gamma_copie.txt");
        let ctx = h.ctx.clone();
        h.app.handle_action(&ctx, ViewAction::Trash(copy));
        h.app.trash_request = None;
        h.app.confirm_trash(copy);
        let trashed = !dir.join("alpha/gamma_copie.txt").exists();
        h.app.session.as_mut().expect("session").tab = Tab::Duplicates;
        h.frame(vec![]);
        if trashed {
            assert!(
                h.session().duplicates.row_rects.is_empty(),
                "groupe encore affiché"
            );
            purge_from_trash(&dir);
        }
        fs::remove_dir_all(&dir).expect("nettoyage");
    }

    #[test]
    fn duplicates_keep_the_oldest_copy_and_offer_the_others_to_the_trash() {
        use crate::duplicates_view::DupRow;
        use std::time::{Duration as StdDuration, SystemTime};
        let dir = sample_dir("doublons-garder");
        fs::write(dir.join("alpha/recent.bin"), vec![7u8; 4000]).expect("écriture");
        fs::write(dir.join("Beta/ancien.bin"), vec![7u8; 4000]).expect("écriture");
        let old = SystemTime::now() - StdDuration::from_secs(400 * 86_400);
        fs::File::options()
            .write(true)
            .open(dir.join("Beta/ancien.bin"))
            .and_then(|f| f.set_modified(old))
            .expect("date");
        let mut h = Harness::new(&dir);
        let ctx = h.ctx.clone();
        {
            let session = h.app.session.as_mut().expect("session");
            session.tab = Tab::Duplicates;
            session.duplicates.min_size = "1000".into();
            let tree = Arc::clone(&session.tree);
            let tree = tree.lock().unwrap_or_else(PoisonError::into_inner);
            session.duplicates.start(&tree, &ctx);
        }
        for _ in 0..500 {
            h.frame(vec![]);
            if h.session().duplicates.current_report().is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        h.frame(vec![]);
        let group = h.session().duplicates.row_rects[0].1;
        h.click(group.center(), PointerButton::Primary);
        let rows = h.session().duplicates.row_rects.clone();
        let files: Vec<(NodeId, Rect)> = rows
            .iter()
            .filter_map(|&(row, rect)| match row {
                DupRow::File(id) => Some((id, rect)),
                DupRow::Group(..) => None,
            })
            .collect();
        // Le plus ancien d'abord : c'est l'exemplaire à garder.
        assert_eq!(files[0].0, h.id_of("ancien.bin"));
        assert_eq!(files[1].0, h.id_of("recent.bin"));
        // « Corbeille » sur l'autre exemplaire : la confirmation s'ouvre pour lui seul.
        let button = Pos2::new(files[1].1.right() - 30.0, files[1].1.center().y);
        h.click(button, PointerButton::Primary);
        assert_eq!(h.app.trash_request, Some(h.id_of("recent.bin")));
        // Sur l'exemplaire à garder, le même endroit ne propose rien.
        h.app.trash_request = None;
        let keep = Pos2::new(files[0].1.right() - 30.0, files[0].1.center().y);
        h.click(keep, PointerButton::Primary);
        assert_eq!(h.app.trash_request, None);
        fs::remove_dir_all(&dir).expect("nettoyage");
    }

    /// Les fichiers personnels d'abord ; les copies des programmes ont leur liste, sans conseil
    /// de suppression. Une copie de programme dans un groupe personnel n'est jamais celle à
    /// garder, et sa suppression est annoncée comme risquée.
    #[test]
    fn duplicates_put_personal_files_first_and_programs_apart() {
        use crate::duplicates_view::DupRow;
        let dir = sample_dir("doublons-cotes");
        fs::create_dir_all(dir.join("steamapps")).expect("création");
        for (path, byte, size, days) in [
            ("alpha/photo.jpg", 1u8, 4000, 1),
            ("Beta/photo.jpg", 1, 4000, 5),
            ("steamapps/photo.jpg", 1, 4000, 9),
            ("alpha/moteur.dll", 2, 9000, 1),
            ("Beta/moteur.dll", 2, 9000, 2),
            // Une seule copie personnelle : rien à trier pour l'utilisateur.
            ("alpha/logo.png", 3, 3000, 1),
            ("steamapps/logo.png", 3, 3000, 9),
        ] {
            let path = dir.join(path);
            fs::write(&path, vec![byte; size]).expect("écriture");
            let date = std::time::SystemTime::now() - Duration::from_secs(days * 86_400);
            fs::File::options()
                .write(true)
                .open(path)
                .and_then(|file| file.set_modified(date))
                .expect("date");
        }
        let mut h = Harness::new(&dir);
        h.app.session.as_mut().expect("session").tab = Tab::Duplicates;
        h.app.session.as_mut().expect("session").duplicates.min_size = "2000".into();
        h.frame(vec![]);
        let start = h.text_center(text::GUI_DUP_START.get()).expect("bouton");
        h.click(start, PointerButton::Primary);
        for _ in 0..500 {
            h.frame(vec![]);
            if h.session().duplicates.current_report().is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        h.frame(vec![]);
        let rows = |h: &Harness| -> Vec<DupRow> {
            let rects = &h.session().duplicates.row_rects;
            rects.iter().map(|&(row, _)| row).collect()
        };
        let report = h.session().duplicates.current_report().expect("résultat");
        assert_eq!(report.total(Side::Personal), (1, 4000));
        assert_eq!(report.total(Side::Programs), (2, 12_000));
        assert!(matches!(rows(&h)[..], [DupRow::Group(_, 2)]), "photo seule");
        let group = h.session().duplicates.row_rects[0].1.center();
        h.click(group, PointerButton::Primary);
        let steam = {
            let tree = h.session().lock();
            let mut files = tree.descendants(NodeId::ROOT);
            files.find(|&id| tree.path(id).ends_with("steamapps/photo.jpg"))
        }
        .expect("copie de Steam");
        let files = rows(&h);
        assert_eq!(files.len(), 4);
        assert_eq!(files[3], DupRow::File(steam), "copie du programme à la fin");
        let duplicates = &h.session().duplicates;
        assert_eq!(
            duplicates.current_report().and_then(|r| r.why(steam)),
            Some(Why::Steam)
        );
        assert!(duplicates.needed(steam));
        assert!(h.text_center(Why::Steam.label()).is_some());
        // Pas de « Corbeille » directe sur cette copie : seulement le menu.
        let last = h.session().duplicates.row_rects[3].1;
        let button = Pos2::new(last.right() - 18.0, last.center().y);
        h.click(button, PointerButton::Primary);
        assert_eq!(h.app.trash_request, None);
        h.frame(vec![]);
        let trash = h.text_center(text::GUI_MENU_TRASH.get()).expect("menu");
        h.click(trash, PointerButton::Primary);
        assert_eq!(h.app.trash_request, Some(steam));
        for _ in 0..200 {
            h.frame(vec![]);
            if h.text_center(text::GUI_DUP_NEEDED.get()).is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(h.text_center(text::GUI_DUP_NEEDED.get()).is_some());
        h.app.trash_request = None;
        h.frame(vec![]);

        let programs = h.session().duplicates.side_rects[1].center();
        h.click(programs, PointerButton::Primary);
        h.frame(vec![]);
        assert!(matches!(
            rows(&h)[..],
            [DupRow::Group(_, 2), DupRow::Group(_, 2)]
        ));
        assert!(h.text_center(text::GUI_DUP_PROGRAMS_NOTE.get()).is_some());
        let group = h.session().duplicates.row_rects[0].1.center();
        h.click(group, PointerButton::Primary);
        assert_eq!(rows(&h).len(), 4);
        assert!(h.text_center(text::GUI_DUP_KEEP.get()).is_none());
        fs::remove_dir_all(&dir).expect("nettoyage");
    }

    /// Seule copie personnelle, face à la corbeille ou à un programme : pas de « Corbeille »
    /// directe, et la confirmation dit ce que vaut l'exemplaire qui resterait. De même pour un
    /// groupe personnel dont on vient de retirer l'avant-dernière copie.
    #[test]
    fn the_only_personal_copy_is_not_offered_to_the_trash() {
        use crate::duplicates_view::DupRow;
        let dir = sample_dir("doublons-seule-copie");
        for (path, byte, size) in [
            ("alpha/photo.jpg", 1u8, 4000),
            (".local/share/Trash/files/photo.jpg", 1, 4000),
            ("alpha/logo.png", 2, 3000),
            ("Beta/logo.png", 2, 3000),
            (".local/share/Trash/files/logo.png", 2, 3000),
            ("steamapps/logo.png", 2, 3000),
        ] {
            let path = dir.join(path);
            fs::create_dir_all(path.parent().expect("dossier")).expect("création");
            fs::write(&path, vec![byte; size]).expect("écriture");
        }
        let mut h = Harness::new(&dir);
        h.app.session.as_mut().expect("session").tab = Tab::Duplicates;
        h.app.session.as_mut().expect("session").duplicates.min_size = "2000".into();
        h.frame(vec![]);
        let start = h.text_center(text::GUI_DUP_START.get()).expect("bouton");
        h.click(start, PointerButton::Primary);
        for _ in 0..500 {
            h.frame(vec![]);
            if h.session().duplicates.current_report().is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        h.frame(vec![]);
        let find = |h: &Harness, name: &str| -> NodeId {
            let tree = h.session().lock();
            let mut files = tree.descendants(NodeId::ROOT);
            files
                .find(|&id| tree.path(id).ends_with(name))
                .expect("fichier")
        };
        let (photo, logo, last_logo) = (
            find(&h, "alpha/photo.jpg"),
            find(&h, "alpha/logo.png"),
            find(&h, "Beta/logo.png"),
        );
        let left = |h: &Harness, id: NodeId| {
            let tree = h.session().lock();
            h.session().duplicates.poor_copy_left(&tree, id, false)
        };
        assert_eq!(left(&h, logo), None, "une autre copie personnelle reste");

        let programs = h.session().duplicates.side_rects[1].center();
        h.click(programs, PointerButton::Primary);
        h.frame(vec![]);
        let group = h.session().duplicates.row_rects[0].1.center();
        h.click(group, PointerButton::Primary);
        let (row, rect) = h.session().duplicates.row_rects[1];
        assert_eq!(row, DupRow::File(photo));
        assert!(h.text_center(text::GUI_DUP_ONLY.get()).is_some());
        let button = Pos2::new(rect.right() - 18.0, rect.center().y);
        h.click(button, PointerButton::Primary);
        assert_eq!(h.app.trash_request, None, "pas de bouton direct");
        h.frame(vec![]);
        let trash = h.text_center(text::GUI_MENU_TRASH.get()).expect("menu");
        h.click(trash, PointerButton::Primary);
        assert_eq!(h.app.trash_request, Some(photo));
        let warning = format!(
            "{} {}",
            text::GUI_DUP_ONLY_WARNING.get(),
            text::GUI_DUP_OTHER_IN_TRASH.get()
        );
        let named = format!("({})", Why::Trash.label());
        let mut shown = Vec::new();
        for _ in 0..500 {
            h.frame(vec![]);
            shown = h.shown_texts();
            if shown.iter().any(|text| text.ends_with(&named)) {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(shown.contains(&warning), "{shown:?}");
        assert!(shown.iter().any(|text| text.ends_with(&named)), "{shown:?}");
        let has = |note: &scandisk_core::text::Tr| shown.iter().any(|text| text == note.get());
        assert!(has(&text::GUI_DUP_RESTORE_NOTE), "{shown:?}");
        assert!(!has(&text::GUI_TRASH_FILE_NOTE), "{shown:?}");
        h.app.trash_request = None;
        h.frame(vec![]);
        // Le fichier déjà jeté n'a pas non plus de bouton « Corbeille ».
        let binned = h.session().duplicates.row_rects[2].1;
        let button = Pos2::new(binned.right() - 60.0, binned.center().y);
        h.click(button, PointerButton::Primary);
        assert_eq!(h.app.trash_request, None, "déjà dans la corbeille");

        // De deux copies personnelles à une : l'exemplaire du programme passe avant celui de
        // la corbeille, sans devenir une copie personnelle.
        forget_removed(h.app.session.as_mut().expect("session"), logo);
        h.frame(vec![]);
        let report = h.session().duplicates.current_report().expect("résultat");
        assert_eq!(report.total(Side::Personal), (0, 0));
        let warning = format!(
            "{} {}",
            text::GUI_DUP_ONLY_WARNING.get(),
            text::GUI_DUP_OTHER_IN_PROGRAMS.get()
        );
        assert_eq!(left(&h, last_logo), Some(warning));
        let steam = find(&h, "steamapps/logo.png");
        let other = {
            let tree = h.session().lock();
            h.session().duplicates.other_copy(&tree, last_logo)
        };
        assert_eq!(other, Some(steam));
        assert_eq!(left(&h, steam), None);
        fs::remove_dir_all(&dir).expect("nettoyage");
    }

    /// Réanalyse d'un dossier après la recherche : un fichier au même endroit, de même taille
    /// et de même date, reste dans les doublons ; ceux qui ont disparu ou changé en sortent, et
    /// l'écran conseille de relancer la recherche. Un groupe réduit à un fichier ne compte plus
    /// nulle part. La réanalyse qui suit une mise à la corbeille incomplète fait de même.
    #[test]
    fn duplicates_follow_a_rescan() {
        use crate::duplicates_view::DupRow;
        let dir = sample_dir("doublons-reanalyse");
        let sized = |name: &str, size: usize| {
            fs::write(dir.join(name), vec![7u8; size]).expect("écriture");
        };
        let four = ["alpha/un.bin", "alpha/date.bin", "alpha/taille.bin"];
        for name in four.into_iter().chain(["alpha/parti.bin", "Beta/deux.bin"]) {
            sized(name, 4000);
        }
        sized("alpha/quatre.bin", 3000);
        sized("Beta/cinq.bin", 3000);
        let mut h = Harness::new(&dir);
        let ctx = h.ctx.clone();
        {
            let session = h.app.session.as_mut().expect("session");
            session.tab = Tab::Duplicates;
            session.duplicates.min_size = "2000".into();
            let tree = Arc::clone(&session.tree);
            let tree = tree.lock().unwrap_or_else(PoisonError::into_inner);
            session.duplicates.start(&tree, &ctx);
        }
        for _ in 0..500 {
            h.frame(vec![]);
            if h.session().duplicates.current_report().is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        h.frame(vec![]);
        let rows = |h: &Harness| -> Vec<DupRow> {
            let rects = &h.session().duplicates.row_rects;
            rects.iter().map(|(row, _)| *row).collect()
        };
        // Fichiers des groupes, tous encore dans l'arbre.
        let files = |h: &Harness| -> Vec<Vec<PathBuf>> {
            let session = h.session();
            let tree = session.lock();
            let report = session.duplicates.current_report().expect("résultat");
            let paths = |ids: &[NodeId]| {
                assert!(ids.iter().all(|&id| tree.is_attached(id)));
                let mut paths: Vec<PathBuf> = ids.iter().map(|&id| tree.path(id)).collect();
                paths.sort();
                paths
            };
            report.groups.iter().map(|g| paths(&g.files)).collect()
        };
        assert_eq!(rows(&h), [DupRow::Group(0, 5), DupRow::Group(1, 2)]);
        let first = h.session().duplicates.row_rects[0].1.center();
        h.click(first, PointerButton::Primary);
        h.frame(vec![]);
        assert_eq!(rows(&h).len(), 7, "premier groupe déplié");

        fs::remove_file(dir.join("alpha/parti.bin")).expect("suppression");
        sized("alpha/taille.bin", 4001);
        fs::File::options()
            .write(true)
            .open(dir.join("alpha/date.bin"))
            .and_then(|file| file.set_modified(std::time::UNIX_EPOCH))
            .expect("date");
        let alpha = h.id_of("alpha");
        h.app.start_rescan(alpha);
        h.wait_idle();
        h.frame(vec![]);
        let same = [dir.join("Beta/deux.bin"), dir.join("alpha/un.bin")];
        let small = [dir.join("Beta/cinq.bin"), dir.join("alpha/quatre.bin")];
        assert_eq!(files(&h), [same.to_vec(), small.to_vec()]);
        assert_eq!(rows(&h).len(), 4, "toujours déplié");
        let report = h.session().duplicates.current_report().expect("résultat");
        assert!(report.outdated);
        assert_eq!(report.wasted(), 7000);
        assert!(h.text_center(text::DUP_OUTDATED.get()).is_some());

        fs::remove_file(dir.join("alpha/quatre.bin")).expect("suppression");
        let gone = h.id_of("quatre.bin");
        h.app
            .rescan_after_trash(gone, &dir.join("alpha/quatre.bin"));
        h.wait_idle();
        h.frame(vec![]);
        assert_eq!(files(&h), [same.to_vec()]);

        fs::remove_file(dir.join("Beta/deux.bin")).expect("suppression");
        let beta = h.id_of("Beta");
        h.app.start_rescan(beta);
        h.wait_idle();
        h.frame(vec![]);
        let report = h.session().duplicates.current_report().expect("résultat");
        assert_eq!((report.groups.len(), report.wasted()), (0, 0));
        assert!(rows(&h).is_empty());
        fs::remove_dir_all(&dir).expect("nettoyage");
    }

    /// Une copie remplacée par un lien dur vers l'autre reste dans les doublons après une
    /// réanalyse, mais supprimer un des deux noms ne libérerait rien : l'espace récupérable
    /// n'est plus annoncé que comme un maximum, à l'écran et dans les rapports.
    #[test]
    fn space_is_only_a_maximum_after_a_rescan() {
        use scandisk_core::report::{Listing, ReportInput, write_html};
        let dir = sample_dir("doublons-lien-dur");
        let (one, two) = (dir.join("alpha/un.bin"), dir.join("Beta/deux.bin"));
        for path in [&one, &two] {
            fs::write(path, vec![7u8; 4000]).expect("écriture");
            fs::File::options()
                .write(true)
                .open(path)
                .and_then(|file| file.set_modified(std::time::UNIX_EPOCH))
                .expect("date");
        }
        let mut h = Harness::new(&dir);
        let ctx = h.ctx.clone();
        {
            let session = h.app.session.as_mut().expect("session");
            session.tab = Tab::Duplicates;
            session.duplicates.min_size = "2000".into();
            let tree = Arc::clone(&session.tree);
            let tree = tree.lock().unwrap_or_else(PoisonError::into_inner);
            session.duplicates.start(&tree, &ctx);
        }
        for _ in 0..500 {
            h.frame(vec![]);
            if h.session().duplicates.current_report().is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        let units = h.app.display.units;
        let exact = format_size(4000, units);
        let most = format!("{} {exact}", text::DUP_UP_TO.get());
        let summary = |space: &str| format!("{space} {}", text::DUP_EXTRA.get());
        // Page HTML et texte du PDF, en WinAnsi.
        let reports = |h: &Harness| -> (String, Vec<u8>) {
            let session = h.session();
            let tree = session.lock();
            let input = ReportInput {
                tree: &tree,
                scanned_at: 1_700_000_000,
                machine: Default::default(),
                client: None,
                errors: 0,
                units,
                kind: scandisk_core::SizeKind::Logical,
                volume: None,
                duplicates: session.duplicates.current_report(),
                listing: Listing::default(),
            };
            let (mut html, mut pdf) = (Vec::new(), Vec::new());
            write_html(&input, &mut html).expect("html");
            scandisk_core::pdf_report::write_pdf(&input, &mut pdf).expect("pdf");
            (String::from_utf8(html).expect("utf-8"), pdf)
        };
        let winansi = |s: &str| -> Vec<u8> { s.chars().map(|c| c as u32 as u8).collect() };
        let count =
            |pdf: &[u8], needle: &[u8]| pdf.windows(needle.len()).filter(|w| *w == needle).count();
        assert!(h.text_center(&summary(&exact)).is_some());
        assert!(h.text_center(&exact).is_some(), "ligne du groupe");
        let (html, pdf) = reports(&h);
        assert!(html.contains(&exact) && !html.contains(&most));
        assert_eq!(count(&pdf, &winansi(&most)), 0);

        fs::remove_file(&two).expect("suppression");
        fs::hard_link(&one, &two).expect("lien dur");
        let beta = h.id_of("Beta");
        h.app.start_rescan(beta);
        h.wait_idle();
        h.frame(vec![]);
        assert!(h.text_center(&summary(&most)).is_some());
        assert!(h.text_center(&most).is_some(), "ligne du groupe");
        assert!(h.text_center(&summary(&exact)).is_none());
        // Chiffre du haut, recommandations, résumé des doublons et groupe.
        let (html, pdf) = reports(&h);
        assert_eq!(html.matches(&most).count(), 4);
        assert_eq!(count(&pdf, &winansi(&most)), 4);
        fs::remove_dir_all(&dir).expect("nettoyage");
    }

    /// Suppression depuis l'écran « Doublons » : les deux exemplaires sont relus. Un écart, un
    /// exemplaire disparu ou une lecture impossible sont annoncés, sans retirer le bouton.
    #[test]
    fn a_duplicate_is_compared_before_it_is_deleted() {
        let dir = sample_dir("doublons-relus");
        let (old, new) = (dir.join("alpha/ancien.bin"), dir.join("Beta/recent.bin"));
        fs::write(&old, vec![7u8; 4000]).expect("écriture");
        fs::write(&new, vec![7u8; 4000]).expect("écriture");
        let dated = |secs: u64| {
            let file = fs::File::options().write(true).open(&old).expect("fichier");
            file.set_modified(std::time::UNIX_EPOCH + Duration::from_secs(secs))
                .expect("date");
        };
        dated(1_000_000);
        let mut h = Harness::new(&dir);
        h.app.recycle_check = |_, _| Err(NoRecycleBin::Network);
        let ctx = h.ctx.clone();
        let target = h.id_of("recent.bin");
        let other = h.id_of("ancien.bin");
        let shown = h.session().lock().path(other);
        let shown = shown.display().to_string();
        let running = text::DUP_RECHECK_RUNNING.get();
        let warnings = [
            text::DUP_RECHECK_DIFFERENT.get(),
            text::DUP_RECHECK_MISSING.get(),
            text::DUP_RECHECK_UNREADABLE.get(),
        ];
        let named = |h: &mut Harness| h.shown_texts().iter().any(|text| text.contains(&shown));
        // Ouvre la confirmation, attend la fin de la lecture et rend l'avertissement affiché.
        let ask = |h: &mut Harness| -> Option<&'static str> {
            h.app.handle_action(&ctx, ViewAction::Trash(target));
            for _ in 0..500 {
                h.frame(vec![]);
                if h.text_center(running).is_none() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            assert!(h.text_center(running).is_none(), "lecture finie");
            let found = warnings.into_iter().find(|w| h.text_center(w).is_some());
            if found.is_some() {
                assert!(
                    named(h),
                    "l'autre exemplaire est nommé avec l'avertissement"
                );
            }
            found
        };

        // Hors de l'écran « Doublons », rien n'est relu.
        assert_eq!(ask(&mut h), None);
        assert!(h.app.trash_recheck.is_none());
        h.key(Key::Escape);

        {
            let session = h.app.session.as_mut().expect("session");
            session.tab = Tab::Duplicates;
            session.duplicates.min_size = "2000".into();
            let tree = Arc::clone(&session.tree);
            let tree = tree.lock().unwrap_or_else(PoisonError::into_inner);
            session.duplicates.start(&tree, &ctx);
        }
        for _ in 0..500 {
            h.frame(vec![]);
            if h.session().duplicates.current_report().is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(ask(&mut h), None, "identiques");
        assert!(named(&mut h), "la copie relue est nommée");
        assert!(h.app.trash_recheck.is_some(), "relus");
        h.key(Key::Escape);

        // Trouvé identique, puis disparu avant le clic : comparé de nouveau, rien n'est supprimé.
        // Dans la plus petite fenêtre au plus fort zoom, l'avertissement se voit sans défiler.
        let label = text::GUI_DELETE_CONFIRM.get();
        let size = std::mem::replace(&mut h.size, window::MIN_SIZE / style::ZOOM_MAX);
        let screen = Rect::from_min_size(Pos2::ZERO, h.size);
        assert_eq!(ask(&mut h), None);
        let aside = dir.join("alpha/ailleurs.bin");
        fs::rename(&old, &aside).expect("déplacement");
        h.time += DELETE_ARM_SECS;
        h.frame(vec![]);
        let button = h.text_center(label).expect("bouton affiché");
        h.click(button, PointerButton::Primary);
        assert_eq!(h.app.trash_request, Some(target), "toujours ouverte");
        // Attente sans dessiner : une image avance l'horloge simulée, et le bouton serait
        // réarmé avant le second appui si la lecture durait.
        for _ in 0..500 {
            let recheck = h.app.trash_recheck.as_mut().expect("relecture");
            if recheck.outcome().is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        let warning = h.text_center(warnings[1]).expect("avertissement");
        assert!(screen.shrink(8.0).contains(warning), "{warning:?}");
        // Le second appui d'un double-clic ne supprime rien.
        let button = h.text_center(label).expect("bouton affiché");
        h.click(button, PointerButton::Primary);
        assert_eq!(h.app.trash_request, Some(target), "toujours ouverte");
        assert!(new.exists());
        fs::rename(&aside, &old).expect("retour");
        h.key(Key::Escape);
        h.size = size;

        // Même taille, même date, autre contenu.
        fs::write(&old, vec![8u8; 4000]).expect("écriture");
        dated(1_000_000);
        assert_eq!(ask(&mut h), Some(warnings[0]));
        h.key(Key::Escape);
        fs::remove_file(&old).expect("suppression");
        assert_eq!(ask(&mut h), Some(warnings[1]));
        h.key(Key::Escape);

        // Lecture en cours : le bouton attend, Annuler ferme et arrête la lecture.
        h.app.handle_action(&ctx, ViewAction::Trash(target));
        let (answer, result) = crossbeam_channel::bounded(1);
        let cancel = CancelToken::new();
        h.app.trash_recheck = Some(TrashRecheck {
            other: old.clone(),
            cancel: cancel.clone(),
            result,
            seen: None,
            outcome: None,
            again: false,
        });
        h.frame(vec![]);
        h.time += DELETE_ARM_SECS;
        h.frame(vec![]);
        assert!(h.text_center(running).is_some());
        let button = h.text_center(label).expect("bouton affiché");
        h.click(button, PointerButton::Primary);
        assert_eq!(h.app.trash_request, Some(target), "lecture en cours");
        let stop = h.text_center(text::GUI_TRASH_CANCEL.get());
        h.click(stop.expect("Annuler"), PointerButton::Primary);
        assert_eq!(h.app.trash_request, None);
        assert!(cancel.is_cancelled(), "lecture arrêtée");
        assert!(new.exists(), "rien d'effacé");
        drop(answer);

        // Comparaison impossible : annoncée, et la suppression reste possible.
        h.app.handle_action(&ctx, ViewAction::Trash(target));
        let (answer, result) = crossbeam_channel::bounded(1);
        let unreadable = (None, Some(Recheck::Unreadable));
        answer.send(unreadable).expect("réponse");
        h.app.trash_recheck = Some(TrashRecheck {
            other: old.clone(),
            cancel: CancelToken::new(),
            result,
            seen: None,
            outcome: None,
            again: false,
        });
        h.frame(vec![]);
        assert!(h.text_center(warnings[2]).is_some());
        h.time += DELETE_ARM_SECS;
        h.frame(vec![]);
        let button = h.text_center(label).expect("bouton affiché");
        h.click(button, PointerButton::Primary);
        assert!(!new.exists(), "supprimé après confirmation");
        fs::remove_dir_all(&dir).expect("nettoyage");
    }

    /// Chemins longs et petite fenêtre agrandie par le zoom : l'avertissement de la comparaison et
    /// les deux boutons des deux confirmations restent à l'écran, sans faire défiler.
    #[test]
    fn trash_buttons_stay_on_a_small_screen() {
        let dir = sample_dir("corbeille-petite");
        let long = dir.join("dossier au nom vraiment long ".repeat(3).trim());
        fs::create_dir_all(&long).expect("création");
        fs::write(long.join("visé.bin"), b"contenu").expect("écriture");
        let other = long.join("autre exemplaire.bin");
        let mut h = Harness::new(&dir);
        let ctx = h.ctx.clone();
        let target = h.id_of("visé.bin");
        let bin = (None, text::GUI_TRASH_CONFIRM.get());
        let delete = (Some(NoRecycleBin::Network), text::GUI_DELETE_CONFIRM.get());
        let warnings = [
            (Recheck::Different, text::DUP_RECHECK_DIFFERENT.get()),
            (Recheck::OtherMissing, text::DUP_RECHECK_MISSING.get()),
            (Recheck::Unreadable, text::DUP_RECHECK_UNREADABLE.get()),
        ];
        let cases = warnings.map(|w| [(bin, w), (delete, w)]);
        for zoom in [1.0, 1.5, style::ZOOM_MAX] {
            h.size = window::MIN_SIZE / zoom;
            let screen = Rect::from_min_size(Pos2::ZERO, h.size);
            for ((no_bin, label), (outcome, warning)) in cases.into_iter().flatten() {
                h.app.handle_action(&ctx, ViewAction::Trash(target));
                h.app.trash_no_bin = no_bin;
                h.app.trash_recheck = Some(TrashRecheck {
                    other: other.clone(),
                    cancel: CancelToken::new(),
                    result: crossbeam_channel::never(),
                    seen: None,
                    outcome: Some(outcome),
                    again: false,
                });
                for _ in 0..4 {
                    h.frame(vec![]);
                }
                for label in [warning, label, text::GUI_TRASH_CANCEL.get()] {
                    let center = h.text_center(label);
                    assert!(
                        center.is_some_and(|c| screen.shrink(8.0).contains(c)),
                        "zoom {zoom}, « {label} » : {center:?}"
                    );
                }
                let cancel = h.text_center(text::GUI_TRASH_CANCEL.get());
                h.click(cancel.expect("Annuler"), PointerButton::Primary);
                assert_eq!(h.app.trash_request, None, "zoom {zoom}");
            }
        }
        fs::remove_dir_all(&dir).expect("nettoyage");
    }

    /// Un zoom enregistré n'agrandit pas la fenêtre au lancement, et une taille trop grande
    /// enregistrée par une version précédente revient dans l'écran, dès le premier lancement.
    #[test]
    fn a_saved_zoom_keeps_the_window_inside_the_screen() {
        let screen = Vec2::new(1920.0, 1080.0);
        let shrunk = screen * 0.9;
        let usual = Vec2::new(1100.0, 700.0);
        for (zoom, saved, maximized, expected) in [
            (1.0, [1100.0, 700.0], false, usual),
            (1.1, [1100.0, 700.0], false, usual),
            (1.5, [1100.0, 700.0], false, usual),
            (1.1, [1901.0, 1069.0], false, shrunk),
            (1.5, [2592.0, 1458.0], false, shrunk),
            // Agrandie d'office à l'ouverture : elle le reste, la taille enregistrée est saine.
            (1.5, [2592.0, 1458.0], true, shrunk),
            (1.5, [1100.0, 700.0], true, usual),
        ] {
            let ctx = egui::Context::default();
            let prefs = Prefs {
                zoom,
                window_size: Some(saved),
                ..Prefs::default()
            };
            let mut app = ScanDiskApp::with_prefs(None, Tab::Tree, &ctx, prefs, false);
            // Taille de la fenêtre en pixels, suivie comme le fait eframe.
            let mut window = if maximized { screen } else { saved.into() };
            for _ in 0..4 {
                let points = ctx.zoom_factor();
                let rect = Rect::from_min_size(Pos2::ZERO, window / points);
                let mut raw = RawInput {
                    screen_rect: Some(rect),
                    ..Default::default()
                };
                let info = raw.viewports.entry(egui::ViewportId::ROOT).or_default();
                info.monitor_size = Some(screen / points);
                info.maximized = Some(maximized);
                let mut output = ctx.run_ui(raw, |ui| app.track_window(ui.ctx()));
                output.textures_delta.clear();
                for command in &output.viewport_output[&egui::ViewportId::ROOT].commands {
                    if let (egui::ViewportCommand::InnerSize(size), false) = (command, maximized) {
                        window = *size * ctx.zoom_factor();
                    }
                }
            }
            let case = format!("zoom {zoom}, taille enregistrée {saved:?} : {window:?}");
            assert!(maximized || (window - expected).length() < 1.0, "{case}");
            let kept = Vec2::from(app.current_prefs(&ctx).window_size.expect("taille"));
            assert!((kept - expected).length() < 1.0, "{case}, puis {kept:?}");
        }
    }

    /// Un dossier qui n'est pas synchronisé (ici, celui de l'analyse) : refus expliqué
    /// tout de suite, sans confirmation qui promettrait une copie en ligne.
    #[test]
    fn free_up_space_is_refused_outside_a_synchronized_folder() {
        let dir = sample_dir("free-up-refused");
        let mut h = Harness::new(&dir);
        let beta = h.id_of("Beta");
        let ctx = h.ctx.clone();
        h.app
            .handle_action(&ctx, ViewAction::Shortcut(beta, Shortcut::FreeUpSpace));
        assert_eq!(h.app.free_up_request, None, "confirmation proposée");
        assert!(h.app.free_up_rx.is_none());
        let message = h.app.message.as_ref().expect("message");
        assert!(message.error, "{}", message.text);
        assert!(
            message.text.starts_with(text::GUI_FREE_UP_FAILED.get())
                && message.text.ends_with(text::FREE_UP_NOT_SYNCED.get()),
            "{}",
            message.text
        );
        fs::remove_dir_all(&dir).expect("nettoyage");
    }

    #[test]
    fn free_up_space_asks_first_then_reports() {
        let dir = sample_dir("free-up");
        let mut h = Harness::new(&dir);
        h.app.free_up_check = |_| Ok(());
        let beta = h.id_of("Beta");
        let ctx = h.ctx.clone();
        h.app
            .handle_action(&ctx, ViewAction::Shortcut(beta, Shortcut::FreeUpSpace));
        assert_eq!(h.app.free_up_request, Some(beta), "confirmation d'abord");
        h.frame(vec![]);
        h.key(Key::Escape);
        assert_eq!(h.app.free_up_request, None, "Échap annule");
        assert!(h.app.free_up_rx.is_none(), "rien lancé sans confirmation");

        h.app.start_free_up(beta);
        for _ in 0..400 {
            h.frame(vec![]);
            if h.app.free_up_rx.is_none() {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        let message = h.app.message.as_ref().expect("message");
        assert!(message.error, "dossier non synchronisé : {}", message.text);
        assert!(
            message.text.starts_with(text::GUI_FREE_UP_FAILED.get()),
            "{}",
            message.text
        );
        fs::remove_dir_all(&dir).expect("nettoyage");
    }

    #[test]
    fn save_compare_open_and_export() {
        let dir = sample_dir("phase6");
        let out = std::env::temp_dir().join(format!("scandisk-ui-exports-{}", std::process::id()));
        let _ = fs::remove_dir_all(&out);
        fs::create_dir_all(&out).expect("création");
        let mut h = Harness::new(&dir);
        let wait_export = |h: &mut Harness| {
            for _ in 0..500 {
                h.frame(vec![]);
                if h.app.export_rx.is_none() {
                    return;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            panic!("export trop long");
        };

        // Enregistrement de l'analyse, puis modification du dossier et nouvelle analyse.
        let saved = out.join("avant.scandisk");
        h.app.export_to(ExportKind::Snapshot, saved.clone(), None);
        wait_export(&mut h);
        assert!(
            saved.exists(),
            "{:?}",
            h.app.message.as_ref().map(|m| m.text.clone())
        );
        fs::write(dir.join("Beta/inner/big.bin"), vec![1u8; 3 << 20]).expect("écriture");
        h.app.start_scan(&dir);
        h.wait_idle();

        // Comparaison : « Beta » a grossi d'environ 3 Mio.
        h.app.compare_with_file(&saved);
        assert_eq!(h.session().tab, Tab::Changes);
        h.frame(vec![]);
        assert_eq!(h.session().changes.row_names, ["Beta"]);

        // Exports : HTML, CSV, JSON écrits dans un autre thread (tous les niveaux).
        h.app.export_listing.levels = None;
        for (kind, name) in [
            (ExportKind::Html, "r.html"),
            (ExportKind::Csv, "t.csv"),
            (ExportKind::Json, "d.json"),
        ] {
            h.app.export_to(kind, out.join(name), None);
            wait_export(&mut h);
            let written = fs::read_to_string(out.join(name)).expect("export absent");
            assert!(written.contains("big.bin"), "{name}");
        }

        // Export d'une arborescence seule (clic droit ou « Dossier sélectionné ») : le
        // PDF et le CSV ne contiennent que Beta et son contenu.
        let beta = h.id_of("Beta");
        for (kind, name) in [(ExportKind::Pdf, "beta.pdf"), (ExportKind::Csv, "beta.csv")] {
            h.app.export_to(kind, out.join(name), Some(beta));
            wait_export(&mut h);
            let written = fs::read(out.join(name)).expect("export absent");
            let has = |needle: &str| {
                written
                    .windows(needle.len())
                    .any(|w| w == needle.as_bytes())
            };
            assert!(has("inner") && has("big.bin"), "{name} : contenu de Beta");
            assert!(
                !has("Gamma.txt") && !has("alpha"),
                "{name} : rien hors de Beta"
            );
        }
        // Un seul niveau : Beta et inner, pas le contenu d'inner.
        h.app.export_listing.levels = Some(1);
        h.app
            .export_to(ExportKind::Csv, out.join("beta1.csv"), Some(beta));
        wait_export(&mut h);
        let written = fs::read_to_string(out.join("beta1.csv")).expect("export absent");
        assert!(written.contains("inner") && !written.contains("big.bin"));

        // Écran « Rapports » : la portée suit l'option « Dossier sélectionné ».
        h.app.session.as_mut().expect("session").view.selected = Some(h.id_of("big.bin"));
        assert_eq!(h.app.export_scope(), None);
        h.app.export_selection = true;
        assert_eq!(h.app.export_scope(), Some(h.id_of("inner")));

        // Réouverture de l'analyse enregistrée : ancienne taille de big.bin.
        h.app.open_snapshot_file(saved);
        h.frame(vec![]);
        assert!(h.session().loaded_from.is_some());
        assert_eq!(h.total(Some("big.bin")), 5000);
        fs::remove_dir_all(&dir).expect("nettoyage");
        fs::remove_dir_all(&out).expect("nettoyage");
    }

    /// Changement de langue à chaud : chaque écran passe en anglais sans reste de français,
    /// puis revient en français. La langue ne change que pour ce thread (`scoped`).
    #[test]
    fn switching_language_updates_every_screen() {
        use scandisk_core::lang::{Lang, scoped};
        let _fr = scoped(Lang::Fr);
        let dir = sample_dir("langue");
        let mut h = Harness::new(&dir);
        let tabs = [
            Tab::Tree,
            Tab::Types,
            Tab::Ages,
            Tab::Search,
            Tab::Duplicates,
            Tab::Migration,
            Tab::Cleanup,
            Tab::Changes,
            Tab::Reports,
        ];
        let screens = |h: &mut Harness| -> Vec<(Tab, Vec<String>)> {
            tabs.iter()
                .map(|&tab| {
                    h.app.session.as_mut().expect("session").tab = tab;
                    h.frame(vec![]);
                    (tab, h.shown_texts())
                })
                .collect()
        };
        let french = |text: &str| {
            text.chars().any(|c| "àâçéèêëîïôûùüœÀÉÈ«»".contains(c))
                || text.split(|c: char| !c.is_alphanumeric()).any(|w| {
                    [
                        "de", "des", "du", "le", "la", "les", "fichiers", "dossiers", "Taille",
                        "o", "Kio", "Mio", "Gio", "Ko", "Mo", "Go",
                    ]
                    .contains(&w)
                })
                || text
                    .as_bytes()
                    .windows(3)
                    .any(|w| w[0].is_ascii_digit() && w[1] == b',' && w[2].is_ascii_digit())
        };
        let before = screens(&mut h);
        assert!(
            before
                .iter()
                .any(|(_, texts)| texts.iter().any(|t| french(t))),
            "témoin : de l'interface en français"
        );
        h.app.info(text::GUI_EXPORT_RUNNING.get().to_string());
        h.app.set_language(LanguageChoice::En);
        assert!(
            h.app.message.is_none(),
            "bandeau de l'ancienne langue retiré"
        );
        assert_eq!(scandisk_core::lang::current(), Lang::En);
        assert_eq!(h.app.prefs.language, Some(LanguageChoice::En));
        assert!(h.app.prefs_dirty_since.is_some(), "choix enregistré");
        assert_eq!(h.session().duplicates.min_size, "1 MiB");
        for (tab, texts) in screens(&mut h) {
            let left: Vec<&String> = texts.iter().filter(|t| french(t)).collect();
            assert!(left.is_empty(), "{tab:?} : reste en français {left:?}");
            assert!(!texts.is_empty(), "{tab:?} : rien d'affiché");
        }
        h.app.session.as_mut().expect("session").duplicates.min_size = "1,000 MB".into();
        let saved = h.app.current_prefs(&h.ctx);
        assert_eq!(
            saved.duplicates_min_bytes, 1_000_000_000,
            "enregistré en octets"
        );
        h.app.set_language(LanguageChoice::Fr);
        assert_eq!(h.session().duplicates.min_size, "1 Go");
        h.app.session.as_mut().expect("session").duplicates.min_size = "1 Mio".into();
        let back = screens(&mut h);
        assert!(
            back.iter()
                .any(|(_, texts)| texts.iter().any(|t| french(t)))
        );
        fs::remove_dir_all(&dir).expect("nettoyage");
    }

    #[test]
    fn open_news_follow_a_language_switch() {
        use scandisk_core::lang::{Lang, scoped};
        let _fr = scoped(Lang::Fr);
        let dir = sample_dir("nouveautes-langue");
        let mut h = Harness::new(&dir);
        h.app.news = Some(help::all());
        h.frame(vec![]);
        let french = h.app.news.clone().expect("nouveautés");
        h.app.set_language(LanguageChoice::En);
        h.frame(vec![]);
        let english = h.app.news.clone().expect("nouveautés toujours ouvertes");
        assert_eq!(english.releases.len(), french.releases.len());
        assert_ne!(english.releases[0].items, french.releases[0].items);
        assert_eq!(english.releases, help::all().releases);
        let shown = h.shown_texts();
        assert!(
            shown.iter().any(|t| t == &english.releases[0].items[0]),
            "{shown:?}"
        );
        fs::remove_dir_all(&dir).expect("nettoyage");
    }

    #[test]
    fn an_export_error_is_written_in_the_language_shown_on_arrival() {
        use scandisk_core::lang::{Lang, scoped};
        let _fr = scoped(Lang::Fr);
        let dir = sample_dir("export-erreur");
        let mut h = Harness::new(&dir);
        let target = dir.join("absent").join("rapport.csv");
        h.app.export_to(ExportKind::Csv, target, None);
        h.app.set_language(LanguageChoice::En);
        for _ in 0..500 {
            h.frame(vec![]);
            if h.app.export_rx.is_none() {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        let message = h.app.message.as_ref().expect("message d'échec");
        assert!(message.error);
        assert!(
            message
                .text
                .starts_with(text::GUI_EXPORT_FAILED.in_lang(Lang::En)),
            "{}",
            message.text
        );
        fs::remove_dir_all(&dir).expect("nettoyage");
    }

    #[test]
    fn an_export_keeps_the_language_it_started_in() {
        use scandisk_core::lang::{Lang, scoped};
        let dir = sample_dir("export-lang");
        let out =
            std::env::temp_dir().join(format!("scandisk-ui-lang-exports-{}", std::process::id()));
        let _ = fs::remove_dir_all(&out);
        fs::create_dir_all(&out).expect("création");
        let mut h = Harness::new(&dir);
        for (lang, name, header) in [
            (Lang::En, "en.csv", "Path,Type,"),
            (Lang::Fr, "fr.csv", "Chemin;Type;"),
        ] {
            // Langue de ce thread seulement : le thread d'écriture ne la voit que si
            // l'export la lui transmet.
            let _lang = scoped(lang);
            h.app.export_to(ExportKind::Csv, out.join(name), None);
            for _ in 0..500 {
                h.frame(vec![]);
                if h.app.export_rx.is_none() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            let written = fs::read_to_string(out.join(name)).expect("export absent");
            assert!(written.starts_with(header), "{name} : {written}");
        }
        fs::remove_dir_all(&dir).expect("nettoyage");
        fs::remove_dir_all(&out).expect("nettoyage");
    }

    #[test]
    fn occupancy_bar_shows_the_biggest_items_then_the_rest_of_the_disk() {
        let sizes: Vec<u64> = (1..=10).rev().map(|n| n * 100).collect();
        let disk = DiskInfo {
            mount: PathBuf::from("/"),
            space: platform::Space {
                total: 10_000,
                free: 3_000,
            },
            whole: true,
            network: false,
        };
        let segments = bar_segments(&sizes, 6_000, Some(&disk));
        let kinds: Vec<Segment> = segments.iter().map(|&(s, _)| s).collect();
        let mut expected: Vec<Segment> = (0..BAR_ITEMS).map(Segment::Item).collect();
        expected.extend([Segment::Rest, Segment::Unscanned, Segment::Free]);
        assert_eq!(kinds, expected);
        // Huit plus gros éléments (1000 à 300), le reste de l'analyse, l'espace occupé
        // hors de l'analyse (7000 utilisés − 6000 analysés), puis l'espace libre.
        let sizes_of: Vec<u64> = segments.iter().map(|&(_, size)| size).collect();
        assert_eq!(
            sizes_of,
            [1000, 900, 800, 700, 600, 500, 400, 300, 800, 1000, 3000]
        );
        // Sans disque connu (analyse rouverte) et sans reste : les éléments seuls.
        assert_eq!(
            bar_segments(&[700, 300], 1_000, None),
            [(Segment::Item(0), 700), (Segment::Item(1), 300)]
        );
    }

    #[test]
    fn network_share_bar_shows_free_space_but_nothing_unscanned() {
        let share = DiskInfo {
            mount: PathBuf::from(r"\\serveur\Partage"),
            space: platform::Space {
                total: 10_000,
                free: 3_000,
            },
            whole: true,
            network: true,
        };
        assert_eq!(
            bar_segments(&[700, 300], 1_000, Some(&share)),
            [
                (Segment::Item(0), 700),
                (Segment::Item(1), 300),
                (Segment::Free, 3_000)
            ]
        );
    }

    #[test]
    fn saved_scans_are_listed_until_their_file_disappears() {
        let dir = sample_dir("recentes");
        let out = std::env::temp_dir().join(format!(
            "scandisk-ui-recentes-sortie-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&out);
        fs::create_dir_all(&out).expect("création");
        let mut h = Harness::new(&dir);
        let saved = out.join("client.scandisk");
        h.app.export_to(ExportKind::Snapshot, saved.clone(), None);
        for _ in 0..500 {
            h.frame(vec![]);
            if h.app.export_rx.is_none() {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(h.app.prefs.recent_scans, std::slice::from_ref(&saved));
        assert!(h.app.prefs_dirty_since.is_some(), "liste à enregistrer");
        // Fichier supprimé : l'ouverture échoue et l'analyse sort de la liste.
        fs::remove_file(&saved).expect("suppression");
        h.app.open_snapshot_file(saved);
        assert!(h.app.message.as_ref().is_some_and(|m| m.error));
        assert!(h.app.prefs.recent_scans.is_empty());
        fs::remove_dir_all(&dir).expect("nettoyage");
        fs::remove_dir_all(&out).expect("nettoyage");
    }

    #[test]
    fn every_screen_fits_beside_the_sidebar_on_a_small_screen() {
        let dir = sample_dir("ecran");
        let mut h = Harness::new(&dir);
        h.size = Vec2::new(1366.0, 768.0);
        for tab in [
            Tab::Reports,
            Tab::Types,
            Tab::Ages,
            Tab::Search,
            Tab::Duplicates,
            Tab::Migration,
            Tab::Cleanup,
            Tab::Tree,
        ] {
            h.app.session.as_mut().expect("session").tab = tab;
            h.frame(vec![]);
            h.frame(vec![]);
        }
        // Vue d'ensemble : le tableau commence à droite de la barre latérale, sous la
        // barre d'outils, la phrase de la page et la ligne de résumé, assez haut pour garder de la
        // place.
        let row = h.row_rect("Beta");
        assert!(row.left() >= sidebar::WIDTH, "{row:?}");
        assert!(row.top() > 100.0 && row.top() < 280.0, "{row:?}");
        // Sans anneau, le tableau prend toute la largeur restante.
        h.app.session.as_mut().expect("session").show_chart = false;
        h.frame(vec![]);
        h.frame(vec![]);
        assert!(h.row_rect("Beta").right() > 1300.0);
        fs::remove_dir_all(&dir).expect("nettoyage");
    }

    #[test]
    fn table_beside_the_chart_keeps_its_date_column_on_a_small_screen() {
        // Contenu de 680 points (fenêtre minimale) à 1400 ; environ 840 dans la fenêtre par
        // défaut d'un écran de 1024 × 768, barre latérale réduite.
        for (width, online) in (680..=1400)
            .step_by(10)
            .flat_map(|w| [(w as f32, false), (w as f32, true)])
        {
            let table = width - chart_width(width) - CHART_GAP;
            let widths = crate::view::column_widths(table, online);
            assert!(
                widths.iter().sum::<f32>() <= table + 0.01,
                "{width} : colonnes coupées"
            );
            if width >= 830.0 && !online {
                assert!(
                    widths[Column::Modified as usize] > 0.0,
                    "{width} : date masquée"
                );
            }
        }
    }

    #[test]
    fn chart_header_and_legend_fit_their_panel_on_a_small_screen() {
        let dir = sample_dir("anneau-etroit");
        let mut h = Harness::new(&dir);
        // Fenêtre ouverte sur un écran de 1024 × 768, disque entier analysé.
        h.size = Vec2::new(906.0, 609.0);
        h.app.session.as_mut().expect("session").disk = Some(DiskInfo {
            mount: dir.clone(),
            space: platform::Space {
                total: 100_000_000_000,
                free: 40_000_000_000,
            },
            whole: true,
            network: false,
        });
        h.frame(vec![]);
        h.frame(vec![]);
        let chart = &h.session().chart;
        let toggle = chart.free_toggle.expect("case « Tout le lecteur »");
        assert!(toggle.right() <= h.size.x, "{toggle:?}");
        assert!(chart.legend.right() <= h.size.x, "{:?}", chart.legend);
        assert!(
            chart.center.x + chart.radius <= h.size.x,
            "{:?} {}",
            chart.center,
            chart.radius
        );
        fs::remove_dir_all(&dir).expect("nettoyage");
    }

    /// À 1100 × 700, l'anneau est petit : le total s'y écrit plus petit au lieu de disparaître.
    #[cfg(unix)]
    #[test]
    fn the_total_stays_inside_a_small_ring() {
        let _fr = scandisk_core::lang::scoped(scandisk_core::lang::Lang::Fr);
        for (tag, tenths, shown) in [("a", 256, "25,6 Gio"), ("b", 6761, "676,1 Gio")] {
            let dir = sample_dir(&format!("anneau-total-{tag}"));
            // Neuf dossiers de même taille : la légende prend le plus de place possible.
            let bytes = (tenths * (1u64 << 30)).div_ceil(10);
            for index in 0..9 {
                let folder = dir.join(format!("dossier-{index}"));
                fs::create_dir_all(&folder).expect("création");
                let file = fs::File::create(folder.join("a.bin")).expect("fichier");
                file.set_len(bytes / 9).expect("taille");
            }
            let mut h = Harness::new(&dir);
            h.size = Vec2::new(1100.0, 700.0);
            h.settle();
            let total = h.text_rect(shown).expect("total");
            let chart = &h.session().chart;
            assert!((total.center().x - chart.center.x).abs() < 2.0, "{total:?}");
            assert!(total.width() < chart.radius * 1.2, "{total:?}");
            fs::remove_dir_all(&dir).expect("nettoyage");
        }
    }

    #[test]
    fn narrow_window_reduces_the_sidebar_to_icons() {
        let dir = sample_dir("barre-reduite");
        let mut h = Harness::new(&dir);
        // Fenêtre ouverte sur un écran de 1024 × 768 (voir `window`).
        h.size = Vec2::new(906.0, 609.0);
        h.frame(vec![]);
        h.frame(vec![]);
        let row = h.row_rect("Beta");
        assert!(
            row.left() >= sidebar::COMPACT_WIDTH && row.left() < sidebar::WIDTH,
            "{row:?}"
        );
        // Les écrans restent accessibles : l'icône « Types » ouvre l'écran des types.
        let (tab, rect) = h.app.screen_rects[1];
        assert_eq!(tab, Tab::Types);
        assert!(rect.right() <= sidebar::COMPACT_WIDTH, "{rect:?}");
        h.click(rect.center(), PointerButton::Primary);
        assert_eq!(h.session().tab, Tab::Types);
        // Fenêtre plus large : barre complète.
        h.size = Vec2::new(1366.0, 768.0);
        h.app.session.as_mut().expect("session").tab = Tab::Tree;
        h.frame(vec![]);
        h.frame(vec![]);
        assert!(h.row_rect("Beta").left() >= sidebar::WIDTH);
        fs::remove_dir_all(&dir).expect("nettoyage");
    }

    /// Le choix fait au bouton passe avant la largeur de la fenêtre, et il est enregistré.
    #[test]
    fn sidebar_names_follow_the_choice_made_with_its_button() {
        let _fr = scandisk_core::lang::scoped(scandisk_core::lang::Lang::Fr);
        assert_eq!(sidebar::width(1060.0, None), sidebar::WIDTH);
        assert_eq!(sidebar::width(1059.0, None), sidebar::COMPACT_WIDTH);
        let dir = sample_dir("barre-choix");
        let mut h = Harness::new(&dir);
        h.size = Vec2::new(1100.0, 700.0);
        h.frame(vec![]);
        assert!(h.text_center("Âge des fichiers").is_some());
        h.click(Pos2::new(178.0, 35.0), PointerButton::Primary);
        assert_eq!(h.app.prefs.sidebar_names, Some(false));
        assert!(h.text_center("Âge des fichiers").is_none());
        h.click(Pos2::new(32.0, 74.0), PointerButton::Primary);
        assert_eq!(h.app.prefs.sidebar_names, Some(true));
        h.size = Vec2::new(900.0, 570.0);
        h.frame(vec![]);
        assert!(h.text_center("Âge des fichiers").is_some());
        fs::remove_dir_all(&dir).expect("nettoyage");
    }

    /// Plus petite fenêtre au zoom 125 % : la barre s'ouvre par-dessus le contenu, avec les
    /// noms et l'actualisation des lecteurs, sans changer le choix enregistré.
    #[test]
    fn the_sidebar_opens_above_a_very_narrow_window() {
        let _fr = scandisk_core::lang::scoped(scandisk_core::lang::Lang::Fr);
        let dir = sample_dir("barre-dessus");
        let mut h = Harness::new(&dir);
        h.size = Vec2::new(608.0, 336.0);
        h.app.prefs.sidebar_names = Some(true);
        for _ in 0..3 {
            h.frame(vec![]);
        }
        let row = h.row_rect("Beta");
        let selected = h.session().view.selected;
        let shown = |h: &mut Harness| h.text_center("Âge des fichiers").is_some();
        assert!(!shown(&mut h));
        let open = Pos2::new(32.0, 74.0);
        h.click(open, PointerButton::Primary);
        assert!(shown(&mut h));
        assert_eq!(h.row_rect("Beta"), row, "le contenu ne bouge pas");
        assert_eq!(h.cut_texts(), Vec::<String>::new());
        // Le clavier la suit : Tab passe de son bouton à « Analyser un dossier… ».
        let focused = |h: &Harness| {
            let id = h.ctx.memory(egui::Memory::focused).expect("clavier");
            h.ctx.read_response(id).expect("élément").rect
        };
        h.key(Key::Tab);
        let pick = h.text_rect("Analyser un dossier…").expect("bouton");
        assert!(focused(&h).contains_rect(pick), "{:?}", focused(&h));
        h.key(Key::Escape);
        assert!(!shown(&mut h));
        assert!(focused(&h).contains(open), "{:?}", focused(&h));
        h.click(open, PointerButton::Primary);
        h.click(
            row.right_center() - Vec2::new(20.0, 0.0),
            PointerButton::Primary,
        );
        assert!(!shown(&mut h), "clic ailleurs");
        assert_eq!(h.session().view.selected, selected, "la ligne dessous");
        h.click(open, PointerButton::Primary);
        let types = h.app.screen_rects[1].1;
        h.click(types.center(), PointerButton::Primary);
        assert_eq!(h.session().tab, Tab::Types);
        assert!(!shown(&mut h), "écran choisi");

        // Ctrl + F referme la barre : le champ de recherche n'est pas derrière le voile.
        h.click(open, PointerButton::Primary);
        assert!(shown(&mut h));
        h.key_with(Key::F, Modifiers::COMMAND);
        assert!(!shown(&mut h), "Ctrl + F");
        assert_eq!(h.session().tab, Tab::Search);
        assert!(h.ctx.text_edit_focused(), "champ de recherche");

        // « Actualiser » les lecteurs, au clavier : après les écrans, en défilant.
        h.click(open, PointerButton::Primary);
        h.app.volumes_rx = None;
        h.app.volumes = Some(Vec::new());
        let (mut reached, mut seen) = (false, Vec::new());
        for _ in 0..20 {
            h.key(Key::Tab);
            for _ in 0..10 {
                h.frame(vec![]);
            }
            let button = focused(&h);
            let title = h.text_center("Lecteurs");
            reached = title.is_some_and(|at| button.y_range().contains(at.y));
            seen.push(button);
            if reached {
                assert!(button.right() <= sidebar::WIDTH, "{button:?}");
                assert!(button.bottom() <= h.size.y, "{button:?}");
                break;
            }
        }
        assert!(reached, "bouton des lecteurs : {seen:?}");
        assert!(h.app.volumes_rx.is_none(), "pas encore demandé");
        h.key(Key::Enter);
        let refreshed = h.app.volumes_rx.is_some() || h.app.volumes != Some(Vec::new());
        assert!(refreshed, "lecteurs actualisés");
        assert_eq!(h.app.prefs.sidebar_names, Some(true));
        fs::remove_dir_all(&dir).expect("nettoyage");
    }

    /// Carte des tailles agrandie au maximum : « Tout le lecteur » reste dans le graphique et
    /// répond au clic.
    #[test]
    fn the_whole_drive_box_answers_above_a_large_size_map() {
        let dir = sample_dir("lecteur-carte");
        let mut h = Harness::new(&dir);
        for size in [[900.0, 420.0], [1100.0, 700.0], [760.0, 420.0]] {
            h.size = size.into();
            let session = h.app.session.as_mut().expect("session");
            session.disk = Some(DiskInfo {
                mount: dir.clone(),
                space: platform::Space {
                    total: 1_000_000,
                    free: 400_000,
                },
                whole: true,
                network: false,
            });
            session.show_treemap = true;
            session.treemap_ratio = 0.85;
            session.chart.show_free = true;
            for _ in 0..3 {
                h.frame(vec![]);
            }
            let chart = &h.session().chart;
            let toggle = chart.free_toggle.expect("case « Tout le lecteur »");
            let ring = Rect::from_center_size(chart.center, Vec2::splat(2.0 * chart.radius));
            assert!(!ring.intersects(toggle), "{size:?} {ring:?} {toggle:?}");
            h.click(toggle.center(), PointerButton::Primary);
            assert!(!h.session().chart.show_free, "{size:?} {toggle:?}");
            let bottom = Pos2::new(toggle.left() + 8.0, toggle.bottom() - 1.0);
            h.click(bottom, PointerButton::Primary);
            assert!(h.session().chart.show_free, "{size:?} {toggle:?}");
        }
        fs::remove_dir_all(&dir).expect("nettoyage");
    }

    fn wheel(h: &mut Harness, pos: Pos2) {
        h.frame(vec![
            Event::PointerMoved(pos),
            Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: Vec2::new(0.0, -60.0),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Unknown,
                modifiers: Modifiers::NONE,
            },
        ]);
        // egui étale le défilement sur plusieurs images.
        for _ in 0..10 {
            h.frame(vec![]);
        }
    }

    /// Fenêtre basse et six catégories : la dernière s'atteint en défilant, et se choisit.
    #[test]
    fn the_last_cleanup_category_is_reached_in_a_low_window() {
        // Sous Windows, un bouton de plus prend de la hauteur : 400 points le remplacent ici.
        for height in [420.0, 400.0, 340.0] {
            reach_the_last_cleanup_category(Vec2::new(900.0, height));
        }
    }

    fn reach_the_last_cleanup_category(size: Vec2) {
        use scandisk_core::cleanup::{Category, Found};
        let dir = sample_dir("nettoyage-bas");
        let mut h = Harness::new(&dir);
        h.size = size;
        let items = vec![h.id_of("Gamma.txt")];
        let session = h.app.session.as_mut().expect("session");
        session.tab = Tab::Cleanup;
        let categories = [
            Category::WindowsOld,
            Category::BrowserCache,
            Category::RecycleBin,
            Category::Temp,
            Category::WindowsUpdate,
            Category::TeamsCache,
        ];
        let found = categories.map(|category| Found {
            category,
            items: items.clone(),
            allocated: 4096,
            files: 1,
        });
        session.cleanup.found = Some(found.to_vec());
        for _ in 0..3 {
            h.frame(vec![]);
        }
        // Dans la fenêtre la plus basse, la première catégorie est sous le bord de la page.
        let mut over = h.session().cleanup.rows[0].1.center();
        over.y = over.y.min(size.y - 80.0);
        for _ in 0..20 {
            wheel(&mut h, over);
        }
        let (last, rect) = *h.session().cleanup.rows.last().expect("catégories");
        assert_eq!(last, Category::TeamsCache);
        h.click(rect.center(), PointerButton::Primary);
        assert_eq!(h.session().cleanup.selected, Some(last), "{rect:?}");
        // Au clavier, sans molette : dans les deux sens, la catégorie atteinte est à l'écran.
        let session = h.app.session.as_mut().expect("session");
        session.cleanup.selected = None;
        h.ctx.memory_mut(egui::Memory::stop_text_input);
        let row = |h: &Harness, index: usize| h.session().cleanup.rows[index].1;
        h.tab_to("la première catégorie", |h| row(h, 0));
        assert!(row(&h, 5).bottom() > h.size.y - 60.0, "{:?}", row(&h, 5));
        h.tab_to("la dernière catégorie", |h| row(h, 5));
        h.key(Key::Enter);
        assert_eq!(h.session().cleanup.selected, Some(last));
        assert!(row(&h, 0).top() < row(&h, 5).top() - 200.0);
        for _ in 0..5 {
            h.key_with(Key::Tab, Modifiers::SHIFT);
        }
        h.settle();
        let (first, reached) = (row(&h, 0), h.focused());
        assert_eq!(reached.rect, first);
        assert!(
            reached.interact_rect.contains_rect(first.shrink(1.0)),
            "{first:?}"
        );
        fs::remove_dir_all(&dir).expect("nettoyage");
    }

    /// Migration au clavier seul, dans une fenêtre basse : le bouton des autres éléments, la
    /// première case ajoutée puis un problème de copie sont amenés à l'écran.
    #[test]
    fn the_migration_page_follows_the_keyboard() {
        let _fr = scandisk_core::lang::scoped(scandisk_core::lang::Lang::Fr);
        let dir = sample_dir("migration-clavier");
        // Second problème, à côté du dossier illisible : un nom refusé par OneDrive.
        fs::write(dir.join("alpha/~$note.docx"), b"x").expect("écriture");
        for index in 0..27 {
            fs::create_dir_all(dir.join(format!("dossier-{index}"))).expect("création");
        }
        let mut h = Harness::new(&dir);
        h.size = Vec2::new(900.0, 420.0);
        let private = h.id_of("dossier-3");
        let session = h.app.session.as_mut().expect("session");
        session.lock().mark_unreadable(private);
        session.tree_changed();
        session.tab = Tab::Migration;
        h.settle();
        // Une petite fenêtre montre cinq éléments.
        assert_eq!(h.session().migration.pick_rects.len(), 5);
        let whole = h.migration_total();
        let none = h.text_center(text::GUI_ESTIMATE_NONE.get()).expect("Aucun");
        h.click(none, PointerButton::Primary);
        let nothing = h.migration_total();
        assert_ne!(nothing, whole);
        h.tab_to("la cinquième case", |h| {
            h.session().migration.pick_rects[4].1
        });
        h.key(Key::Tab);
        h.settle();
        let more = h
            .text_rect("Afficher les 25 autres éléments")
            .expect("bouton");
        assert!(h.focused().rect.contains_rect(more), "{more:?}");
        assert!(more.bottom() < h.size.y - 60.0, "{more:?}");
        h.key(Key::Enter);
        h.settle();
        // Les cases repliées suivaient « Aucun » ; la première a le clavier.
        assert_eq!(h.migration_total(), nothing);
        assert_eq!(h.session().migration.pick_rects.len(), 30);
        let added = h.session().migration.pick_rects[5].1;
        assert_eq!(h.focused().rect, added);
        h.key(Key::Space);
        assert_ne!(h.migration_total(), nothing);
        h.key(Key::Space);
        assert_eq!(h.migration_total(), nothing);
        // Plus rien de coché : les problèmes se montrent à la demande.
        assert!(h.session().migration.issue_rects.is_empty());
        let mut presses = 0;
        loop {
            h.key(Key::Tab);
            h.settle();
            let all = h.text_rect("Voir tous les problèmes (2)");
            if all.is_some_and(|all| h.focused().rect.contains_rect(all)) {
                break;
            }
            presses += 1;
            assert!(presses < 80, "bouton jamais atteint");
        }
        h.key(Key::Enter);
        h.settle();
        assert_eq!(h.session().migration.issue_rects.len(), 2);
        h.tab_to("un problème de copie", |h| {
            h.session().migration.issue_rects[1].1
        });
        h.key(Key::Enter);
        let (issue, rect) = h.session().migration.issue_rects[1];
        assert_eq!(h.session().migration.selected, Some(issue), "{rect:?}");
        fs::remove_dir_all(&dir).expect("nettoyage");
    }

    /// Migration dans une petite fenêtre : les cinq plus gros éléments, les autres d'un clic, et la
    /// page défile jusqu'aux problèmes de copie.
    #[test]
    fn the_migration_page_scrolls_down_to_the_copy_problems() {
        let _fr = scandisk_core::lang::scoped(scandisk_core::lang::Lang::Fr);
        let dir = sample_dir("migration-page");
        // Second problème, à côté du dossier illisible : un nom refusé par OneDrive.
        fs::write(dir.join("alpha/~$note.docx"), b"x").expect("écriture");
        for index in 0..27 {
            fs::create_dir_all(dir.join(format!("dossier-{index}"))).expect("création");
        }
        let mut h = Harness::new(&dir);
        h.size = Vec2::new(900.0, 420.0);
        let private = h.id_of("dossier-3");
        let session = h.app.session.as_mut().expect("session");
        session.lock().mark_unreadable(private);
        session.tree_changed();
        session.tab = Tab::Migration;
        for _ in 0..3 {
            h.frame(vec![]);
        }
        assert_eq!(h.session().migration.pick_rects.len(), 5);
        let over = h.session().migration.pick_rects[0].1.center();
        let more = "Afficher les 25 autres éléments";
        let mut button = None;
        for _ in 0..20 {
            button = h.text_center(more).filter(|at| at.y < h.size.y - 60.0);
            if button.is_some() {
                break;
            }
            wheel(&mut h, over);
        }
        h.click(button.expect("bouton"), PointerButton::Primary);
        assert_eq!(h.session().migration.pick_rects.len(), 30);
        for _ in 0..60 {
            let row = h.session().migration.issue_rects[1].1;
            if row.bottom() < h.size.y - 60.0 {
                break;
            }
            wheel(&mut h, over);
        }
        let (issue, rect) = h.session().migration.issue_rects[1];
        h.click(rect.center(), PointerButton::Primary);
        assert_eq!(h.session().migration.selected, Some(issue), "{rect:?}");
        assert_eq!(h.cut_texts(), Vec::<String>::new());
        fs::remove_dir_all(&dir).expect("nettoyage");
    }

    /// Accueil sous Linux : le dossier personnel d'abord, son bouton a le clavier, et « / »
    /// s'appelle « Tout le système », avec son chemin dessous.
    #[test]
    fn home_offers_the_partage_first() {
        let _fr = scandisk_core::lang::scoped(scandisk_core::lang::Lang::Fr);
        let dir = sample_dir("accueil");
        let mut h = Harness::new(&dir);
        h.app.session = None;
        h.app.volumes_rx = None;
        h.app.volumes = Some(vec![Volume {
            mount_point: PathBuf::from("/"),
            label: "/dev/nvme0n1p2".into(),
            fs_type: "btrfs".into(),
            kind: VolumeKind::Fixed,
            space: Some(platform::Space {
                total: 1000,
                free: 400,
            }),
        }]);
        h.app.personal = Some(dir.clone());
        h.size = Vec2::new(900.0, 570.0);
        h.frame(vec![]);
        let texts = h.shown_texts();
        for expected in [
            "Dossier personnel",
            "Analyser",
            "Choisir un dossier…",
            "Ouvrir une analyse…",
            "Tout le système",
            "/ · Disque · /dev/nvme0n1p2 · btrfs",
            "Actualiser",
        ] {
            assert!(
                texts.iter().any(|t| t == expected),
                "{expected} : {texts:?}"
            );
        }
        h.key(Key::Enter);
        h.wait_idle();
        assert_eq!(h.session().lock().root_path(), dir);
        // Sans dossier personnel, « Choisir un dossier… » reste.
        h.app.session = None;
        h.app.personal = None;
        let texts = h.shown_texts();
        assert!(!texts.iter().any(|t| t == "Dossier personnel"));
        assert!(texts.iter().any(|t| t == "Choisir un dossier…"));
        fs::remove_dir_all(&dir).expect("nettoyage");
    }

    /// Un dossier illisible n'a pas l'air vide : « — », « total partiel », et une liste qui y mène.
    #[test]
    fn unreadable_folders_are_told_apart_from_empty_ones() {
        let _fr = scandisk_core::lang::scoped(scandisk_core::lang::Lang::Fr);
        let dir = sample_dir("illisible");
        fs::create_dir_all(dir.join("Beta/inner/prive")).expect("création");
        fs::create_dir_all(dir.join("vide")).expect("création");
        let mut h = Harness::new(&dir);
        h.size = Vec2::new(1100.0, 700.0);
        let texts = h.shown_texts();
        assert!(!texts.iter().any(|t| t == "total partiel" || t == "—"));
        assert!(texts.iter().any(|t| t == "0 o"), "dossier vide");
        let private = h.id_of("prive");
        let session = h.app.session.as_mut().expect("session");
        session.lock().mark_unreadable(private);
        session.tree_changed();
        h.frame(vec![]);
        // Dans une fenêtre étroite, le résumé passe à la ligne sans rien recouvrir.
        for width in [507.0, 600.0, 700.0, 760.0, 900.0, 1100.0] {
            h.size.x = width;
            h.frame(vec![]);
            let counts = {
                let tree = h.session().lock();
                format!(
                    "{} fichiers · {} dossiers",
                    tree.root().files,
                    tree.root().dirs
                )
            };
            let counts = h.text_rect(&counts).expect("nombres");
            let partial = h.text_rect("total partiel").expect("total partiel");
            let pill = h.session().errors_rect;
            assert!(
                !partial.intersects(counts),
                "{width} : {partial:?} {counts:?}"
            );
            assert!(!pill.intersects(counts), "{width} : {pill:?} {counts:?}");
            assert!(pill.right() <= width, "{width} : {pill:?}");
        }
        let pill = h.session().errors_rect;
        h.click(pill.center(), PointerButton::Primary);
        let path = dir.join("Beta").join("inner").join("prive");
        let path = path.to_string_lossy().into_owned();
        assert_eq!(h.session().unread.as_deref(), Some(&[private][..]));
        let show = h.text_center("Montrer dans la liste").expect("liste");
        // Échap ferme la liste.
        h.key(Key::Escape);
        assert!(h.text_center("Montrer dans la liste").is_none());
        h.click(pill.center(), PointerButton::Primary);
        // Ouverte à la souris, la liste reçoit Tab : bouton de fermeture, puis premier élément.
        h.key(Key::Tab);
        h.key(Key::Tab);
        let focused = h
            .ctx
            .memory(egui::Memory::focused)
            .expect("élément atteint");
        let row = h.ctx.read_response(focused).expect("ligne").rect;
        assert!(
            row.top() > pill.bottom() && row.bottom() < show.y,
            "{row:?}"
        );
        h.click(show, PointerButton::Primary);
        assert_eq!(h.session().view.selected, Some(private));
        let texts = h.shown_texts();
        assert!(texts.iter().any(|t| t == "—"), "{texts:?}");
        assert!(texts.iter().any(|t| t == "Sélection"));
        // Le chemin copié est entier, même coupé à l'écran.
        let ctx = egui::Context::default();
        h.app.handle_action(&ctx, ViewAction::CopyPath(private));
        let copied = h.app.message.as_ref().map(|m| m.text.clone());
        assert!(copied.is_some_and(|text| text.ends_with(&path)));
        // Dans une liste de fichiers aussi, sa taille n'est pas zéro.
        h.app.session.as_mut().expect("session").tab = Tab::Migration;
        h.size.y = 1000.0;
        h.frame(vec![]);
        let texts = h.shown_texts();
        let listed = PathBuf::from("Beta").join("inner").join("prive");
        let listed = listed.to_string_lossy();
        assert!(texts.iter().any(|t| *t == listed), "{texts:?}");
        assert!(texts.iter().any(|t| t == "—"), "{texts:?}");
        fs::remove_dir_all(&dir).expect("nettoyage");
    }

    /// Flèches pour l'arbre seulement quand il a le clavier : ni derrière une fenêtre, ni
    /// pendant la saisie. Ctrl + F ouvre la recherche, Maj + F10 le menu.
    #[test]
    fn the_keyboard_goes_to_one_place_at_a_time() {
        let _fr = scandisk_core::lang::scoped(scandisk_core::lang::Lang::Fr);
        let dir = sample_dir("clavier");
        let mut h = Harness::new(&dir);
        h.key(Key::ArrowDown);
        let beta = Some(h.id_of("Beta"));
        assert_eq!(h.session().view.selected, beta);
        // Nouveautés ouvertes : rien ne bouge derrière.
        h.app.news = Some(help::all());
        h.frame(vec![]);
        for key in [Key::ArrowDown, Key::ArrowDown, Key::ArrowRight, Key::Enter] {
            h.key(key);
        }
        assert_eq!(h.session().view.selected, beta);
        assert_eq!(h.visible_names(), ["Beta", "Gamma.txt", "alpha"]);
        let (_, types) = h.app.screen_rects[1];
        h.click(types.center(), PointerButton::Primary);
        assert_eq!(h.session().tab, Tab::Tree, "clic derrière les nouveautés");
        h.key(Key::Escape);
        assert!(h.app.news.is_none(), "Échap ferme les nouveautés");
        h.frame(vec![]);
        let press = |key, modifiers| Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        };
        h.frame(vec![press(Key::F10, Modifiers::SHIFT)]);
        h.frame(vec![]);
        assert!(h.text_center("Copier le chemin").is_some(), "Maj + F10");
        h.key(Key::ArrowDown);
        assert_eq!(h.session().view.selected, beta, "menu ouvert");
        h.key(Key::Escape);
        assert!(h.text_center("Copier le chemin").is_none());
        h.key(Key::ArrowDown);
        assert_eq!(h.session().view.selected, Some(h.id_of("Gamma.txt")));
        h.key(Key::Menu);
        assert!(h.text_center("Copier le chemin").is_some(), "touche Menu");
        h.key(Key::Escape);
        // Tab quitte l'arbre : les flèches ne changent plus sa sélection.
        let chosen = h.session().view.selected;
        h.key(Key::Tab);
        h.key(Key::ArrowUp);
        assert_eq!(h.session().view.selected, chosen);
        h.frame(vec![press(Key::F, Modifiers::COMMAND)]);
        h.frame(vec![]);
        assert_eq!(h.session().tab, Tab::Search);
        h.frame(vec![Event::Text("big".into())]);
        h.key(Key::ArrowDown);
        assert_eq!(h.session().search.pattern, "big");
        assert_eq!(h.session().view.selected, chosen);
        fs::remove_dir_all(&dir).expect("nettoyage");
    }

    /// 900 × 570, dans les deux langues : aucun texte coupé, et les noms longs gardent leur fin.
    #[test]
    fn nothing_is_cut_in_a_small_window() {
        let dir = sample_dir("petite-fenetre");
        // Une taille à trois chiffres et une décimale, la plus courante ; rien n'est écrit.
        let big = fs::File::create(dir.join("sauvegarde.iso")).expect("création");
        big.set_len(1_019_000_000).expect("taille");
        drop(big);
        let album = dir.join("Album de famille");
        fs::create_dir_all(&album).expect("création");
        let name = "Album de famille version définitive des vacances d'été 42.jpg";
        fs::write(album.join(name), vec![1u8; 9000]).expect("écriture");
        fs::write(dir.join(name), vec![1u8; 9000]).expect("écriture");
        for language in scandisk_core::lang::Lang::ALL {
            let _lang = scandisk_core::lang::scoped(language);
            let mut h = Harness::new(&dir);
            h.size = Vec2::new(900.0, 570.0);
            h.app.session.as_mut().expect("session").show_treemap = true;
            let long = {
                let tree = h.session().lock();
                let ids = tree.descendants(NodeId::ROOT);
                ids.into_iter()
                    .find(|&id| tree.get(id).name() == name)
                    .expect("photo")
            };
            h.app.session.as_mut().expect("session").view.selected = Some(long);
            for tab in [
                Tab::Tree,
                Tab::Types,
                Tab::Ages,
                Tab::Search,
                Tab::Duplicates,
                Tab::Migration,
                Tab::Cleanup,
                Tab::Reports,
            ] {
                h.app.session.as_mut().expect("session").tab = tab;
                for _ in 0..4 {
                    h.frame(vec![]);
                }
                assert_eq!(h.cut_texts(), Vec::<String>::new(), "{language:?} {tab:?}");
            }
            h.app.session.as_mut().expect("session").tab = Tab::Tree;
            // Barre latérale dépliée, jusqu'à la plus petite fenêtre.
            h.app.prefs.sidebar_names = Some(true);
            for width in [900.0, 760.0] {
                h.size = Vec2::new(width, 570.0);
                for _ in 0..4 {
                    h.frame(vec![]);
                }
                assert_eq!(h.cut_texts(), Vec::<String>::new(), "{language:?} {width}");
            }
            let texts = h.shown_texts();
            assert!(
                texts
                    .iter()
                    .any(|t| t.contains('…') && t.ends_with("42.jpg")),
                "{texts:?}"
            );
        }
        fs::remove_dir_all(&dir).expect("nettoyage");
    }

    /// Carte des tailles : le fil d'Ariane d'un dossier au chemin très long tient dans la fenêtre,
    /// à la racine comme dans un sous-dossier.
    #[test]
    fn the_size_map_path_stays_in_the_window() {
        let dir = sample_dir(&"un-dossier-au-nom-interminable-".repeat(4));
        let mut h = Harness::new(&dir);
        h.app.prefs.sidebar_names = Some(true);
        let inner = h.id_of("inner");
        h.app.session.as_mut().expect("session").show_treemap = true;
        for width in [1100.0, 900.0, 760.0] {
            h.size = Vec2::new(width, 700.0);
            for folder in [NodeId::ROOT, inner] {
                h.app.session.as_mut().expect("session").treemap.root = folder;
                h.settle();
                assert_eq!(h.cut_texts(), Vec::<String>::new(), "{width}");
                let crumbs = &h.session().treemap.crumb_rects;
                assert_eq!(crumbs.len(), if folder == inner { 3 } else { 1 });
                let last = crumbs.last().expect("dossier affiché").1;
                assert!(last.right() <= width, "{width} : {last:?}");
            }
        }
        fs::remove_dir_all(&dir).expect("nettoyage");
    }

    /// Plus petite fenêtre, barre latérale dépliée, graphique affiché : « % » est là, avec sa
    /// valeur, et un clic sur son en-tête trie.
    #[test]
    fn the_percentage_and_its_sort_stay_in_the_smallest_window() {
        let _fr = scandisk_core::lang::scoped(scandisk_core::lang::Lang::Fr);
        let dir = sample_dir("pourcentage");
        let mut h = Harness::new(&dir);
        h.size = Vec2::new(760.0, 420.0);
        h.app.prefs.sidebar_names = Some(true);
        for _ in 0..4 {
            h.frame(vec![]);
        }
        let table_right = h.row_rect("Beta").right();
        let header = |h: &Harness, column| {
            let headers = &h.session().view.header_rects;
            let found = headers.iter().find(|(shown, _)| *shown == column);
            found.expect("en-tête").1
        };
        let percent = header(&h, Column::Percent);
        assert!(percent.right() <= table_right + 0.01, "{percent:?}");
        assert!(h.shown_texts().iter().any(|t| t == "100,0 %"));
        let size = header(&h, Column::Size);
        h.click(size.center(), PointerButton::Primary);
        h.frame(vec![]);
        assert_eq!(h.session().view.sort, Column::Size);
        h.click(percent.center(), PointerButton::Primary);
        h.frame(vec![]);
        assert_eq!(h.session().view.sort, Column::Percent);
        assert_eq!(h.cut_texts(), Vec::<String>::new());
        fs::remove_dir_all(&dir).expect("nettoyage");
    }

    /// Plus petite fenêtre à 150 % : le graphique demandé est sous le tableau, atteint en
    /// défilant, et le tableau garde ses colonnes.
    #[test]
    fn the_chart_stays_reachable_in_the_smallest_window_at_150_percent() {
        let dir = sample_dir("graphique-dessous");
        for names in [false, true] {
            let mut h = Harness::new(&dir);
            h.size = Vec2::new(760.0, 420.0) / 1.5;
            h.app.prefs.sidebar_names = Some(names);
            assert!(h.session().show_chart);
            for _ in 0..4 {
                h.frame(vec![]);
            }
            let screen = Rect::from_min_size(Pos2::ZERO, h.size);
            let row = h.row_rect("Beta");
            let below = h.session().chart.center;
            assert!(
                below.y > row.bottom(),
                "graphique sous le tableau : {below:?}"
            );
            let wheel = |h: &mut Harness| {
                let pos = Pos2::new(h.size.x / 2.0, h.size.y - 80.0);
                h.frame(vec![
                    Event::PointerMoved(pos),
                    Event::MouseWheel {
                        unit: egui::MouseWheelUnit::Point,
                        delta: Vec2::new(0.0, -100.0),
                        phase: egui::TouchPhase::Move,
                        source: egui::MouseWheelSource::Unknown,
                        modifiers: Modifiers::NONE,
                    },
                ]);
            };
            for map in [false, true] {
                h.app.session.as_mut().expect("session").show_treemap = map;
                let (mut ring, mut legend, mut tile) = (false, false, false);
                for _ in 0..40 {
                    wheel(&mut h);
                    let (beta, session) = (h.id_of("Beta"), h.session());
                    ring |= screen.contains(session.chart.center);
                    legend |= screen.contains(session.chart.legend.center());
                    let rect = session.treemap.tile_rect(beta);
                    tile |= map && rect.is_some_and(|r| screen.contains(r.center()));
                }
                assert!(ring && legend, "{:?}", h.session().chart.center);
                assert_eq!(tile, map, "carte des tailles");
            }
        }
        fs::remove_dir_all(&dir).expect("nettoyage");
    }

    /// Dossier profond dans une colonne étroite : le triangle répond encore, et le nom ne
    /// déborde pas sur la taille.
    #[test]
    fn a_deep_folder_keeps_its_arrow_in_a_narrow_column() {
        let dir = sample_dir("profond");
        let mut deep = dir.join("Beta");
        for level in 0..12 {
            deep.push(format!("niveau-{level}"));
        }
        fs::create_dir_all(&deep).expect("création");
        fs::write(deep.join("fin.bin"), [1u8; 5000]).expect("écriture");
        let mut h = Harness::new(&dir);
        h.size = Vec2::new(760.0, 700.0);
        h.app.prefs.sidebar_names = Some(true);
        let folder = h.id_of("niveau-11");
        let file = h.id_of("fin.bin");
        {
            let session = h.app.session.as_mut().expect("session");
            let tree = Arc::clone(&session.tree);
            session.view.focus(&tree.lock().expect("arbre"), file);
        }
        for _ in 0..4 {
            h.frame(vec![]);
        }
        assert_eq!(h.cut_texts(), Vec::<String>::new());
        let expanded = |h: &Harness| {
            let rows = h.session().view.rows();
            rows.iter()
                .find(|row| row.id == folder)
                .expect("ligne")
                .expanded
        };
        assert!(expanded(&h));
        let name_right = h.session().view.header_rects[0].1.right();
        let row = h.row_rect("niveau-11");
        // Le triangle est dans la colonne du nom : un clic y replie le dossier.
        let arrows = &h.session().view.arrows;
        let arrow = arrows
            .iter()
            .find(|(id, _)| *id == folder)
            .expect("triangle")
            .1;
        assert!(
            arrow + crate::view::INDENT < name_right,
            "{arrow} {name_right}"
        );
        h.click(
            Pos2::new(arrow + 5.0, row.center().y),
            PointerButton::Primary,
        );
        h.frame(vec![]);
        assert!(!expanded(&h));
        fs::remove_dir_all(&dir).expect("nettoyage");
    }

    /// Après la réanalyse d'une partie, l'écran, l'aperçu et l'export comptent les mêmes
    /// éléments non lus.
    #[test]
    fn unread_items_are_the_same_on_screen_and_in_reports_after_a_rescan() {
        let dir = sample_dir("non-lus-reanalyse");
        let out = std::env::temp_dir().join(format!("scandisk-ui-non-lus-{}", std::process::id()));
        let _ = fs::remove_dir_all(&out);
        fs::create_dir_all(&out).expect("création");
        let mut h = Harness::new(&dir);
        let raw = |h: &Harness| h.session().summary.as_ref().map(|s| s.progress.errors);
        assert_eq!(raw(&h), Some(0));
        let inner = h.id_of("inner");
        {
            let session = h.app.session.as_mut().expect("session");
            session.lock().mark_unreadable(inner);
            session.tree_changed();
        }
        h.frame(vec![]);
        assert_eq!(h.session().unread.as_deref().map(<[_]>::len), Some(1));
        h.app.session.as_mut().expect("session").tab = Tab::Reports;
        h.frame(vec![]);
        h.frame(vec![]);
        let preview = h.session().report_preview.as_ref().expect("aperçu");
        assert_eq!(preview.errors, 1);
        assert_eq!(raw(&h), Some(0), "compteur de l'analyse entière inchangé");
        let json = out.join("rapport.json");
        h.app.export_to(ExportKind::Json, json.clone(), None);
        for _ in 0..500 {
            h.frame(vec![]);
            if h.app.export_rx.is_none() {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        let written = fs::read_to_string(&json).expect("rapport");
        let written: String = written.split_whitespace().collect();
        assert!(written.contains("\"errors\":1"), "{written}");
        fs::remove_dir_all(&dir).expect("nettoyage");
        fs::remove_dir_all(&out).expect("nettoyage");
    }

    #[test]
    fn a_missing_folder_is_said_in_one_sentence() {
        let _fr = scandisk_core::lang::scoped(scandisk_core::lang::Lang::Fr);
        let dir = sample_dir("absent");
        let mut h = Harness::new(&dir);
        h.app.session = None;
        let missing = dir.join("absent");
        h.app.start_scan(&missing);
        let texts = h.shown_texts();
        assert!(
            texts.iter().any(|t| t == "Dossier introuvable."),
            "{texts:?}"
        );
        assert!(!texts.iter().any(|t| t.contains("os error")), "{texts:?}");
        let failure = h.app.message.as_ref().and_then(|m| m.failure.clone());
        let (path, detail) = failure.expect("détail");
        assert_eq!(path, missing);
        assert!(detail.contains("os error 2"), "{detail}");
        h.app.start_scan(&dir.join("Gamma.txt"));
        assert!(h.text_center("Ce n'est pas un dossier.").is_some());
        let root = |code| ScanError::Root {
            path: dir.clone(),
            source: std::io::Error::from_raw_os_error(code),
        };
        let unplugged = if cfg!(windows) { 21 } else { 5 };
        assert_eq!(
            scan_problem(&root(unplugged)).get(),
            text::GUI_FAIL_DRIVE.get()
        );
        let denied = if cfg!(windows) { 5 } else { 13 };
        assert_eq!(
            scan_problem(&root(denied)).get(),
            text::GUI_FAIL_DENIED.get()
        );
        fs::remove_dir_all(&dir).expect("nettoyage");
    }

    /// Petite fenêtre et fort zoom : le message d'une analyse impossible et l'annonce d'une
    /// version passent leurs boutons dessous, sans rien couper ni recouvrir.
    #[test]
    fn banners_stay_readable_in_a_very_narrow_window() {
        let dir = sample_dir("bandeaux");
        for language in scandisk_core::lang::Lang::ALL {
            let _lang = scandisk_core::lang::scoped(language);
            let mut h = Harness::new(&dir);
            h.app.session = None;
            h.app.updates = Updates::announcing("0.7.0");
            h.app.message = Some(Message {
                text: text::GUI_FAIL_DRIVE.get().to_owned(),
                error: true,
                failure: Some((PathBuf::from("\\\\localhost\\absent"), "détail".into())),
            });
            for width in [507.0, 604.0, 700.0, 760.0, 900.0, 1100.0] {
                h.size = Vec2::new(width, 420.0);
                h.settle();
                assert_eq!(h.cut_texts(), Vec::<String>::new(), "{language:?} {width}");
                let shown = [
                    text::GUI_UPDATE_AVAILABLE.fill("0.7.0"),
                    text::GUI_UPDATE_OPEN.get().to_owned(),
                    text::GUI_UPDATE_IGNORE.get().to_owned(),
                    text::GUI_FAIL_DRIVE.get().to_owned(),
                    "\\\\localhost\\absent".to_owned(),
                    text::GUI_FAIL_COPY.get().to_owned(),
                    text::GUI_FAIL_PICK.get().to_owned(),
                ]
                .map(|label| h.text_rect(&label).expect("texte affiché"));
                for (index, rect) in shown.iter().enumerate() {
                    assert!(rect.height() < 40.0, "{language:?} {width} : {rect:?}");
                    let covered = shown[..index].iter().find(|other| other.intersects(*rect));
                    assert_eq!(covered, None, "{language:?} {width} : {rect:?}");
                }
                let [.., copy, pick] = shown;
                let below = copy.top() > shown[4].bottom();
                if width != 760.0 {
                    assert_eq!(below, width < 760.0, "{language:?} {width} : {copy:?}");
                }
                let aligned = if pick.top() > copy.bottom() {
                    // L'un sous l'autre : la marge de « Choisir » est plus grande de 6 points,
                    // et « Copier » a une icône.
                    pick.left() < copy.left() && pick.left() > shown[3].left()
                } else {
                    (pick.center().y - copy.center().y).abs() < 1.0
                };
                assert!(aligned, "{language:?} {width} : {copy:?} {pick:?}");
            }
        }
        fs::remove_dir_all(&dir).expect("nettoyage");
    }

    /// Un petit dossier reste visible dans la barre du disque ; un dossier vide n'y est pas.
    #[test]
    fn a_small_folder_keeps_a_visible_part_of_the_bar() {
        let small = [
            (Segment::Item(0), 3),
            (Segment::Rest, 1),
            (Segment::Unscanned, 600_000),
            (Segment::Free, 399_996),
        ];
        let widths = segment_widths(&small, 800.0);
        assert!((widths[0] + widths[1] - MIN_FOLDER_WIDTH).abs() < 0.01);
        assert!((widths.iter().sum::<f32>() - 800.0).abs() < 0.1);
        let empty = [(Segment::Unscanned, 6), (Segment::Free, 4)];
        assert_eq!(segment_widths(&empty, 100.0), [60.0, 40.0]);
        assert_eq!(segment_widths(&[(Segment::Item(0), 5)], 100.0), [100.0]);
    }

    #[test]
    fn reports_screen_previews_the_report_and_lists_the_ones_written() {
        let dir = sample_dir("rapports");
        let out = std::env::temp_dir().join(format!(
            "scandisk-ui-rapports-ecrits-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&out);
        fs::create_dir_all(&out).expect("création");
        let mut h = Harness::new(&dir);
        h.size = Vec2::new(1366.0, 768.0);
        h.app.session.as_mut().expect("session").tab = Tab::Reports;
        h.frame(vec![]);
        h.frame(vec![]);
        let names = |h: &Harness| -> Vec<String> {
            let preview = h.session().report_preview.as_ref().expect("aperçu");
            preview.folders.iter().map(|f| f.0.clone()).collect()
        };
        assert_eq!(names(&h), ["Beta", "Gamma.txt", "alpha"]);
        // « Dossier sélectionné » : l'aperçu suit le dossier exporté.
        let inner = h.id_of("inner");
        h.app.session.as_mut().expect("session").view.selected = Some(inner);
        h.app.export_selection = true;
        h.frame(vec![]);
        assert_eq!(names(&h), ["big.bin"]);
        h.app.export_selection = false;

        // Le client est nommé en tête du rapport, et le fichier rejoint les rapports
        // récents (le plus récent d'abord, une seule fois).
        h.app.report_client = "  Cabinet Dupuis ".into();
        let html = out.join("rapport.html");
        for path in [&html, &out.join("donnees.csv"), &html] {
            let kind = if path.extension().is_some_and(|e| e == "csv") {
                ExportKind::Csv
            } else {
                ExportKind::Html
            };
            h.app.export_to(kind, path.clone(), None);
            for _ in 0..500 {
                h.frame(vec![]);
                if h.app.export_rx.is_none() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
        }
        let written = fs::read_to_string(&html).expect("rapport");
        assert!(written.contains("Client : <b>Cabinet Dupuis</b>"), "client");
        assert_eq!(
            h.app.prefs.recent_reports,
            [html.clone(), out.join("donnees.csv")]
        );
        h.frame(vec![]);
        fs::remove_dir_all(&dir).expect("nettoyage");
        fs::remove_dir_all(&out).expect("nettoyage");
    }

    #[test]
    fn ctrl_wheel_zooms_within_bounds() {
        let dir = sample_dir("zoom");
        let mut h = Harness::new(&dir);
        assert_eq!(h.ctx.zoom_factor(), 1.0);
        // Événement de zoom tel que le produit Ctrl + molette (ou un pincement).
        h.frame(vec![Event::Zoom(1.25)]);
        h.frame(vec![]);
        assert!(
            (h.ctx.zoom_factor() - 1.25).abs() < 0.01,
            "{}",
            h.ctx.zoom_factor()
        );
        for _ in 0..20 {
            h.frame(vec![Event::Zoom(2.0)]);
        }
        h.frame(vec![]);
        assert_eq!(h.ctx.zoom_factor(), style::ZOOM_MAX);
        style::set_zoom(&h.ctx, 1.0);
        h.frame(vec![]);
        assert_eq!(h.ctx.zoom_factor(), 1.0);
        fs::remove_dir_all(&dir).expect("nettoyage");
    }

    /// Petite fenêtre, puis la même au plus fort zoom : la fin du menu des réglages s'atteint en
    /// défilant, et son dernier bouton répond.
    #[test]
    fn every_setting_stays_reachable_in_a_small_window() {
        let _fr = scandisk_core::lang::scoped(scandisk_core::lang::Lang::Fr);
        let dir = sample_dir("petits-reglages");
        let mut h = Harness::new(&dir);
        h.frame(vec![]);
        let settings = h.text_center(text::GUI_TB_SETTINGS.get()).expect("bouton");
        h.click(settings, PointerButton::Primary);
        h.frame(vec![]);
        let news = h.text_center(text::GUI_RB_NEWS.get()).expect("Nouveautés");
        h.click(news, PointerButton::Primary);
        assert!(
            h.app.news.is_some(),
            "grande fenêtre : rien à faire défiler"
        );
        for scale in [1.0, style::ZOOM_MAX] {
            let mut h = Harness::new(&dir);
            let settings = h.text_center(text::GUI_TB_SETTINGS.get()).expect("bouton");
            h.click(settings, PointerButton::Primary);
            h.size = Vec2::new(760.0, 420.0) / scale;
            h.frame(vec![]);
            let inside = Rect::from_min_size(Pos2::ZERO, h.size);
            // Au-dessus du menu, qui s'ouvre à droite.
            let menu = Pos2::new(h.size.x * 0.75, h.size.y - 60.0);
            for _ in 0..40 {
                h.frame(vec![
                    Event::PointerMoved(menu),
                    Event::MouseWheel {
                        unit: egui::MouseWheelUnit::Point,
                        delta: Vec2::new(0.0, -100.0),
                        phase: egui::TouchPhase::Move,
                        source: egui::MouseWheelSource::Unknown,
                        modifiers: Modifiers::NONE,
                    },
                ]);
            }
            let news = h.text_center(text::GUI_RB_NEWS.get()).expect("Nouveautés");
            assert!(inside.contains(news), "{news:?} hors de {inside:?}");
            assert!(h.app.news.is_none());
            h.click(news, PointerButton::Primary);
            assert!(h.app.news.is_some(), "zoom {scale}");
        }
        fs::remove_dir_all(&dir).expect("nettoyage");
    }

    #[test]
    fn a_failed_save_of_the_update_choice_is_said_and_kept() {
        let _fr = scandisk_core::lang::scoped(scandisk_core::lang::Lang::Fr);
        let dir = sample_dir("choix-refuse");
        let mut h = Harness::new(&dir);
        h.app.message = None;
        h.app.prefs_saved(false);
        assert!(h.app.message.is_none(), "autre préférence : rien à dire");
        h.app.update_choice = true;
        h.app.prefs_saved(false);
        let shown = h.app.message.as_ref().map(|message| message.text.as_str());
        assert_eq!(shown, Some("Choix non enregistré."));
        assert!(h.app.update_choice, "à réessayer");
        h.app.prefs_saved(true);
        assert!(!h.app.update_choice);
        let ctx = h.ctx.clone();
        h.app.save_update_choice(&ctx);
        assert!(h.app.prefs_dirty_since.is_none(), "enregistré sans délai");
        fs::remove_dir_all(&dir).expect("nettoyage");
    }

    /// Analyse qui suit les liens : un fichier affiché sous un lien de dossier est ailleurs
    /// sur le disque. La corbeille du système résoudrait le lien et le déplacerait : la
    /// mise à la corbeille n'est pas proposée. Rien n'est envoyé à la corbeille ici.
    #[cfg(unix)]
    #[test]
    fn files_seen_through_a_followed_link_cannot_be_trashed() {
        let base = std::env::temp_dir().join(format!("scandisk-ui-lien-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(base.join("analyse/local")).expect("création");
        fs::create_dir_all(base.join("ailleurs")).expect("création");
        fs::write(base.join("ailleurs/dehors.txt"), b"hors de l'analyse").expect("écriture");
        fs::write(base.join("analyse/local/dedans.txt"), b"dans l'analyse").expect("écriture");
        std::os::unix::fs::symlink("../ailleurs", base.join("analyse/lien")).expect("lien");
        let ctx = egui::Context::default();
        let prefs = Prefs {
            follow_links: true,
            ..Prefs::default()
        };
        let mut h = Harness {
            app: ScanDiskApp::with_prefs(Some(base.join("analyse")), Tab::Tree, &ctx, prefs, false),
            ctx,
            time: 0.0,
            size: Vec2::new(1200.0, 800.0),
        };
        h.wait_idle();
        let ctx = h.ctx.clone();
        let outside = h.id_of("dehors.txt");
        h.app.handle_action(&ctx, ViewAction::Trash(outside));
        assert_eq!(h.app.trash_request, None, "fichier vu à travers le lien");
        let inside = h.id_of("dedans.txt");
        h.app.handle_action(&ctx, ViewAction::Trash(inside));
        assert_eq!(h.app.trash_request, Some(inside), "fichier de l'analyse");
        h.app.trash_request = None;
        assert!(base.join("ailleurs/dehors.txt").exists());
        fs::remove_dir_all(&base).expect("nettoyage");
    }

    #[test]
    fn saved_scan_cannot_trash_current_files() {
        let dir = sample_dir("snapshot-trash");
        let saved = dir.join("ancien.scandisk");
        let mut h = Harness::new(&dir);
        snapshot::save(
            &h.session().lock(),
            &SnapshotMeta::default(),
            fs::File::create(&saved).expect("création"),
        )
        .expect("instantané");
        let ctx = h.ctx.clone();
        let gamma = h.id_of("Gamma.txt");
        h.app.handle_action(&ctx, ViewAction::Trash(gamma));
        assert_eq!(h.app.trash_request, Some(gamma));
        let current = dir.join("Gamma.txt");
        fs::write(&current, b"nouveau contenu").expect("écriture");
        h.app.open_snapshot_file(saved);
        assert_eq!(h.app.trash_request, None);

        let gamma = h.id_of("Gamma.txt");
        h.app.handle_action(&ctx, ViewAction::Trash(gamma));
        assert_eq!(h.app.trash_request, None);
        h.app.confirm_trash(gamma);
        assert_eq!(
            fs::read(current).expect("fichier conservé"),
            b"nouveau contenu"
        );
        fs::remove_dir_all(&dir).expect("nettoyage");
    }

    #[test]
    fn reopened_scan_opens_on_the_requested_tab() {
        let dir = sample_dir("snapshot-tab");
        let saved = dir.join("corbeille.scandisk");
        let h = Harness::new(&dir);
        snapshot::save(
            &h.session().lock(),
            &SnapshotMeta::default(),
            fs::File::create(&saved).expect("création"),
        )
        .expect("instantané");
        let app = ScanDiskApp::with_prefs(
            Some(saved.clone()),
            Tab::Cleanup,
            &egui::Context::default(),
            Prefs::default(),
            false,
        );
        let session = app.session.as_ref().expect("analyse rouverte");
        assert_eq!(session.loaded_from.as_deref(), Some(saved.as_path()));
        assert_eq!(session.tab, Tab::Cleanup);
        fs::remove_dir_all(&dir).expect("nettoyage");
    }

    #[test]
    fn reopened_scan_keeps_the_computer_and_session_it_came_from() {
        let dir = sample_dir("snapshot-machine");
        let saved = dir.join("autre-poste.scandisk");
        let html = dir.join("rapport.html");
        let mut h = Harness::new(&dir);
        assert_eq!(h.session().machine, Machine::current());
        let other = Machine {
            computer: Some("PC-ANCIEN".into()),
            user: Some("jdupont".into()),
            full_name: Some("Jean Dupont".into()),
            run_as: None,
        };
        snapshot::save(
            &h.session().lock(),
            &SnapshotMeta {
                scanned_at: 1_700_000_000,
                errors: 0,
                machine: other.clone(),
            },
            fs::File::create(&saved).expect("création"),
        )
        .expect("instantané");

        // Rouverte sur ce poste : l'en-tête et les exports montrent le poste d'origine.
        h.app.open_snapshot_file(saved.clone());
        h.frame(vec![]);
        assert_eq!(h.session().machine, other);
        h.app.export_to(ExportKind::Html, html.clone(), None);
        for _ in 0..500 {
            h.frame(vec![]);
            if h.app.export_rx.is_none() {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        let written = fs::read_to_string(&html).expect("rapport");
        assert!(
            written
                .contains("Ordinateur : <b>PC-ANCIEN</b> · Session : <b>jdupont (Jean Dupont)</b>")
        );

        // Comparée à une nouvelle analyse : les deux postes.
        h.app.start_scan(&dir);
        h.wait_idle();
        h.app.compare_with_file(&saved);
        let comparison = h
            .session()
            .changes
            .comparison
            .as_ref()
            .expect("comparaison");
        assert_eq!(comparison.old_machine, other);
        assert_eq!(comparison.new_machine, Machine::current());

        // Analyse sans poste (ancien format) : « inconnu ».
        snapshot::save(
            &h.session().lock(),
            &SnapshotMeta::default(),
            fs::File::create(&saved).expect("création"),
        )
        .expect("instantané");
        h.app.open_snapshot_file(saved);
        h.frame(vec![]);
        assert_eq!(
            h.session().machine.summary(),
            "Ordinateur : inconnu · Session : inconnue"
        );
        fs::remove_dir_all(&dir).expect("nettoyage");
    }

    #[test]
    fn rescan_and_trash() {
        let dir = sample_dir("actions");
        let mut h = Harness::new(&dir);
        let ctx = h.ctx.clone();

        // Réanalyse d'un dossier modifié sur le disque.
        fs::write(dir.join("Beta/new.bin"), vec![1u8; 7000]).expect("écriture");
        let beta = h.id_of("Beta");
        h.app.handle_action(&ctx, ViewAction::Rescan(beta));
        h.wait_idle();
        assert_eq!(h.total(Some("Beta")), 12000);
        assert_eq!(h.total(None), 12110);

        // Mise à la corbeille, avec la boîte de confirmation affichée une fois.
        let gamma = h.id_of("Gamma.txt");
        h.app.handle_action(&ctx, ViewAction::Trash(gamma));
        h.frame(vec![]);
        assert_eq!(h.app.trash_request, Some(gamma));
        h.app.trash_request = None;
        h.app.confirm_trash(gamma);
        let trashed = !dir.join("Gamma.txt").exists();
        let message = h
            .app
            .message
            .as_ref()
            .map(|m| m.text.clone())
            .unwrap_or_default();
        // Sans corbeille utilisable (environnement restreint), l'erreur doit être signalée.
        if trashed {
            assert_eq!(h.total(None), 12010);
            assert!(message.starts_with(text::GUI_TRASH_DONE.get()), "{message}");
            purge_from_trash(&dir);
        } else {
            assert!(
                message.starts_with(text::GUI_TRASH_FAILED.get()),
                "{message}"
            );
            assert_eq!(h.total(None), 12110);
        }
        fs::remove_dir_all(&dir).expect("nettoyage");
    }

    /// Dossier compté à un autre endroit : la confirmation dit son contenu réel et prévient.
    #[test]
    fn the_trash_confirmation_tells_what_is_visible_elsewhere() {
        let _fr = scandisk_core::lang::scoped(scandisk_core::lang::Lang::Fr);
        let dir = sample_dir("corbeille-partage");
        let mut h = Harness::new(&dir);
        let beta = h.id_of("Beta");
        let ctx = h.ctx.clone();
        h.app.handle_action(&ctx, ViewAction::Trash(beta));
        let note = text::GUI_TRASH_SHARED.get();
        assert!(!h.shown_texts().iter().any(|t| t == note));
        let target = h.app.trash_seen.as_mut().expect("cible");
        target.shared = Some(actions::Content {
            logical: 3072,
            files: 2,
            dirs: 1,
            unread: 0,
            entries: 0,
        });
        h.frame(vec![]);
        let texts = h.shown_texts();
        assert!(texts.iter().any(|t| t == note), "{texts:?}");
        let partial = text::GUI_TRASH_SHARED_UNREAD.get();
        assert!(!texts.iter().any(|t| t == partial), "{texts:?}");
        let target = h.app.trash_seen.as_mut().expect("cible");
        target.shared.as_mut().expect("contenu").unread = 1;
        let texts = h.shown_texts();
        assert!(texts.iter().any(|t| t == partial), "{texts:?}");
        let real = "3,0 Kio · 2 fichiers · 1 dossier";
        assert!(texts.iter().any(|t| t == real), "{texts:?}");
        fs::remove_dir_all(&dir).expect("nettoyage");
    }

    /// Dossier qui contient un point de montage : la confirmation prévient, le nomme, et Entrée
    /// annule. Le texte sur le second chemin, faux dans ce cas, n'apparaît pas.
    #[test]
    fn the_trash_confirmation_warns_about_mounts_inside() {
        let dir = sample_dir("corbeille-montage");
        let mut h = Harness::new(&dir);
        let beta = h.id_of("Beta");
        let ctx = h.ctx.clone();
        let place = dir.join("Beta/disque");
        let shown = |h: &mut Harness, text: &str| h.shown_texts().iter().any(|t| t == text);
        h.app.handle_action(&ctx, ViewAction::Trash(beta));
        h.frame(vec![]);
        assert!(!shown(&mut h, text::GUI_TRASH_MOUNTS.get()));
        let target = h.app.trash_seen.as_mut().expect("cible");
        target.mounts = vec![(place.clone(), Vec::new())];
        target.shared = Some(actions::Content {
            logical: 3072,
            files: 2,
            dirs: 1,
            unread: 0,
            entries: 0,
        });
        h.frame(vec![]);
        assert!(shown(&mut h, text::GUI_TRASH_MOUNTS.get()));
        assert!(shown(&mut h, &place.to_string_lossy()));
        assert!(shown(&mut h, text::GUI_TRASH_MOUNTS_NOTE.get()));
        assert!(!shown(&mut h, text::GUI_TRASH_DIR_NOTE.get()));
        assert!(!shown(&mut h, text::GUI_TRASH_SHARED.get()));
        h.key(Key::Enter);
        h.frame(vec![]);
        assert_eq!(h.app.trash_request, None);
        assert!(dir.join("Beta").exists());
        fs::remove_dir_all(&dir).expect("nettoyage");
    }

    /// « Annuler » a le clavier dès l'ouverture : Entrée ne met rien à la corbeille.
    #[test]
    fn enter_cancels_the_trash_confirmation_when_it_opens() {
        let dir = sample_dir("corbeille-clavier");
        let mut h = Harness::new(&dir);
        h.key(Key::ArrowDown);
        let gamma = h.id_of("Gamma.txt");
        let ctx = h.ctx.clone();
        h.app.handle_action(&ctx, ViewAction::Trash(gamma));
        for _ in 0..3 {
            h.frame(vec![]);
        }
        assert_eq!(h.app.trash_request, Some(gamma));
        h.key(Key::Enter);
        h.frame(vec![]);
        assert_eq!(h.app.trash_request, None);
        assert!(dir.join("Gamma.txt").exists());
        fs::remove_dir_all(&dir).expect("nettoyage");
    }

    /// Ouverte à la souris, la confirmation montre aussi que « Annuler » a le clavier, même si
    /// l'appui et le relâchement du clic arrivent dans la même image.
    #[test]
    fn the_trash_confirmation_shows_the_keyboard_on_cancel() {
        let dir = sample_dir("corbeille-cadre");
        let mut h = Harness::new(&dir);
        let gamma = h.id_of("Gamma.txt");
        let pos = h.row_rect("Gamma.txt").center();
        let press = |pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        h.frame(vec![Event::PointerMoved(pos)]);
        h.app.trash_request = Some(gamma);
        h.frame(vec![press(true), press(false)]);
        h.frame(vec![]);
        let cancel = h.text_rect(text::GUI_TRASH_CANCEL.get()).expect("Annuler");
        let ringed = crate::widgets::ringed(&h.ctx).expect("cadre du clavier");
        assert!(ringed.rect.contains_rect(cancel), "{:?}", ringed.rect);
        fs::remove_dir_all(&dir).expect("nettoyage");
    }

    /// Confirmation sur un élément d'un dossier de programmes : l'avertissement s'affiche
    /// au-dessus de la confirmation habituelle, qui reste possible. Rien n'est envoyé à la
    /// corbeille ici (la boîte est fermée par Échap).
    #[test]
    fn trash_confirmation_warns_inside_program_folders() {
        use scandisk_core::lang::Lang;
        let dir = sample_dir("programmes");
        let mut h = Harness::new(&dir);
        let gamma = h.id_of("Gamma.txt");
        h.app.trash_request = Some(gamma);
        h.frame(vec![]);
        assert_eq!(h.app.trash_request, Some(gamma), "confirmation ouverte");
        assert_eq!(h.app.trash_warning, None, "dossier ordinaire");

        // Même analyse, la racine étant en réalité C:\Program Files\Ancien logiciel
        // (jonction, lecteur substitué) : avertissement, sans retirer la confirmation.
        h.session()
            .lock()
            .set_root_real(Some(PathBuf::from(r"C:\Program Files\Ancien logiciel")));
        h.frame(vec![]);
        assert_eq!(
            h.app.trash_request,
            Some(gamma),
            "confirmation toujours possible"
        );
        assert_eq!(
            h.app.trash_warning,
            Some(text::GUI_TRASH_PROGRAM_WARNING.get())
        );
        // Libellé relu : le chemin est au-dessus, le conseil renvoie aux Paramètres, et
        // la boîte garde ses deux boutons (confirmer ou annuler).
        assert_eq!(
            text::GUI_TRASH_PROGRAM_WARNING.in_lang(Lang::Fr),
            "Mettre cet élément à la corbeille peut empêcher un programme installé de \
             fonctionner. Pour retirer un programme, mieux vaut le désinstaller depuis \
             Windows : Paramètres › Applications."
        );
        assert_eq!(
            text::GUI_TRASH_PROGRAM_WARNING.in_lang(Lang::En),
            "Moving this item to the Recycle Bin may stop an installed program from \
             working. To remove a program, use Windows Settings › Apps instead."
        );
        assert_eq!(
            text::GUI_TRASH_CONFIRM.in_lang(Lang::Fr),
            "Envoyer à la corbeille"
        );
        assert_eq!(text::GUI_TRASH_CANCEL.in_lang(Lang::Fr), "Annuler");
        h.key(Key::Escape);
        assert_eq!(h.app.trash_request, None);
        assert!(dir.join("Gamma.txt").exists());
        fs::remove_dir_all(&dir).expect("nettoyage");
    }

    /// Sans corbeille, l'avertissement parlait quand même de « mettre à la corbeille ».
    #[test]
    fn permanent_deletion_in_a_program_folder_does_not_speak_of_the_bin() {
        let dir = sample_dir("programmes-sans-corbeille");
        let mut h = Harness::new(&dir);
        h.app.recycle_check = |_, _| Err(NoRecycleBin::Disabled);
        let ctx = h.ctx.clone();
        let gamma = h.id_of("Gamma.txt");
        h.app.handle_action(&ctx, ViewAction::Trash(gamma));
        h.session()
            .lock()
            .set_root_real(Some(PathBuf::from(r"C:\Program Files\Ancien logiciel")));
        h.frame(vec![]);
        assert_eq!(h.app.trash_no_bin, Some(NoRecycleBin::Disabled));
        assert_eq!(
            h.app.trash_warning,
            Some(text::GUI_DELETE_PROGRAM_WARNING.get())
        );
        for warning in [
            &text::GUI_DELETE_PROGRAM_WARNING,
            &text::GUI_DELETE_INSTALLED_WARNING,
        ] {
            assert!(!warning.get().contains("corbeille"));
        }
        h.key(Key::Escape);
        fs::remove_dir_all(&dir).expect("nettoyage");
    }

    /// Emplacement sans corbeille (mesuré en VM : partage réseau, clé FAT32, corbeille
    /// désactivée ou trop petite) : la confirmation devient celle d'une suppression
    /// définitive, Annuler a le focus (Entrée n'efface rien), et le message de fin dit
    /// « Supprimé définitivement ». Le dossier d'essai est vraiment supprimé.
    #[test]
    fn location_without_recycle_bin_asks_for_permanent_deletion() {
        let dir = sample_dir("sans-corbeille");
        let mut h = Harness::new(&dir);
        h.app.recycle_check = |_, _| Err(NoRecycleBin::Network);
        let ctx = h.ctx.clone();
        let gamma = h.id_of("Gamma.txt");
        h.app.handle_action(&ctx, ViewAction::Trash(gamma));
        assert_eq!(h.app.trash_request, Some(gamma));
        assert_eq!(h.app.trash_no_bin, Some(NoRecycleBin::Network));
        h.frame(vec![]);
        h.key(Key::Enter);
        assert_eq!(h.app.trash_request, None, "Entrée : Annuler");
        assert_eq!(h.app.trash_no_bin, None);
        assert!(dir.join("Gamma.txt").exists(), "rien d'effacé");

        h.app.handle_action(&ctx, ViewAction::Trash(gamma));
        h.frame(vec![]);
        h.app.trash_request = None;
        h.app.confirm_trash(gamma);
        assert!(!dir.join("Gamma.txt").exists());
        let message = h
            .app
            .message
            .as_ref()
            .map(|m| m.text.clone())
            .unwrap_or_default();
        assert!(
            message.starts_with(text::GUI_DELETE_DONE.get()),
            "{message}"
        );
        assert_eq!(h.total(None), 5010);
        fs::remove_dir_all(&dir).expect("nettoyage");
    }

    /// Boîte « Supprimer définitivement ? » (ici rouverte après un refus tardif) : un
    /// double-clic arrivé tout de suite ou une touche Entrée répétée ne suppriment rien ;
    /// le bouton répond après le délai, à un nouvel appui.
    #[test]
    fn permanent_deletion_needs_a_new_press() {
        let dir = sample_dir("nouvel-appui");
        let mut h = Harness::new(&dir);
        h.app.recycle_check = |_, _| Err(NoRecycleBin::Refused);
        let ctx = h.ctx.clone();
        let gamma = h.id_of("Gamma.txt");
        let label = text::GUI_DELETE_CONFIRM.get();
        h.app.handle_action(&ctx, ViewAction::Trash(gamma));
        h.frame(vec![]);
        let button = h.text_center(label).expect("bouton affiché");
        h.double_click(button);
        assert_eq!(
            h.app.trash_request,
            Some(gamma),
            "double-clic trop tôt : ignoré"
        );
        assert!(dir.join("Gamma.txt").exists());
        let enter = |pressed, repeat| Event::Key {
            key: Key::Enter,
            physical_key: None,
            pressed,
            repeat,
            modifiers: Modifiers::NONE,
        };
        h.frame(vec![enter(true, false)]);
        h.frame(vec![enter(true, true)]);
        h.frame(vec![enter(true, true)]);
        h.frame(vec![enter(false, false)]);
        assert_eq!(h.app.trash_request, None, "Entrée : Annuler");
        assert!(dir.join("Gamma.txt").exists(), "rien d'effacé");

        h.app.handle_action(&ctx, ViewAction::Trash(gamma));
        h.frame(vec![]);
        h.time += DELETE_ARM_SECS;
        h.frame(vec![]);
        let button = h.text_center(label).expect("bouton affiché");
        h.click(button, PointerButton::Primary);
        assert!(
            !dir.join("Gamma.txt").exists(),
            "nouvel appui après le délai"
        );
        fs::remove_dir_all(&dir).expect("nettoyage");
    }

    /// Raison vide rendue par le système : pas de « : . » dans le message.
    #[test]
    fn trash_failure_without_reason_has_no_empty_colon() {
        let message = trash_failed_message(Path::new(r"C:\sdverrou2\Grand"), " ", true);
        assert!(!message.contains(&format!("{COLON} .")), "{message}");
        assert!(!message.contains(&format!("{COLON}.")), "{message}");
        assert!(
            message.ends_with(text::GUI_TRASH_STILL_THERE.get()),
            "{message}"
        );
        let coded = trash_failed_message(
            Path::new(r"C:\sdverrou2\Grand"),
            &text::WINDOWS_ERROR_CODE.fill("0x80270000"),
            true,
        );
        assert!(!coded.contains(".."), "{coded}");
        assert!(coded.contains("(code 0x80270000). "), "{coded}");
    }

    /// Après une mise à la corbeille incertaine sur un fichier encore présent : réanalyse
    /// de son dossier parent, et l'avertissement reste affiché, sans bilan à sa place.
    #[test]
    fn rescan_after_trash_keeps_the_warning_and_scans_the_parent_of_a_file() {
        let dir = sample_dir("apres-corbeille");
        let mut h = Harness::new(&dir);
        let gamma = h.id_of("Gamma.txt");
        let parent = h
            .app
            .session
            .as_ref()
            .expect("session")
            .lock()
            .get(gamma)
            .parent();
        let before = h.total(None);
        fs::write(dir.join("ajout.txt"), b"0123456789").expect("écriture");
        h.app.error("avertissement".to_string());
        h.app.rescan_after_trash(gamma, &dir.join("Gamma.txt"));
        assert_eq!(
            h.app
                .session
                .as_ref()
                .and_then(|s| s.job.as_ref())
                .and_then(|j| j.rescan),
            parent,
            "dossier parent"
        );
        h.wait_idle();
        assert_eq!(
            h.app.message.as_ref().map(|m| m.text.as_str()),
            Some("avertissement")
        );
        assert!(
            h.has_path(&dir.join("Gamma.txt")),
            "fichier présent : dans l'arbre actualisé"
        );
        assert!(h.has_path(&dir.join("ajout.txt")));
        assert_eq!(h.total(None), before + 10, "dossier parent réanalysé");
        fs::remove_dir_all(&dir).expect("nettoyage");
    }

    /// Fichier disparu : après la réanalyse du parent, il n'est plus dans l'arbre actualisé.
    #[test]
    fn rescan_after_trash_drops_a_file_that_is_gone() {
        let dir = sample_dir("disparu");
        let mut h = Harness::new(&dir);
        let gamma = h.id_of("Gamma.txt");
        fs::remove_file(dir.join("Gamma.txt")).expect("suppression");
        h.app.error("avertissement".to_string());
        h.app.rescan_after_trash(gamma, &dir.join("Gamma.txt"));
        h.wait_idle();
        let gone = !h.has_path(&dir.join("Gamma.txt"));
        let kept = h.has_path(&dir.join("alpha/small.bin"));
        fs::remove_dir_all(&dir).expect("nettoyage");
        assert!(gone, "plus dans l'arbre actualisé");
        assert!(kept);
        assert_eq!(
            h.app.message.as_ref().map(|m| m.text.as_str()),
            Some("avertissement")
        );
    }

    /// Réanalyse impossible à lancer (emplacement déconnecté) : l'avertissement reste, et
    /// l'erreur s'ajoute à côté.
    #[test]
    fn rescan_after_trash_that_cannot_start_keeps_the_warning() {
        let dir = sample_dir("deconnecte");
        let mut h = Harness::new(&dir);
        let gamma = h.id_of("Gamma.txt");
        fs::remove_dir_all(&dir).expect("suppression");
        h.app.error("avertissement.".to_string());
        h.app.rescan_after_trash(gamma, &dir.join("Gamma.txt"));
        h.wait_idle();
        let message = h
            .app
            .message
            .as_ref()
            .map(|m| m.text.clone())
            .unwrap_or_default();
        assert!(message.starts_with("avertissement. "), "{message}");
        assert!(message.contains(text::GUI_SCAN_FAILED.get()), "{message}");
    }

    /// Un dossier devenu illisible pendant cette réanalyse reste dans l'arbre avec son
    /// contenu connu, marqué illisible, au lieu de disparaître comme s'il était vide.
    #[cfg(unix)]
    #[test]
    fn rescan_after_trash_keeps_an_unreadable_folder() {
        use std::os::unix::fs::PermissionsExt;
        let dir = sample_dir("illisible");
        fs::create_dir_all(dir.join("Delta")).expect("création");
        fs::write(dir.join("Delta/d.txt"), b"0123456789").expect("écriture");
        let mut h = Harness::new(&dir);
        let delta = h.id_of("Delta");
        let before = h.total(None);
        fs::set_permissions(dir.join("Delta"), fs::Permissions::from_mode(0o000)).expect("droits");
        if fs::read_dir(dir.join("Delta")).is_ok() {
            fs::set_permissions(dir.join("Delta"), fs::Permissions::from_mode(0o755))
                .expect("droits");
            fs::remove_dir_all(&dir).expect("nettoyage");
            return;
        }
        h.app.error("avertissement".to_string());
        h.app.rescan_after_trash(delta, &dir.join("Delta"));
        h.wait_idle();
        fs::set_permissions(dir.join("Delta"), fs::Permissions::from_mode(0o755)).expect("droits");
        let session = h.app.session.as_ref().expect("session");
        let tree = session.lock();
        let kept = tree.is_attached(delta) && tree.children(delta).next().is_some();
        let flagged = tree
            .get(delta)
            .flags
            .contains(scandisk_core::NodeFlags::ERROR);
        drop(tree);
        assert!(kept, "toujours là, contenu connu gardé");
        assert!(flagged, "marqué illisible");
        assert_eq!(h.total(None), before);
        assert_eq!(
            h.app.message.as_ref().map(|m| m.text.as_str()),
            Some("avertissement")
        );
        fs::remove_dir_all(&dir).expect("nettoyage");
    }

    /// Effet partiel : le message dit ce qui a déjà été fait, jamais que l'élément est
    /// intact.
    #[test]
    fn partial_trash_says_what_was_done() {
        use scandisk_core::lang::{Lang, scoped};
        let _fr = scoped(Lang::Fr);
        let path = Path::new(r"D:\essai\Grand");
        let message = partial_trash_message(path, Some("fichier ouvert"), 3, 1);
        assert!(
            message.starts_with(text::GUI_TRASH_FAILED.get()),
            "{message}"
        );
        assert!(message.contains("fichier ouvert"), "{message}");
        assert!(
            message.contains("Déjà envoyés à la corbeille avant l'arrêt : 3."),
            "{message}"
        );
        assert!(
            message.contains("Supprimés définitivement par Windows : 1."),
            "{message}"
        );
        assert!(
            !message.contains(text::GUI_TRASH_STILL_THERE.get()),
            "{message}"
        );
        let only_bin = partial_trash_message(path, None, 2, 0);
        assert!(!only_bin.contains("Supprimés définitivement"), "{only_bin}");
    }

    /// Armement : ni pendant le délai, ni tant que l'appui en cours à l'ouverture dure.
    #[test]
    fn delete_arming_waits_for_a_release_and_the_delay() {
        let mut arming = DeleteArming::default();
        assert_eq!(arming.update(10.0, true), (false, true));
        assert_eq!(arming.update(12.0, true), (false, false), "toujours tenu");
        assert_eq!(
            arming.update(12.1, false),
            (true, false),
            "relâché, délai passé"
        );
        let mut arming = DeleteArming::default();
        assert_eq!(arming.update(10.0, false), (false, true));
        assert_eq!(arming.update(10.5, false), (false, false), "délai");
        assert_eq!(arming.update(11.0, true), (true, false), "nouvel appui");
    }

    /// Libellés relus de la suppression sans corbeille : la raison, puis ce qui se passera
    /// si la suppression est confirmée.
    #[test]
    fn permanent_deletion_texts_as_reviewed() {
        use scandisk_core::lang::Lang;
        let fr = |t: &text::Tr| t.in_lang(Lang::Fr);
        let en = |t: &text::Tr| t.in_lang(Lang::En);
        assert_eq!(
            fr(&text::NO_BIN_NETWORK),
            "La mise à la corbeille n'est pas disponible pour cet emplacement réseau. Si la \
             suppression est confirmée, elle sera définitive."
        );
        assert_eq!(
            en(&text::NO_BIN_NETWORK),
            "The Recycle Bin isn't available for this network location. If confirmed, the \
             item will be permanently deleted."
        );
        assert_eq!(
            fr(&text::NO_BIN_REMOVABLE),
            "La mise à la corbeille n'est pas disponible pour ce lecteur amovible. Si la \
             suppression est confirmée, elle sera définitive."
        );
        assert_eq!(
            en(&text::NO_BIN_REMOVABLE),
            "The Recycle Bin isn't available for this removable drive. If confirmed, the \
             item will be permanently deleted."
        );
        assert_eq!(
            fr(&text::NO_BIN_DISABLED),
            "La corbeille est désactivée pour ce lecteur. Si la suppression est confirmée, \
             elle sera définitive."
        );
        assert_eq!(
            en(&text::NO_BIN_DISABLED),
            "The Recycle Bin is turned off for this drive. If confirmed, the item will be \
             permanently deleted."
        );
        assert_eq!(
            fr(&text::NO_BIN_TOO_LARGE),
            "Cet élément est trop volumineux pour la corbeille. Si la suppression est \
             confirmée, elle sera définitive."
        );
        assert_eq!(
            en(&text::NO_BIN_TOO_LARGE),
            "This item is too large for the Recycle Bin. If confirmed, the item will be \
             permanently deleted."
        );
        assert_eq!(
            fr(&text::NO_BIN_REFUSED),
            "Windows ne peut pas mettre cet élément à la corbeille. Si la suppression est \
             confirmée, elle sera définitive."
        );
        assert_eq!(
            en(&text::NO_BIN_REFUSED),
            "Windows can't move this item to the Recycle Bin. If confirmed, the item will be \
             permanently deleted."
        );
        assert_eq!(fr(&text::GUI_DELETE_TITLE), "Supprimer définitivement ?");
        assert_eq!(en(&text::GUI_DELETE_TITLE), "Delete permanently?");
        assert_eq!(fr(&text::GUI_DELETE_CONFIRM), "Supprimer définitivement");
        assert_eq!(en(&text::GUI_DELETE_CONFIRM), "Delete permanently");
        assert_eq!(fr(&text::GUI_DELETE_DONE), "Supprimé définitivement :");
        assert_eq!(en(&text::GUI_DELETE_DONE), "Deleted permanently:");
        assert_eq!(
            fr(&text::GUI_DELETE_PARTIAL),
            "Une partie du contenu a pu être supprimée."
        );
        assert_eq!(
            fr(&text::GUI_TRASH_UNKNOWN),
            "ScanDisk n'a pas pu confirmer ce qu'il est advenu de « {} ». Vérifiez son \
             emplacement d'origine et la Corbeille. ScanDisk relance l'analyse de \
             l'emplacement d'origine."
        );
        assert_eq!(
            en(&text::GUI_TRASH_UNKNOWN),
            "ScanDisk couldn't confirm what happened to '{}'. Check its original location \
             and the Recycle Bin. ScanDisk will scan the original location again."
        );
        assert_eq!(fr(&text::WINDOWS_ERROR_CODE), "Erreur Windows (code {}).");
        assert_eq!(en(&text::WINDOWS_ERROR_CODE), "Windows error (code {}).");
        assert_eq!(
            fr(&text::GUI_TRASH_STILL_THERE),
            "L'élément est toujours à son emplacement d'origine."
        );
        assert_eq!(
            en(&text::GUI_TRASH_STILL_THERE),
            "The item is still in its original location."
        );
    }

    /// Un échec de mise à la corbeille dit que l'élément est toujours à son emplacement
    /// seulement quand il y est encore.
    #[test]
    fn trash_failure_says_the_item_is_still_there_only_when_it_is() {
        let path = Path::new("/mnt/nas/photos/2019");
        let kept = trash_failed_message(path, "refusé", true);
        assert!(kept.starts_with(text::GUI_TRASH_FAILED.get()), "{kept}");
        assert!(kept.ends_with(text::GUI_TRASH_STILL_THERE.get()), "{kept}");
        let gone = trash_failed_message(path, "refusé", false);
        assert!(!gone.contains(text::GUI_TRASH_STILL_THERE.get()), "{gone}");
    }

    #[test]
    fn types_tab_opened_during_scan_fills_in() {
        let dir = sample_dir("types-first");
        let mut h = Harness {
            ctx: egui::Context::default(),
            app: ScanDiskApp::with_prefs(
                Some(dir.clone()),
                Tab::Types,
                &egui::Context::default(),
                Prefs::default(),
                false,
            ),
            time: 0.0,
            size: Vec2::new(1200.0, 800.0),
        };
        // Pas d'image supplémentaire après la fin du scan : seule celle qui constate la
        // fin est dessinée (comme dans l'application, qui ne redessine que sur demande).
        for _ in 0..1000 {
            h.frame(vec![]);
            if !h.app.busy() {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(h.session().tab, Tab::Types);
        let rects = &h.session().types.type_rects;
        assert!(!rects.is_empty(), "tableau des types vide");
        // Les lignes doivent être réellement visibles : largeur non nulle, sous l'en-tête.
        assert!(rects.iter().all(|(_, r)| r.width() > 300.0), "{rects:?}");
        fs::remove_dir_all(&dir).expect("nettoyage");
    }

    #[test]
    fn file_types_tab() {
        use scandisk_core::categories::{Category, TypeFilter};
        let dir = sample_dir("types");
        fs::create_dir_all(dir.join("mail")).expect("création");
        fs::write(dir.join("mail/Boite.PST"), vec![1u8; 60_000]).expect("écriture");
        fs::write(dir.join("mail/cache.ost"), vec![1u8; 20_000]).expect("écriture");
        let mut h = Harness::new(&dir);

        h.app.session.as_mut().expect("session").tab = Tab::Types;
        h.frame(vec![]);
        let first = h
            .session()
            .types
            .type_rects
            .first()
            .cloned()
            .expect("lignes");
        assert_eq!(
            first.0,
            TypeFilter::Category(Category::Mail),
            "la messagerie domine"
        );

        // Sélection de la catégorie : les plus gros fichiers apparaissent.
        h.click(first.1.center(), PointerButton::Primary);
        let files: Vec<NodeId> = h
            .session()
            .types
            .list
            .rects
            .iter()
            .map(|(id, _)| *id)
            .collect();
        assert_eq!(files, [h.id_of("Boite.PST"), h.id_of("cache.ost")]);

        // Double-clic sur un fichier : retour à l'arborescence, dépliée jusqu'à lui.
        let pst_rect = h.session().types.list.rects[0].1;
        assert!(
            pst_rect.width() > 300.0,
            "ligne de fichier de largeur {}",
            pst_rect.width()
        );
        h.double_click(pst_rect.center());
        assert_eq!(h.session().tab, Tab::Tree);
        assert_eq!(h.session().view.selected, Some(h.id_of("Boite.PST")));
        assert!(h.visible_names().contains(&"Boite.PST".to_string()));

        // « Types de fichiers de ce dossier » : portée limitée au dossier.
        let ctx = h.ctx.clone();
        let beta = h.id_of("Beta");
        h.app.handle_action(&ctx, ViewAction::TypesOf(beta));
        h.frame(vec![]);
        assert_eq!(h.session().types.scope, beta);
        let only: Vec<_> = h
            .session()
            .types
            .type_rects
            .iter()
            .map(|(f, _)| f.clone())
            .collect();
        assert_eq!(
            only,
            [TypeFilter::Category(Category::AppData)],
            "Beta ne contient qu'un .bin (données d'applications)"
        );

        fs::remove_dir_all(&dir).expect("nettoyage");
    }

    #[test]
    fn types_screen_opens_on_the_largest_type_and_searches_extensions() {
        use scandisk_core::categories::{Category, TypeFilter};
        let dir = sample_dir("types-recherche");
        fs::create_dir_all(dir.join("mail")).expect("création");
        fs::write(dir.join("mail/Boite.PST"), vec![1u8; 60_000]).expect("écriture");
        fs::write(dir.join("mail/cache.ost"), vec![1u8; 20_000]).expect("écriture");
        let mut h = Harness::new(&dir);
        h.app.session.as_mut().expect("session").tab = Tab::Types;
        h.frame(vec![]);
        h.frame(vec![]);
        // Pas de panneau vide : la messagerie, la plus grosse, est choisie d'office.
        let types = &h.session().types;
        assert_eq!(types.selected, Some(TypeFilter::Category(Category::Mail)));
        assert_eq!(types.list.rects.len(), 2, "ses deux fichiers sont listés");

        // Recherche d'une extension : sa catégorie, dépliée, avec cette seule extension.
        h.app.session.as_mut().expect("session").types.search = "pst".into();
        h.frame(vec![]);
        let shown: Vec<_> = h
            .session()
            .types
            .type_rects
            .iter()
            .map(|(f, _)| f.clone())
            .collect();
        assert_eq!(
            shown,
            [
                TypeFilter::Category(Category::Mail),
                TypeFilter::Extension(Some("pst".into()))
            ]
        );
        fs::remove_dir_all(&dir).expect("nettoyage");
    }

    /// Mesure d'un redimensionnement de la fenêtre sur un vrai dossier, onglet par onglet :
    /// `DIAG_DIR=… cargo test --release -p scandisk-gui resize_speed -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn resize_speed() {
        let dir = PathBuf::from(std::env::var("DIAG_DIR").expect("DIAG_DIR"));
        let ctx = egui::Context::default();
        let mut h = Harness {
            ctx: ctx.clone(),
            app: ScanDiskApp::with_prefs(Some(dir), Tab::Tree, &ctx, Prefs::default(), false),
            time: 0.0,
            size: Vec2::new(900.0, 600.0),
        };
        while h.app.busy() {
            h.frame(vec![]);
            std::thread::sleep(Duration::from_millis(20));
        }
        h.frame(vec![]);
        h.app.display.basis = SizeKind::Logical;
        let entries = h.session().tree.lock().expect("arbre").len();
        let cases: [(&str, Tab, bool); 4] = [
            ("Arborescence", Tab::Tree, false),
            ("Arborescence et carte", Tab::Tree, true),
            ("Types", Tab::Types, false),
            ("Nettoyage", Tab::Cleanup, false),
        ];
        for (name, tab, treemap) in cases {
            {
                let session = h.app.session.as_mut().expect("session");
                session.tab = tab;
                session.show_treemap = treemap;
                session.show_chart = true;
            }
            h.size = Vec2::new(900.0, 600.0);
            for _ in 0..3 {
                h.frame(vec![]);
            }
            let mut frames = Vec::new();
            for step in 0..60u16 {
                h.size = Vec2::new(
                    900.0 + f32::from(step) * 15.0,
                    600.0 + f32::from(step) * 7.0,
                );
                let start = Instant::now();
                h.time += 0.016;
                let raw = RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, h.size)),
                    time: Some(h.time),
                    ..Default::default()
                };
                let app = &mut h.app;
                let mut output = h.ctx.run_ui(raw, |ui| app.frame_ui(ui));
                output.textures_delta.clear();
                let meshes = h.ctx.tessellate(output.shapes, output.pixels_per_point);
                frames.push((start.elapsed(), meshes.len()));
            }
            let total: Duration = frames.iter().map(|f| f.0).sum();
            let max = frames.iter().map(|f| f.0).max().unwrap_or_default();
            eprintln!(
                "MESURE {name} : {entries} entrées, 60 images en agrandissant, moyenne {:?}, max {:?}",
                total / 60,
                max
            );
        }
    }

    mod programs_screen {
        use super::*;
        use crate::programs_view::Backend;
        use scandisk_core::leftovers::{Leftover, Reason, StillInstalled};
        use scandisk_core::platform::FileId;
        use scandisk_core::programs::{
            EntryId, EntryState, ProgramList, RawEntry, RawList, Source,
        };
        use scandisk_core::uninstall::{
            Guarded, MsiContext, MsiState, Outcome, Refusal, Rights, System,
        };
        use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

        /// Windows factice : une entrée par programme, retirée par `gone`.
        struct Fake {
            gone: &'static AtomicBool,
            launches: &'static AtomicUsize,
            outcome: Outcome,
        }

        fn raw(name: &str, publisher: &str, folder: &str, kib: u32) -> (EntryId, RawEntry) {
            let id = EntryId {
                source: Source::Machine64,
                key: name.to_string(),
            };
            let entry = RawEntry {
                display_name: Some(name.to_string()),
                display_version: Some("1.2".into()),
                publisher: Some(publisher.to_string()),
                install_date: Some("20250418".into()),
                install_location: Some(folder.to_string()),
                estimated_size: Some(kib),
                uninstall_string: Some(format!(r#""{folder}\unins000.exe""#)),
                ..RawEntry::default()
            };
            (id, entry)
        }

        fn entries() -> Vec<(EntryId, RawEntry)> {
            let mut silent = raw("Muet", "Lambda", r"D:\Muet", 10);
            silent.1.uninstall_string = Some(r#""D:\Muet\u.exe" /S"#.into());
            vec![
                raw("Beta", "Lambda", r"C:\Program Files\Beta", 1),
                raw("Alpha", "Omega", r"D:\Alpha", 2048),
                silent,
            ]
        }

        fn list_of(entries: Vec<(EntryId, RawEntry)>) -> ProgramList {
            let mut list = ProgramList::new(RawList {
                entries,
                ..RawList::default()
            });
            list.locate(|path| Some(path.to_path_buf()));
            list
        }

        impl System for Fake {
            fn rights(&self) -> Rights {
                Rights::Normal
            }

            fn entry(&self, id: &EntryId) -> EntryState {
                let found = entries().into_iter().find(|(known, _)| known == id);
                match found.filter(|_| !self.gone.load(Ordering::SeqCst)) {
                    Some((_, entry)) => EntryState::Present(Box::new(entry)),
                    None => EntryState::Absent,
                }
            }

            fn msi(&self, _product: &str, _context: MsiContext) -> MsiState {
                MsiState::NotInstalled
            }

            fn msiexec(&self) -> Option<PathBuf> {
                None
            }

            fn guard(&self, path: &Path) -> Result<Guarded, Refusal> {
                Ok(Guarded {
                    path: path.to_path_buf(),
                    id: FileId {
                        volume: 1,
                        index: 1,
                    },
                    hold: Box::new(()),
                })
            }

            fn run_msi(&self, _msiexec: &Path, _product: &str) -> Outcome {
                Outcome::Unconfirmed
            }

            fn run_exe(&self, _file: &Guarded, _argument: Option<&str>) -> Outcome {
                self.launches.fetch_add(1, Ordering::SeqCst);
                self.outcome.clone()
            }

            fn run_relay(&self, _arguments: &str) -> Outcome {
                Outcome::Unconfirmed
            }
        }

        fn read_all() -> ProgramList {
            list_of(entries())
        }

        /// Interface sur `dir`, analysé comme s'il était C:\Program Files.
        fn open(dir: &Path, system: Fake, read: fn() -> ProgramList) -> Harness {
            let mut h = Harness::new(dir);
            h.session()
                .lock()
                .set_root_real(Some(PathBuf::from(r"C:\Program Files")));
            h.app.programs_available = true;
            // Sous Windows, l'application a déjà lu les vrais programmes du poste.
            h.app.programs = ProgramsView::default();
            h.app.programs.backend = Backend {
                system: Arc::new(system),
                read,
                measure: |path, _| (path == Path::new(r"D:\Alpha")).then_some(3 << 30),
                remaining: |_, _| Some((PathBuf::from(r"C:\Program Files\Beta"), 5 << 20)),
                suggest: |_, _| {
                    Some(vec![Leftover {
                        path: PathBuf::from(r"C:\ProgramData\Lambda"),
                        reason: Reason::Publisher,
                        still_installed: StillInstalled::SamePublisher(vec!["Muet".into()]),
                    }])
                },
            };
            let ctx = h.ctx.clone();
            h.app.programs.refresh(&ctx);
            wait_until(&mut h, |h| h.app.programs.list().is_some());
            h
        }

        fn wait_until(h: &mut Harness, done: impl Fn(&Harness) -> bool) {
            for _ in 0..2000 {
                h.frame(vec![]);
                if done(h) {
                    return;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            panic!("attente trop longue");
        }

        /// Attend que `label` soit affiché.
        fn wait_text(h: &mut Harness, label: &str) -> Pos2 {
            for _ in 0..2000 {
                if let Some(center) = h.text_center(label) {
                    return center;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            panic!("jamais affiché : {label} ; {:?}", h.shown_texts());
        }

        fn click_uninstall(h: &mut Harness, name: &str) {
            h.frame(vec![]);
            let button = h
                .app
                .programs
                .buttons
                .iter()
                .find(|(shown, _)| shown == name)
                .map(|(_, rect)| rect.center())
                .expect("ligne affichée");
            h.click(button, PointerButton::Primary);
        }

        #[test]
        fn programs_are_listed_with_their_measured_or_declared_size() {
            static GONE: AtomicBool = AtomicBool::new(false);
            static LAUNCHES: AtomicUsize = AtomicUsize::new(0);
            let dir = sample_dir("programmes-liste");
            let system = Fake {
                gone: &GONE,
                launches: &LAUNCHES,
                outcome: Outcome::Started,
            };
            let mut h = open(&dir, system, read_all);
            let nav = h.text_center(text::GUI_NAV_PROGRAMS.get());
            h.click(
                nav.expect("entrée de la barre latérale"),
                PointerButton::Primary,
            );
            assert!(h.app.programs.open);
            wait_text(&mut h, "3,0 Gio");
            let texts = h.shown_texts();
            // Beta est dans l'analyse, Alpha est mesuré sur le disque, Muet est illisible.
            let beta = h.id_of("Beta");
            let beta = h.session().lock().get(beta).allocated;
            for expected in [
                format_size(beta, UnitSystem::Binary),
                "10,0 Kio (estimation)".to_string(),
                "Omega".to_string(),
                "18 avr. 2025".to_string(),
            ] {
                assert!(texts.contains(&expected), "{expected} dans {texts:?}");
            }
            let order = |h: &Harness| -> Vec<String> {
                let rows = h.app.programs.buttons.iter();
                rows.map(|(name, _)| name.clone()).collect()
            };
            assert_eq!(order(&h)[0], "Alpha", "le plus gros d'abord");
            let header = h.text_center(text::GUI_COL_NAME.get()).expect("en-tête");
            h.click(header, PointerButton::Primary);
            assert_eq!(order(&h), ["Alpha", "Beta", "Muet"]);
            h.click(header, PointerButton::Primary);
            assert_eq!(order(&h), ["Muet", "Beta", "Alpha"]);
            // La recherche porte aussi sur l'éditeur.
            let search = h.text_center(text::PROGRAMS_SEARCH.get()).expect("champ");
            h.click(search, PointerButton::Primary);
            h.frame(vec![Event::Text("lambda".into())]);
            h.frame(vec![]);
            assert_eq!(order(&h), ["Muet", "Beta"]);
            h.frame(vec![Event::Text("zz".into())]);
            assert!(h.text_center(text::PROGRAMS_NO_MATCH.get()).is_some());
            // Un écran de l'analyse remplace « Programmes ».
            let types = h.text_center(text::GUI_NAV_TYPES.get()).expect("Types");
            h.click(types, PointerButton::Primary);
            assert!(!h.app.programs.open);
            assert_eq!(h.session().tab, Tab::Types);
            fs::remove_dir_all(&dir).expect("nettoyage");
        }

        /// Le bouton de chaque programme garde son texte sur une ligne.
        #[test]
        fn the_uninstall_button_stays_on_one_line() {
            static GONE: AtomicBool = AtomicBool::new(false);
            static LAUNCHES: AtomicUsize = AtomicUsize::new(0);
            let dir = sample_dir("programmes-bouton");
            let system = Fake {
                gone: &GONE,
                launches: &LAUNCHES,
                outcome: Outcome::Started,
            };
            let mut h = open(&dir, system, read_all);
            h.app.programs.open = true;
            for size in [Vec2::new(1100.0, 700.0), Vec2::new(760.0, 420.0)] {
                h.size = size;
                h.frame(vec![]);
                h.frame(vec![]);
                let label = h.text_rect(text::UNINSTALL_BUTTON.get()).expect("bouton");
                let button = h.app.programs.buttons.last().expect("ligne").1;
                assert!(label.height() < 20.0, "{size:?} : {label:?}");
                let inside = button.x_range().contains(label.left())
                    && button.x_range().contains(label.right());
                assert!(inside, "{size:?} : {label:?} dans {button:?}");
            }
            fs::remove_dir_all(&dir).expect("nettoyage");
        }

        #[test]
        fn a_program_is_uninstalled_after_a_confirmation_then_checked() {
            static GONE: AtomicBool = AtomicBool::new(false);
            static LAUNCHES: AtomicUsize = AtomicUsize::new(0);
            fn read() -> ProgramList {
                let mut entries = entries();
                if GONE.load(Ordering::SeqCst) {
                    entries.remove(0);
                }
                list_of(entries)
            }
            let dir = sample_dir("programmes-lancement");
            let system = Fake {
                gone: &GONE,
                launches: &LAUNCHES,
                outcome: Outcome::Started,
            };
            let mut h = open(&dir, system, read);
            h.app.programs.open = true;
            let title = text::UNINSTALL_TITLE.fill("Beta");

            // Annuler a le focus : Entrée ne lance rien.
            let maybe_open = text::UNINSTALL_MAY_BE_OPEN.fill("Beta");
            click_uninstall(&mut h, "Beta");
            wait_text(&mut h, &title);
            assert!(h.text_center(&maybe_open).is_none());
            assert!(
                h.text_center("\"C:\\Program Files\\Beta\\unins000.exe\"")
                    .is_some(),
                "commande exacte affichée"
            );
            h.key(Key::Enter);
            assert!(h.text_center(&title).is_none(), "fermée");
            assert_eq!(LAUNCHES.load(Ordering::SeqCst), 0);

            click_uninstall(&mut h, "Beta");
            wait_text(&mut h, &title);
            // Un refus précédent ne reste pas affiché à côté de « lancé ».
            let cancelled = text::UNINSTALL_CANCELLED.fill("Beta");
            h.app.message = Some(Message {
                text: cancelled.clone(),
                error: false,
                failure: None,
            });
            let run = h.text_center(text::UNINSTALL_RUN.get()).expect("bouton");
            h.click(run, PointerButton::Primary);
            wait_text(&mut h, &text::UNINSTALL_STARTED.fill("Beta"));
            assert!(h.text_center(&cancelled).is_none());
            assert_eq!(LAUNCHES.load(Ordering::SeqCst), 1);
            wait_text(&mut h, &text::UNINSTALL_STILL_THERE.fill("Beta"));

            // Pas de seconde désinstallation tant que la première n'est pas réglée.
            click_uninstall(&mut h, "Alpha");
            assert!(
                h.text_center(&text::UNINSTALL_TITLE.fill("Alpha"))
                    .is_none()
            );

            // La même peut être relancée : son désinstalleur a pu être annulé, mais il est
            // peut-être encore ouvert, même quand son panneau est fermé.
            click_uninstall(&mut h, "Beta");
            wait_text(&mut h, &title);
            assert!(h.text_center(&maybe_open).is_some());
            h.key(Key::Escape);
            assert_eq!(LAUNCHES.load(Ordering::SeqCst), 1);

            GONE.store(true, Ordering::SeqCst);
            wait_text(&mut h, &text::UNINSTALL_GONE.fill("Beta"));
            let texts = h.shown_texts();
            for expected in [
                r"Il reste 5,0 Mio dans C:\Program Files\Beta.",
                r"C:\ProgramData\Lambda",
                text::LEFTOVERS_PUBLISHER.get(),
                &text::LEFTOVERS_SAME_PUBLISHER.fill("Muet"),
            ] {
                assert!(
                    texts.iter().any(|t| t == expected),
                    "{expected} : {texts:?}"
                );
            }
            assert!(
                !h.app
                    .programs
                    .buttons
                    .iter()
                    .any(|(name, _)| name == "Beta")
            );
            // Le dossier n'existe plus sur le disque : il quitte l'analyse, pas son parent.
            wait_until(&mut h, |h| {
                let tree = h.session().lock();
                !tree
                    .descendants(NodeId::ROOT)
                    .any(|id| tree.get(id).name() == "Beta")
            });
            assert!(h.has_path(&dir.join("alpha")));
            assert!(dir.join("Beta").exists(), "ScanDisk n'a rien supprimé");
            assert_eq!(LAUNCHES.load(Ordering::SeqCst), 1);
            fs::remove_dir_all(&dir).expect("nettoyage");
        }

        #[test]
        fn a_refused_uninstaller_leads_to_the_settings() {
            static GONE: AtomicBool = AtomicBool::new(false);
            static LAUNCHES: AtomicUsize = AtomicUsize::new(0);
            let dir = sample_dir("programmes-refus");
            let system = Fake {
                gone: &GONE,
                launches: &LAUNCHES,
                outcome: Outcome::Cancelled,
            };
            let mut h = open(&dir, system, read_all);
            h.app.programs.open = true;
            click_uninstall(&mut h, "Muet");
            wait_text(&mut h, text::UNINSTALL_UNSUPPORTED.get());
            assert!(h.text_center(text::UNINSTALL_OPEN_SETTINGS.get()).is_some());
            assert!(h.text_center(text::UNINSTALL_RUN.get()).is_none());
            h.key(Key::Escape);
            assert_eq!(LAUNCHES.load(Ordering::SeqCst), 0);

            // Invite de Windows refusée : message, sans suivi.
            click_uninstall(&mut h, "Alpha");
            let run = wait_text(&mut h, text::UNINSTALL_RUN.get());
            h.click(run, PointerButton::Primary);
            wait_text(&mut h, &text::UNINSTALL_CANCELLED.fill("Alpha"));
            assert!(h.text_center(text::UNINSTALL_CHECK.get()).is_none());
            fs::remove_dir_all(&dir).expect("nettoyage");
        }

        #[test]
        fn a_folder_of_the_scan_offers_to_uninstall_its_program() {
            static GONE: AtomicBool = AtomicBool::new(false);
            static LAUNCHES: AtomicUsize = AtomicUsize::new(0);
            let dir = sample_dir("programmes-dossier");
            let system = Fake {
                gone: &GONE,
                launches: &LAUNCHES,
                outcome: Outcome::Started,
            };
            let mut h = open(&dir, system, read_all);
            let label = text::UNINSTALL_NAMED.fill("Beta");
            let alpha = h.row_rect("alpha").center();
            h.click(alpha, PointerButton::Secondary);
            assert!(h.text_center(&label).is_none(), "autre dossier");
            h.key(Key::Escape);
            let beta = h.row_rect("Beta").center();
            h.click(beta, PointerButton::Secondary);
            let entry = h.text_center(&label).expect("proposé au clic droit");
            h.click(entry, PointerButton::Primary);
            wait_text(&mut h, &text::UNINSTALL_TITLE.fill("Beta"));
            h.key(Key::Escape);
            assert_eq!(LAUNCHES.load(Ordering::SeqCst), 0);

            // Avertissement avant la corbeille : le programme est nommé. Un programme que
            // ScanDisk ne désinstallerait pas garde le conseil général.
            h.app.programs.open = false;
            h.app.trash_request = Some(h.id_of("Beta"));
            let named = text::GUI_TRASH_INSTALLED_WARNING.fill("Beta");
            wait_text(&mut h, &named);
            h.key(Key::Escape);
            h.app.trash_request = Some(h.id_of("alpha"));
            wait_text(&mut h, text::GUI_TRASH_PROGRAM_WARNING.get());
            h.key(Key::Escape);

            // Analyse rouverte : rien à désinstaller.
            h.app.session.as_mut().expect("session").loaded_from = Some(dir.join("x.scandisk"));
            h.frame(vec![]);
            let beta = h.row_rect("Beta").center();
            h.click(beta, PointerButton::Secondary);
            assert!(h.text_center(&label).is_none());
            fs::remove_dir_all(&dir).expect("nettoyage");
        }

        #[test]
        fn the_screen_opens_without_a_scan_and_leads_back_home() {
            static GONE: AtomicBool = AtomicBool::new(false);
            static LAUNCHES: AtomicUsize = AtomicUsize::new(0);
            let dir = sample_dir("programmes-accueil");
            let system = Fake {
                gone: &GONE,
                launches: &LAUNCHES,
                outcome: Outcome::Started,
            };
            let mut h = open(&dir, system, read_all);
            h.app.session = None;
            h.app.show_programs(true);
            wait_text(&mut h, "Alpha");
            let home = h.text_center(text::GUI_NAV_HOME.get()).expect("Accueil");
            h.click(home, PointerButton::Primary);
            assert!(!h.app.programs.open);
            // Ailleurs que sous Windows, l'écran n'existe pas.
            h.app.programs_available = false;
            h.app.show_programs(true);
            assert!(!h.app.programs.open);
            assert!(h.text_center(text::GUI_NAV_PROGRAMS.get()).is_none());
            fs::remove_dir_all(&dir).expect("nettoyage");
        }

        /// Le panneau fermé libère les autres programmes, pas l'avertissement.
        #[test]
        fn an_uninstaller_left_open_is_mentioned_before_the_next_one() {
            static GONE: AtomicBool = AtomicBool::new(false);
            static LAUNCHES: AtomicUsize = AtomicUsize::new(0);
            let dir = sample_dir("programmes-ouvert");
            let system = Fake {
                gone: &GONE,
                launches: &LAUNCHES,
                outcome: Outcome::Started,
            };
            let mut h = open(&dir, system, read_all);
            h.app.programs.open = true;
            click_uninstall(&mut h, "Beta");
            let run = wait_text(&mut h, text::UNINSTALL_RUN.get());
            h.click(run, PointerButton::Primary);
            let started = text::UNINSTALL_STARTED.fill("Beta");
            wait_text(&mut h, &started);
            let check = wait_text(&mut h, text::UNINSTALL_CHECK.get());
            // La croix est à droite de « Vérifier le résultat ».
            for step in 0..40 {
                if h.text_center(&started).is_some() {
                    let close = check + egui::vec2(60.0 + 4.0 * step as f32, 0.0);
                    h.click(close, PointerButton::Primary);
                }
            }
            assert!(h.text_center(&started).is_none(), "panneau fermé");
            click_uninstall(&mut h, "Alpha");
            wait_text(&mut h, &text::UNINSTALL_TITLE.fill("Alpha"));
            let maybe_open = text::UNINSTALL_MAY_BE_OPEN.fill("Beta");
            assert!(h.text_center(&maybe_open).is_some());
            h.key(Key::Enter);
            assert_eq!(LAUNCHES.load(Ordering::SeqCst), 1);

            // Beaucoup d'avertissements dans une petite fenêtre : les boutons restent visibles.
            let (id, _) = h.app.programs.launched[0].clone();
            let long = |i: usize| format!("Programme au nom très long numéro {i} ").repeat(4);
            h.app.programs.launched = (0..12).map(|i| (id.clone(), long(i))).collect();
            h.size = Vec2::new(760.0, 420.0);
            click_uninstall(&mut h, "Alpha");
            wait_text(&mut h, &text::UNINSTALL_TITLE.fill("Alpha"));
            // La fenêtre prend sa taille en quelques images.
            for _ in 0..5 {
                h.frame(vec![]);
            }
            let first = text::UNINSTALL_MAY_BE_OPEN.fill(long(0));
            assert!(h.text_center(&first).is_some());
            let screen = Rect::from_min_size(Pos2::ZERO, h.size);
            for button in [&text::UNINSTALL_RUN, &text::GUI_CANCEL] {
                let center = h.text_center(button.get()).expect("bouton");
                assert!(screen.shrink(12.0).contains(center), "{center:?}");
            }
            let cancel = h.text_center(text::GUI_CANCEL.get()).expect("Annuler");
            h.click(cancel, PointerButton::Primary);
            assert!(
                h.text_center(&text::UNINSTALL_TITLE.fill("Alpha"))
                    .is_none()
            );
            assert_eq!(LAUNCHES.load(Ordering::SeqCst), 1);
            fs::remove_dir_all(&dir).expect("nettoyage");
        }

        #[test]
        fn a_list_without_the_users_own_programs_says_so() {
            let dir = sample_dir("programmes-compte");
            let mut h = Harness::new(&dir);
            h.app.programs_available = true;
            h.app.programs.backend.read = || {
                let mut list = list_of(entries());
                list.other_account = true;
                list.incomplete = true;
                list
            };
            let ctx = h.ctx.clone();
            h.app.programs.refresh(&ctx);
            h.app.show_programs(true);
            wait_text(&mut h, text::PROGRAMS_OTHER_ACCOUNT.get());
            assert!(h.text_center(text::PROGRAMS_INCOMPLETE.get()).is_some());
            fs::remove_dir_all(&dir).expect("nettoyage");
        }
    }

    /// Vide de la corbeille ce que le test y a mis (fichiers de test uniquement).
    fn purge_from_trash(dir: &Path) {
        #[cfg(all(unix, not(target_os = "macos")))]
        if let Ok(items) = trash::os_limited::list() {
            let ours: Vec<_> = items
                .into_iter()
                .filter(|i| i.original_parent.starts_with(dir))
                .collect();
            let _ = trash::os_limited::purge_all(ours);
        }
        #[cfg(not(all(unix, not(target_os = "macos"))))]
        let _ = dir;
    }
}
