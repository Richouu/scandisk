//! Écran « Programmes » (Windows) : programmes installés et leur place, puis lancement du
//! désinstalleur déclaré par un programme, suivi et bilan. ScanDisk ne supprime rien ici : les
//! dossiers restants ou suggérés s'ouvrent dans le gestionnaire de fichiers, sans plus.

use std::cmp::Ordering;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crossbeam_channel::Receiver;
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Vec2};
use scandisk_core::leftovers::{self, Leftover, Reason, StillInstalled};
use scandisk_core::platform::NativeSystem;
use scandisk_core::programs::{self, EntryId, EntryState, Program, ProgramList, ProgramSize};
use scandisk_core::text::{self, COLON};
use scandisk_core::uninstall::{self, Outcome, Prepared, Refusal, Rights, System};
use scandisk_core::{CancelToken, Tree, UnitSystem, format_size};

use crate::file_list::row_background;
use crate::fonts::{Weight, Weighted};
use crate::icons::{self, Icon};
use crate::palette::Palette;
use crate::view::{HEADER_HEIGHT, empty_state, sort_arrow};
use crate::widgets::{
    FIELD, card, card_rest, dialog_buttons, field, focus, follow_focus, modal, row,
};
use crate::{actions, format, style};

/// Hauteur d'une ligne : elle contient un bouton.
const ROW: f32 = 36.0;
/// Marge de chaque côté du bouton « Désinstaller… ».
const ACTION_GAP: f32 = 8.0;
/// Largeur minimale du nom.
const NAME_MIN: f32 = 200.0;
/// Hauteur maximale de la liste des dossiers suggérés.
const LEFTOVERS_HEIGHT: f32 = 220.0;
/// Délai entre deux relectures de l'entrée après un lancement.
const CHECK_EVERY: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Column {
    Name,
    Publisher,
    Version,
    Installed,
    Size,
}

const COLUMNS: [(Column, &text::Tr, f32); 5] = [
    (Column::Name, &text::GUI_COL_NAME, 0.0),
    (Column::Publisher, &text::PROGRAMS_PUBLISHER, 180.0),
    (Column::Version, &text::GUI_VERSION, 110.0),
    (Column::Installed, &text::PROGRAMS_INSTALLED, 110.0),
    (Column::Size, &text::GUI_COL_SIZE, 160.0),
];
/// Colonnes masquées, dans cet ordre, quand le nom n'a plus sa largeur minimale.
const OPTIONAL: [Column; 3] = [Column::Version, Column::Installed, Column::Publisher];

/// Ce que l'écran demande au moteur, remplaçable dans les tests.
#[derive(Clone)]
pub struct Backend {
    pub system: Arc<dyn System>,
    pub read: fn() -> ProgramList,
    pub measure: fn(&Path, &CancelToken) -> Option<u64>,
    pub remaining: fn(&Program, &ProgramList) -> Option<(PathBuf, u64)>,
    pub suggest: fn(&Program, &ProgramList) -> Option<Vec<Leftover>>,
}

impl Default for Backend {
    fn default() -> Backend {
        Backend {
            system: Arc::new(NativeSystem),
            read: ProgramList::read,
            measure: programs::measure,
            remaining: programs::remaining,
            suggest: leftovers::suggest,
        }
    }
}

/// À traiter par l'application.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProgramsEvent {
    Message {
        text: String,
        error: bool,
    },
    /// Un désinstalleur vient d'être lancé : le message précédent ne vaut plus.
    Launched,
    /// Un programme n'est plus installé : son dossier a pu changer ou disparaître.
    Removed(PathBuf),
}

/// Mesure des dossiers d'installation en cours.
struct Measure {
    results: Receiver<(EntryId, Option<u64>)>,
    cancel: CancelToken,
}

/// Contrôle d'une commande, avec les désinstalleurs peut-être encore ouverts.
type Preparation = (Result<Prepared, Refusal>, Vec<(EntryId, String)>);

/// Où en est la désinstallation demandée.
#[derive(Default)]
enum Step {
    #[default]
    None,
    Preparing(String, Receiver<Preparation>),
    Refused(String, Refusal),
    /// Confirmation ouverte ; le programme de la liste, puis la commande contrôlée.
    Confirm(Box<Program>, Box<Prepared>),
    Launching(Box<Program>, Receiver<Outcome>),
}

/// Ce que montre une relecture après le lancement.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Found {
    Present,
    Unreadable,
    Gone {
        remaining: Option<(PathBuf, u64)>,
        /// `None` : impossible de savoir si d'autres programmes s'en servent.
        leftovers: Option<Vec<(Leftover, Option<u64>)>>,
    },
}

/// Suivi d'un désinstalleur lancé.
struct Follow {
    program: Program,
    /// Windows a confirmé le démarrage.
    started: bool,
    found: Option<Found>,
    check: Option<Receiver<(Found, Option<ProgramList>)>>,
    /// Prochaine relecture automatique ; `None` une fois le bilan stable.
    next: Option<Instant>,
}

pub struct ProgramsView {
    /// Écran affiché à la place de l'analyse.
    pub open: bool,
    pub backend: Backend,
    list: Option<Arc<ProgramList>>,
    reading: Option<Receiver<(ProgramList, Rights)>>,
    /// Droits de ScanDisk à la dernière lecture.
    rights: Rights,
    /// Tailles mesurées ; `None` : dossier illisible.
    sizes: HashMap<EntryId, Option<u64>>,
    measure: Option<Measure>,
    query: String,
    /// Le champ de recherche doit prendre le clavier (Ctrl + F).
    pub focus_search: bool,
    sort: Column,
    descending: bool,
    selected: Option<EntryId>,
    step: Step,
    /// La confirmation vient de s'ouvrir : « Annuler » prend le focus.
    fresh: bool,
    follow: Option<Follow>,
    /// Désinstalleurs déjà lancés dont le programme était encore dans la liste : ScanDisk ne voit
    /// pas s'ils sont fermés.
    pub(crate) launched: Vec<(EntryId, String)>,
    /// Boutons « Désinstaller… » visibles au dernier affichage (tests).
    pub(crate) buttons: Vec<(String, Rect)>,
}

impl Default for ProgramsView {
    fn default() -> ProgramsView {
        ProgramsView {
            open: false,
            backend: Backend::default(),
            list: None,
            reading: None,
            rights: Rights::Elevated,
            sizes: HashMap::new(),
            measure: None,
            query: String::new(),
            focus_search: false,
            sort: Column::Size,
            descending: true,
            selected: None,
            step: Step::None,
            fresh: false,
            follow: None,
            launched: Vec::new(),
            buttons: Vec::new(),
        }
    }
}

/// Lance `work` dans un thread ; le résultat arrive par le canal, puis l'écran se redessine.
pub(crate) fn in_background<T: Send + 'static>(
    ctx: &egui::Context,
    work: impl FnOnce() -> T + Send + 'static,
) -> Receiver<T> {
    let (tx, rx) = crossbeam_channel::bounded(1);
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let _ = tx.send(work());
        ctx.request_repaint();
    });
    rx
}

/// Relit l'entrée et, si elle a disparu, dresse le bilan.
fn check(backend: &Backend, program: &Program) -> (Found, Option<ProgramList>) {
    match backend.system.entry(&program.id) {
        EntryState::Present(_) => (Found::Present, None),
        EntryState::Unreadable => (Found::Unreadable, None),
        EntryState::Absent => {
            let list = (backend.read)();
            let leftovers = (backend.suggest)(program, &list).map(|found| {
                found
                    .into_iter()
                    .map(|leftover| {
                        let size = (backend.measure)(&leftover.path, &CancelToken::default());
                        (leftover, size)
                    })
                    .collect()
            });
            let remaining = (backend.remaining)(program, &list);
            (
                Found::Gone {
                    remaining,
                    leftovers,
                },
                Some(list),
            )
        }
    }
}

impl ProgramsView {
    /// Relit la liste des programmes.
    pub fn refresh(&mut self, ctx: &egui::Context) {
        let backend = self.backend.clone();
        self.reading = Some(in_background(ctx, move || {
            ((backend.read)(), backend.system.rights())
        }));
        self.stop_measure();
        self.sizes.clear();
    }

    /// Programmes installés, une fois lus.
    pub fn list(&self) -> Option<Arc<ProgramList>> {
        self.list.clone()
    }

    /// Premier programme installé dans `folder` (chemin final) ou au-dessus que ScanDisk
    /// proposerait de désinstaller.
    pub fn uninstallable_at(&self, folder: &Path) -> Option<String> {
        let list = self.list.as_deref()?;
        list.at(folder)
            .into_iter()
            .find(|program| uninstall::declared(program, self.rights).is_ok())
            .map(|program| program.name.clone())
    }

    /// Programme dont le désinstalleur est encore suivi.
    fn followed(&self) -> Option<&Program> {
        let follow = self.follow.as_ref()?;
        (follow.next.is_some() || follow.check.is_some()).then_some(&follow.program)
    }

    /// Une désinstallation à la fois. Celle d'un programme encore dans la liste peut être
    /// relancée : son désinstalleur a pu être annulé, ce que ScanDisk ne voit pas. La
    /// confirmation demande alors de vérifier qu'il est fermé.
    fn can_request(&self, id: &EntryId) -> bool {
        let still_there = || {
            let found = self.follow.as_ref().and_then(|f| f.found.as_ref());
            found == Some(&Found::Present)
        };
        matches!(self.step, Step::None)
            && self
                .followed()
                .is_none_or(|program| program.id == *id && still_there())
    }

    /// Contrôle la commande de `program` avant d'en demander la confirmation.
    pub fn request(&mut self, program: Program, ctx: &egui::Context) {
        self.open = true;
        if !self.can_request(&program.id) {
            return;
        }
        self.selected = Some(program.id.clone());
        let (system, id) = (Arc::clone(&self.backend.system), program.id.clone());
        let mut launched = self.launched.clone();
        let result = in_background(ctx, move || {
            launched.retain(|(id, _)| !matches!(system.entry(id), EntryState::Absent));
            (uninstall::prepare(&id, &*system), launched)
        });
        self.step = Step::Preparing(program.name, result);
    }

    fn set_list(&mut self, list: ProgramList) {
        self.list = Some(Arc::new(list));
    }

    fn stop_measure(&mut self) {
        if let Some(measure) = self.measure.take() {
            measure.cancel.cancel();
        }
    }

    /// Mesure les dossiers d'installation pas encore mesurés : dans l'analyse affichée s'ils y
    /// sont, sinon sur le disque, un par un.
    fn start_measure(&mut self, tree: Option<&Tree>, ctx: &egui::Context) {
        let Some(list) = self.list.as_deref() else {
            return;
        };
        let mut folders = Vec::new();
        for program in &list.programs {
            let Some(location) = &program.location else {
                continue;
            };
            if self.sizes.contains_key(&program.id) {
                continue;
            }
            match tree.and_then(|tree| programs::measure_in_tree(tree, location)) {
                Some(size) => {
                    self.sizes.insert(program.id.clone(), Some(size));
                }
                None => folders.push((program.id.clone(), location.clone())),
            }
        }
        if folders.is_empty() {
            return;
        }
        let (tx, results) = crossbeam_channel::unbounded();
        let cancel = CancelToken::new();
        let (measure, token, ctx) = (self.backend.measure, cancel.clone(), ctx.clone());
        std::thread::spawn(move || {
            for (id, folder) in folders {
                let size = measure(&folder, &token);
                if token.is_cancelled() || tx.send((id, size)).is_err() {
                    return;
                }
                ctx.request_repaint();
            }
        });
        self.measure = Some(Measure { results, cancel });
    }

    /// Traite les résultats des threads, à chaque image, même quand l'écran n'est pas affiché.
    pub fn poll(&mut self, ctx: &egui::Context) -> Vec<ProgramsEvent> {
        let mut events = Vec::new();
        if let Some((list, rights)) = self.reading.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.reading = None;
            self.rights = rights;
            self.set_list(list);
        }
        if let Some(measure) = &self.measure {
            self.sizes.extend(measure.results.try_iter());
            let pending = self.list.as_deref().is_some_and(|list| {
                list.programs
                    .iter()
                    .any(|p| p.location.is_some() && !self.sizes.contains_key(&p.id))
            });
            if !self.open {
                self.stop_measure();
            } else if !pending {
                self.measure = None;
            }
        }
        self.poll_step(&mut events);
        self.poll_follow(ctx, &mut events);
        events
    }

    fn poll_step(&mut self, events: &mut Vec<ProgramsEvent>) {
        self.step = match std::mem::take(&mut self.step) {
            Step::Preparing(name, rx) => match rx.try_recv() {
                Ok((Ok(prepared), launched)) => {
                    self.launched = launched;
                    // Le programme de la liste connaît son dossier final.
                    let listed = self
                        .list
                        .iter()
                        .flat_map(|list| &list.programs)
                        .find(|program| program.id == prepared.program.id)
                        .unwrap_or(&prepared.program)
                        .clone();
                    self.fresh = true;
                    Step::Confirm(Box::new(listed), Box::new(prepared))
                }
                Ok((Err(refusal), _)) => Step::Refused(name, refusal),
                Err(crossbeam_channel::TryRecvError::Empty) => Step::Preparing(name, rx),
                Err(crossbeam_channel::TryRecvError::Disconnected) => Step::None,
            },
            Step::Launching(program, rx) => match rx.try_recv() {
                Ok(outcome) => {
                    self.launched(*program, outcome, events);
                    Step::None
                }
                Err(crossbeam_channel::TryRecvError::Empty) => Step::Launching(program, rx),
                Err(crossbeam_channel::TryRecvError::Disconnected) => Step::None,
            },
            step => step,
        };
    }

    fn launched(&mut self, program: Program, outcome: Outcome, events: &mut Vec<ProgramsEvent>) {
        let message = |text: String, error| ProgramsEvent::Message { text, error };
        let started = match outcome {
            Outcome::Started => true,
            Outcome::Unconfirmed => false,
            Outcome::Cancelled => {
                events.push(message(
                    text::UNINSTALL_CANCELLED.fill(&program.name),
                    false,
                ));
                return;
            }
            Outcome::Changed => {
                events.push(message(text::UNINSTALL_CHANGED.get().to_string(), true));
                return;
            }
            Outcome::Failed(cause) => {
                let mut failure = text::UNINSTALL_FAILED.fill(&program.name);
                if !cause.trim().is_empty() {
                    failure.push_str(&format!("{COLON}{}", cause.trim()));
                }
                events.push(message(failure, true));
                return;
            }
        };
        events.push(ProgramsEvent::Launched);
        if self.launched.iter().all(|(id, _)| *id != program.id) {
            self.launched
                .push((program.id.clone(), program.name.clone()));
        }
        self.follow = Some(Follow {
            program,
            started,
            found: None,
            check: None,
            next: Some(Instant::now() + CHECK_EVERY),
        });
    }

    /// Relit l'entrée à intervalle régulier. L'entrée peut disparaître avant les fichiers : le
    /// bilan est refait jusqu'à ce que deux de suite soient identiques.
    fn poll_follow(&mut self, ctx: &egui::Context, events: &mut Vec<ProgramsEvent>) {
        let mut read = None;
        let Some(follow) = &mut self.follow else {
            return;
        };
        if let Some((found, list)) = follow.check.as_ref().and_then(|rx| rx.try_recv().ok()) {
            follow.check = None;
            read = list;
            let stable = follow.found.as_ref() == Some(&found);
            if stable && matches!(found, Found::Gone { .. }) {
                follow.next = None;
                if let Some(location) = &follow.program.location {
                    events.push(ProgramsEvent::Removed(location.clone()));
                }
            } else {
                follow.next = Some(Instant::now() + CHECK_EVERY);
            }
            follow.found = Some(found);
        }
        if let Some(next) = follow.next.filter(|_| follow.check.is_none()) {
            let now = Instant::now();
            if next <= now {
                follow.start_check(&self.backend, ctx);
            } else {
                ctx.request_repaint_after(next - now);
            }
        }
        if let Some(list) = read {
            self.set_list(list);
        }
    }

    /// Dessine l'écran. `tree` : analyse en direct terminée, pour y lire les tailles ; `busy` :
    /// une analyse tourne, rien ne peut être lancé.
    pub fn show(&mut self, ui: &mut egui::Ui, tree: Option<&Tree>, busy: bool, units: UnitSystem) {
        self.buttons.clear();
        let ctx = ui.ctx().clone();
        if self.measure.is_none() && self.reading.is_none() && !busy {
            self.start_measure(tree, &ctx);
        }
        self.controls(ui, &ctx);
        ui.add_space(8.0);
        self.follow_panel(ui, &ctx, units);
        let Some(list) = self.list.clone() else {
            empty_state(ui, Icon::Clock, text::PROGRAMS_LOADING.get(), None);
            return;
        };
        for (shown, warning) in [
            (list.incomplete, &text::PROGRAMS_INCOMPLETE),
            (list.other_account, &text::PROGRAMS_OTHER_ACCOUNT),
        ] {
            if shown {
                ui.label(RichText::new(warning.get()).color(ui.visuals().warn_fg_color));
                ui.add_space(4.0);
            }
        }
        let shown = self.sorted(&list);
        if shown.is_empty() {
            let title = if list.programs.is_empty() {
                &text::PROGRAMS_NONE
            } else {
                &text::PROGRAMS_NO_MATCH
            };
            empty_state(ui, Icon::Search, title.get(), None);
            return;
        }
        let mut requested = None;
        let inside = egui::Margin {
            left: 6,
            right: 6,
            top: 0,
            bottom: 6,
        };
        card_rest(ui, inside, |ui| {
            let widths = column_widths(ui.available_width() - action_width(ui));
            self.header(ui, &widths);
            ui.spacing_mut().item_spacing.y = 0.0;
            egui::ScrollArea::vertical()
                .id_salt("programs")
                .auto_shrink([false, false])
                .show_rows(ui, ROW, shown.len(), |ui, range| {
                    for program in shown.get(range).unwrap_or_default() {
                        if self.row(ui, program, &widths, busy, units) {
                            requested = Some((*program).clone());
                        }
                    }
                });
        });
        if let Some(program) = requested {
            self.request(program, &ctx);
        }
    }

    fn controls(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        row(ui, FIELD, |ui| {
            let search = egui::TextEdit::singleline(&mut self.query)
                .hint_text(text::PROGRAMS_SEARCH.get())
                .desired_width(260.0);
            let search = ui.add(field(search));
            if std::mem::take(&mut self.focus_search) {
                search.request_focus();
            }
            let reading = self.reading.is_some();
            if icons::button_enabled(ui, !reading, Icon::Refresh, text::GUI_HOME_REFRESH.get())
                .clicked()
            {
                self.refresh(ctx);
            }
            let waiting = match &self.step {
                Step::Preparing(..) => Some(String::new()),
                Step::Launching(program, _) => Some(text::UNINSTALL_STARTING.fill(&program.name)),
                _ => None,
            };
            if reading || self.measure.is_some() || waiting.is_some() {
                ui.spinner();
            }
            if let Some(text) = waiting {
                ui.label(text);
            }
        });
    }

    /// Place d'un programme : mesurée, sinon estimée par l'éditeur.
    fn size(&self, program: &Program) -> ProgramSize {
        program.size(self.sizes.get(&program.id).copied().flatten())
    }

    /// Programmes qui répondent à la recherche, dans l'ordre choisi.
    fn sorted<'a>(&self, list: &'a ProgramList) -> Vec<&'a Program> {
        let query = self.query.trim().to_lowercase();
        let mut shown: Vec<&Program> = list
            .programs
            .iter()
            .filter(|program| {
                let publisher = program.publisher.as_deref().unwrap_or_default();
                program.name.to_lowercase().contains(&query)
                    || publisher.to_lowercase().contains(&query)
            })
            .collect();
        let descending = self.descending;
        match self.sort {
            // La liste est déjà par nom.
            Column::Name if descending => shown.reverse(),
            Column::Name => {}
            Column::Publisher => shown.sort_by(|a, b| {
                let key = |p: &Program| p.publisher.as_ref().map(|name| name.to_lowercase());
                known_first(key(a), key(b), descending)
            }),
            Column::Version => {
                shown.sort_by(|a, b| {
                    known_first(a.version.as_ref(), b.version.as_ref(), descending)
                });
            }
            Column::Installed => {
                shown.sort_by(|a, b| known_first(a.installed, b.installed, descending));
            }
            Column::Size => {
                shown.sort_by(|a, b| self.size(a).compare(self.size(b), descending));
            }
        }
        shown
    }

    fn header(&mut self, ui: &mut egui::Ui, widths: &[f32; 5]) {
        let (rect, _) = ui.allocate_exact_size(
            Vec2::new(ui.available_width(), HEADER_HEIGHT),
            Sense::hover(),
        );
        let visuals = ui.visuals().clone();
        let painter = ui.painter_at(rect);
        painter.hline(
            rect.x_range(),
            rect.bottom() - 0.5,
            visuals.widgets.noninteractive.bg_stroke,
        );
        for ((column, label, _), cell) in COLUMNS.iter().zip(cells(rect, widths)) {
            if cell.width() == 0.0 {
                continue;
            }
            let id = ui.scope_id().with(("programs-header", *column as usize));
            let response = ui.interact(cell, id, Sense::click());
            if response.hovered() {
                let lit = cell.shrink2(Vec2::new(0.0, 4.0));
                painter.rect_filled(lit, 6.0, visuals.widgets.hovered.weak_bg_fill);
            }
            if response.clicked() {
                if self.sort == *column {
                    self.descending = !self.descending;
                } else {
                    self.sort = *column;
                    self.descending = matches!(column, Column::Size | Column::Installed);
                }
            }
            let sorted = self.sort == *column;
            let (color, weight) = if sorted {
                (visuals.text_color(), Weight::SemiBold)
            } else {
                (visuals.weak_text_color(), Weight::Medium)
            };
            let font = weight.font(style::SMALL_SIZE);
            let right = *column == Column::Size;
            let shown = cell_text(&painter, cell, label.get(), font, color, right, sorted);
            if sorted {
                let x = if right {
                    cell.right() - 12.0
                } else {
                    shown.right() + 10.0
                };
                painter.add(sort_arrow(
                    Pos2::new(x, cell.center().y),
                    self.descending,
                    color,
                ));
            }
        }
    }

    /// Une ligne ; vrai si « Désinstaller… » est demandé.
    fn row(
        &mut self,
        ui: &mut egui::Ui,
        program: &Program,
        widths: &[f32; 5],
        busy: bool,
        units: UnitSystem,
    ) -> bool {
        let (rect, response) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW), Sense::click());
        let visuals = ui.visuals().clone();
        let painter = ui.painter_at(rect);
        let selected = self.selected.as_ref() == Some(&program.id);
        painter.hline(
            rect.x_range(),
            rect.bottom() - 0.5,
            egui::Stroke::new(1.0, Palette::of(ui).hover),
        );
        row_background(&painter, rect, selected, response.hovered(), &visuals);
        let (color, weak) = (visuals.text_color(), visuals.weak_text_color());
        let font = FontId::proportional(style::BODY_SIZE);
        let size = self.size(program);
        let (size_text, size_hint) = match size {
            ProgramSize::Measured(bytes) => (
                format_size(bytes, units),
                program
                    .location
                    .as_ref()
                    .map(|folder| text::PROGRAMS_MEASURED.fill(folder.display())),
            ),
            ProgramSize::Declared(bytes) => (
                text::PROGRAMS_ESTIMATE.fill(format_size(bytes, units)),
                Some(text::PROGRAMS_ESTIMATE_HINT.get().to_string()),
            ),
            ProgramSize::Unknown => (text::PROGRAMS_UNKNOWN_SIZE.get().to_string(), None),
        };
        for ((column, _, _), cell) in COLUMNS.iter().zip(cells(rect, widths)) {
            if cell.width() == 0.0 {
                continue;
            }
            let publisher = program.publisher.as_deref().unwrap_or_default();
            let version = program.version.as_deref().unwrap_or_default();
            match column {
                Column::Name => cell_text(
                    &painter,
                    cell,
                    &program.name,
                    Weight::Medium.font(style::BODY_SIZE),
                    color,
                    false,
                    false,
                ),
                Column::Publisher => {
                    cell_text(&painter, cell, publisher, font.clone(), weak, false, false)
                }
                Column::Version => {
                    cell_text(&painter, cell, version, font.clone(), weak, false, false)
                }
                Column::Installed => {
                    let date = program.installed.map(format::day).unwrap_or_default();
                    cell_text(&painter, cell, &date, font.clone(), weak, false, false)
                }
                Column::Size => {
                    let color = match size {
                        ProgramSize::Measured(_) => color,
                        _ => weak,
                    };
                    cell_text(&painter, cell, &size_text, font.clone(), color, true, false)
                }
            };
        }
        let enabled = !busy && self.can_request(&program.id);
        let blocked = self
            .followed()
            .filter(|followed| followed.id != program.id)
            .map(|followed| text::UNINSTALL_ONE_AT_A_TIME.fill(&followed.name));
        let action = Rect::from_min_max(
            Pos2::new(
                rect.right() - action_width(ui) + ACTION_GAP,
                rect.top() + 4.0,
            ),
            Pos2::new(rect.right() - ACTION_GAP, rect.bottom() - 5.0),
        );
        let mut requested = ui
            .add_enabled_ui(enabled, |ui| {
                ui.spacing_mut().button_padding.y = 4.0;
                let button = ui.put(action, egui::Button::new(text::UNINSTALL_BUTTON.get()));
                match blocked {
                    Some(reason) => button.on_disabled_hover_text(reason),
                    None => button,
                }
            })
            .inner
            .clicked();
        self.buttons.push((program.name.clone(), action));
        if response.clicked() || response.secondary_clicked() {
            self.selected = Some(program.id.clone());
        }
        let hint = size_hint.map_or_else(
            || program.name.clone(),
            |s| format!("{}\n{s}", program.name),
        );
        response.on_hover_text(hint).context_menu(|ui| {
            if let Some(folder) = &program.location
                && icons::button(ui, Icon::Reveal, text::GUI_MENU_REVEAL.get()).clicked()
            {
                actions::reveal(folder);
                ui.close();
            }
            if icons::button_enabled(ui, enabled, Icon::Package, text::UNINSTALL_BUTTON.get())
                .clicked()
            {
                requested = true;
                ui.close();
            }
        });
        requested
    }

    /// Suivi du désinstalleur lancé, au-dessus de la liste.
    fn follow_panel(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, units: UnitSystem) {
        let Some(follow) = &mut self.follow else {
            return;
        };
        let name = &follow.program.name;
        let (mut close, mut again) = (false, false);
        card(ui).inner_margin(14).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    close =
                        icons::icon_button(ui, Icon::Close, text::GUI_NEWS_CLOSE.get()).clicked();
                    again = icons::button_enabled(
                        ui,
                        follow.check.is_none(),
                        Icon::Refresh,
                        text::UNINSTALL_CHECK.get(),
                    )
                    .clicked();
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        let started = if follow.started {
                            &text::UNINSTALL_STARTED
                        } else {
                            &text::UNINSTALL_UNCONFIRMED
                        };
                        ui.add(egui::Label::new(started.fill(name)).wrap());
                    });
                });
            });
            let state = match &follow.found {
                None => return,
                Some(Found::Present) => &text::UNINSTALL_STILL_THERE,
                Some(Found::Unreadable) => &text::UNINSTALL_UNREADABLE,
                Some(Found::Gone { .. }) => &text::UNINSTALL_GONE,
            };
            ui.label(RichText::new(state.fill(name)).semibold());
            if let Some(Found::Gone {
                remaining,
                leftovers,
            }) = &follow.found
            {
                if let Some((folder, size)) = remaining {
                    let left = text::UNINSTALL_REMAINING
                        .fill(format_size(*size, units))
                        .replacen("{}", &folder.to_string_lossy(), 1);
                    folder_line(ui, folder, &left);
                }
                if let Some(leftovers) = leftovers {
                    suggestions(ui, name, leftovers, units);
                }
            }
        });
        ui.add_space(8.0);
        if again {
            follow.start_check(&self.backend, ctx);
        }
        if close {
            self.follow = None;
        }
    }

    /// Fenêtres de confirmation et de refus, au-dessus de tout écran.
    pub fn dialogs(&mut self, ctx: &egui::Context, units: UnitSystem) {
        match &self.step {
            Step::Refused(name, refusal) => {
                let mut close = false;
                modal(ctx, "uninstall-refused", 480.0, |ui| {
                    ui.heading(name);
                    ui.add_space(6.0);
                    ui.label(refusal.label());
                    dialog_buttons(ui, |ui| {
                        let label = text::UNINSTALL_OPEN_SETTINGS.get();
                        if icons::primary(ui, Some(Icon::Settings), label).clicked() {
                            actions::open_apps_settings();
                            close = true;
                        }
                        close |= icons::wide(ui, text::GUI_NEWS_CLOSE.get()).clicked()
                            || ui.input(|i| i.key_pressed(egui::Key::Escape));
                    });
                });
                if close {
                    self.step = Step::None;
                }
            }
            Step::Confirm(program, prepared) => {
                let size = self.size(program);
                let decision = confirmation(
                    ctx,
                    program,
                    prepared,
                    size,
                    units,
                    &self.launched,
                    self.fresh,
                );
                self.fresh = false;
                match decision {
                    Some(true) => self.launch(ctx),
                    Some(false) => self.step = Step::None,
                    None => {}
                }
            }
            _ => {}
        }
    }

    fn launch(&mut self, ctx: &egui::Context) {
        let Step::Confirm(program, prepared) = std::mem::take(&mut self.step) else {
            return;
        };
        let system = Arc::clone(&self.backend.system);
        let result = in_background(ctx, move || prepared.launch(&*system));
        self.step = Step::Launching(program, result);
    }
}

impl Follow {
    fn start_check(&mut self, backend: &Backend, ctx: &egui::Context) {
        let (backend, program) = (backend.clone(), self.program.clone());
        self.check = Some(in_background(ctx, move || check(&backend, &program)));
    }
}

/// Confirmation : ce qui sera lancé, avec « Annuler » choisi par défaut.
fn confirmation(
    ctx: &egui::Context,
    program: &Program,
    prepared: &Prepared,
    size: ProgramSize,
    units: UnitSystem,
    launched: &[(EntryId, String)],
    fresh: bool,
) -> Option<bool> {
    let mut decision = None;
    modal(ctx, "uninstall-confirm", 520.0, |ui| {
        ui.heading(text::UNINSTALL_TITLE.fill(&prepared.program.name));
        ui.add_space(6.0);
        let size = match size {
            ProgramSize::Measured(bytes) => Some(format_size(bytes, units)),
            ProgramSize::Declared(bytes) => {
                Some(text::PROGRAMS_ESTIMATE.fill(format_size(bytes, units)))
            }
            ProgramSize::Unknown => None,
        };
        let details: Vec<String> = [program.publisher.clone(), program.version.clone(), size]
            .into_iter()
            .flatten()
            .collect();
        // Les boutons restent visibles, même avec beaucoup de texte dans une petite fenêtre.
        egui::ScrollArea::vertical()
            .id_salt("uninstall-details")
            .max_height((ctx.content_rect().height() - 170.0).max(40.0))
            .auto_shrink([false, true])
            .show(ui, |ui| {
                if !details.is_empty() {
                    ui.label(RichText::new(details.join(" · ")).weak());
                }
                if let Some(name) = prepared.installer_name() {
                    ui.label(text::UNINSTALL_INSTALLER_NAME.fill(name));
                }
                ui.add_space(6.0);
                ui.label(text::UNINSTALL_NOTE.get());
                ui.label(
                    RichText::new(text::UNINSTALL_NO_QUESTION.get())
                        .color(ui.visuals().warn_fg_color),
                );
                for (_, name) in launched {
                    ui.label(
                        RichText::new(text::UNINSTALL_MAY_BE_OPEN.fill(name))
                            .color(ui.visuals().warn_fg_color),
                    );
                }
                ui.add_space(6.0);
                ui.label(text::UNINSTALL_COMMAND.get());
                ui.add(egui::Label::new(RichText::new(prepared.command()).monospace()).wrap());
            });
        dialog_buttons(ui, |ui| {
            if icons::danger(ui, Icon::Package, text::UNINSTALL_RUN.get()).clicked() {
                decision = Some(true);
            }
            let cancel = icons::wide(ui, text::GUI_CANCEL.get());
            if fresh || ui.memory(|m| m.focused().is_none()) {
                focus(&cancel);
            }
            if cancel.clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                decision = Some(false);
            }
        });
    });
    decision
}

/// Dossiers au nom proche, avec la raison et les programmes qui peuvent s'en servir.
fn suggestions(
    ui: &mut egui::Ui,
    name: &str,
    leftovers: &[(Leftover, Option<u64>)],
    units: UnitSystem,
) {
    ui.add_space(6.0);
    if leftovers.is_empty() {
        ui.label(RichText::new(text::LEFTOVERS_NONE.get()).weak());
        return;
    }
    ui.label(RichText::new(text::LEFTOVERS_TITLE.fill(name)).semibold());
    ui.label(RichText::new(text::LEFTOVERS_NOTE.get()).weak());
    egui::ScrollArea::vertical()
        .id_salt("leftovers")
        .max_height(LEFTOVERS_HEIGHT)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            for (leftover, size) in leftovers {
                let path = leftover.path.to_string_lossy();
                let line = match size {
                    Some(size) => format!("{path} · {}", format_size(*size, units)),
                    None => path.into_owned(),
                };
                folder_line(ui, &leftover.path, &line);
                let reason = match leftover.reason {
                    Reason::Program => &text::LEFTOVERS_PROGRAM,
                    Reason::Publisher => &text::LEFTOVERS_PUBLISHER,
                };
                ui.label(RichText::new(reason.get()).small().weak());
                let warning = match &leftover.still_installed {
                    StillInstalled::None => continue,
                    StillInstalled::SamePublisher(names) => {
                        text::LEFTOVERS_SAME_PUBLISHER.fill(names.join(", "))
                    }
                    StillInstalled::SameName(names) => {
                        text::LEFTOVERS_SAME_NAME.fill(names.join(", "))
                    }
                };
                ui.label(
                    RichText::new(warning)
                        .small()
                        .color(ui.visuals().warn_fg_color),
                );
            }
            follow_focus(ui);
        });
}

/// Un dossier et le bouton qui l'ouvre dans le gestionnaire de fichiers.
fn folder_line(ui: &mut egui::Ui, folder: &Path, line: &str) {
    ui.horizontal(|ui| {
        if icons::icon_button(ui, Icon::Reveal, text::GUI_MENU_REVEAL.get()).clicked() {
            actions::reveal(folder);
        }
        ui.add(egui::Label::new(line).wrap());
    });
}

/// Valeurs connues dans l'ordre demandé, les inconnues à la fin dans les deux sens.
fn known_first<T: Ord>(a: Option<T>, b: Option<T>, descending: bool) -> Ordering {
    match (a, b) {
        (Some(a), Some(b)) if descending => b.cmp(&a),
        (Some(a), Some(b)) => a.cmp(&b),
        (a, b) => b.is_some().cmp(&a.is_some()),
    }
}

/// Place du bouton « Désinstaller… », sur une ligne, au bout de chaque programme.
fn action_width(ui: &egui::Ui) -> f32 {
    let font = egui::TextStyle::Button.resolve(ui.style());
    let label = text::UNINSTALL_BUTTON.get().to_owned();
    let label = ui
        .painter()
        .layout_no_wrap(label, font, Color32::PLACEHOLDER);
    (label.size().x + 2.0 * (style::BUTTON_PADDING.x + ACTION_GAP)).ceil()
}

/// Largeurs des colonnes ; une colonne masquée a une largeur nulle.
fn column_widths(room: f32) -> [f32; 5] {
    let mut widths = COLUMNS.map(|(_, _, width)| width);
    let name = |widths: &[f32; 5]| room - widths.iter().sum::<f32>();
    for hidden in OPTIONAL {
        if name(&widths) < NAME_MIN {
            widths[hidden as usize] = 0.0;
        }
    }
    widths[0] = name(&widths).max(NAME_MIN);
    widths
}

/// Cellules d'une ligne.
fn cells(row: Rect, widths: &[f32; 5]) -> [Rect; 5] {
    let mut x = row.left();
    widths.map(|width| {
        let cell = Rect::from_min_size(Pos2::new(x, row.top()), Vec2::new(width, row.height()));
        x += width;
        cell
    })
}

/// Texte d'une cellule, coupé à sa largeur. `arrow` : laisse la place de la flèche de tri.
fn cell_text(
    painter: &egui::Painter,
    cell: Rect,
    label: &str,
    font: FontId,
    color: Color32,
    right: bool,
    arrow: bool,
) -> Rect {
    let mut job = egui::text::LayoutJob::simple_singleline(label.to_owned(), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width((cell.width() - 14.0).max(0.0));
    let galley = painter.layout_job(job);
    let room = if arrow { 14.0 } else { 0.0 };
    let (anchor, align) = if right {
        (
            cell.right_center() - Vec2::new(6.0 + room, 0.0),
            Align2::RIGHT_CENTER,
        )
    } else {
        (
            cell.left_center() + Vec2::new(8.0, 0.0),
            Align2::LEFT_CENTER,
        )
    };
    let rect = align.anchor_size(anchor, galley.size());
    painter.galley(rect.min, galley, color);
    rect
}
