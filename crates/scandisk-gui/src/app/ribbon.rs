//! Bandeau à onglets (comme TreeSize) : Accueil, Affichage, Exporter, Options, Aide. Chaque
//! onglet présente des groupes de grands boutons (icône au-dessus, libellé dessous), le
//! nom du groupe en bas, séparés par un trait vertical.

use eframe::egui::{self, Align2, Color32, FontId, Sense, Vec2};
use scandisk_core::{NodeId, SizeKind, UnitSystem, platform, text};

use super::{ExportKind, ScanDiskApp, Tab, chart_folder, zoom_controls};
use crate::chart_view::ChartMode;
use crate::icons::{self, Icon};
use crate::view::ViewAction;

/// Hauteur d'un grand bouton et du libellé de groupe.
const BUTTON_HEIGHT: f32 = 58.0;
const CAPTION_HEIGHT: f32 = 16.0;

/// Onglet du bandeau.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RibbonTab {
    #[default]
    Home,
    View,
    Export,
    Options,
    Help,
}

impl RibbonTab {
    const ALL: [(RibbonTab, &'static str); 5] = [
        (RibbonTab::Home, text::GUI_RIBBON_HOME),
        (RibbonTab::View, text::GUI_RIBBON_VIEW),
        (RibbonTab::Export, text::GUI_RIBBON_EXPORT),
        (RibbonTab::Options, text::GUI_RIBBON_OPTIONS),
        (RibbonTab::Help, text::GUI_RIBBON_HELP),
    ];
}

/// Choix de l'étendue de l'arborescence exportée : (arborescence, niveaux).
const LEVEL_CHOICES: [(bool, Option<usize>); 6] = [
    (true, Some(1)),
    (true, Some(2)),
    (true, Some(3)),
    (true, Some(5)),
    (true, None),
    (false, None),
];

fn levels_label(full: bool, levels: Option<usize>) -> String {
    match (full, levels) {
        (false, _) => text::GUI_EXPORT_LEVELS_TOP.to_string(),
        (true, None) => text::GUI_EXPORT_LEVELS_ALL.to_string(),
        (true, Some(1)) => text::GUI_EXPORT_LEVEL_ONE.to_string(),
        (true, Some(n)) => format!("{n} {}", text::GUI_EXPORT_LEVELS_N),
    }
}

/// Grand bouton : icône sur la ligne du haut, libellé dessous.
pub(crate) fn big_button(
    ui: &mut egui::Ui,
    icon: Icon,
    label: &str,
    enabled: bool,
    selected: bool,
) -> egui::Response {
    let label_font = FontId::proportional(12.5);
    let label_width = ui
        .painter()
        .layout_no_wrap(label.to_string(), label_font.clone(), Color32::WHITE)
        .size()
        .x;
    let width = (label_width + 16.0).max(62.0);
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, BUTTON_HEIGHT), sense);
    if ui.is_rect_visible(rect) {
        let visuals = ui.visuals();
        let fill = if selected {
            visuals.selection.bg_fill
        } else if enabled && response.hovered() {
            visuals.widgets.hovered.weak_bg_fill
        } else {
            Color32::TRANSPARENT
        };
        let color = if !enabled {
            visuals.weak_text_color()
        } else if selected {
            visuals.selection.stroke.color
        } else {
            visuals.text_color()
        };
        let painter = ui.painter();
        painter.rect_filled(rect, 6.0, fill);
        icons::paint(
            painter,
            egui::Rect::from_center_size(
                egui::pos2(rect.center().x, rect.top() + 21.0),
                Vec2::splat(22.0),
            ),
            icon,
            color,
        );
        painter.text(
            egui::pos2(rect.center().x, rect.bottom() - 12.0),
            Align2::CENTER_CENTER,
            label,
            label_font,
            color,
        );
    }
    response
}

/// Groupe du bandeau : contenu, puis son nom centré dessous, puis un séparateur.
fn group(ui: &mut egui::Ui, caption: &str, add: impl FnOnce(&mut egui::Ui)) {
    ui.vertical(|ui| {
        let content = ui
            .horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                ui.set_min_height(BUTTON_HEIGHT);
                add(ui);
            })
            .response
            .rect;
        let (rect, _) = ui.allocate_exact_size(
            Vec2::new(content.width().max(40.0), CAPTION_HEIGHT),
            Sense::hover(),
        );
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            caption,
            FontId::proportional(11.5),
            ui.visuals().weak_text_color(),
        );
    });
    ui.separator();
}

impl ScanDiskApp {
    /// Dessine le bandeau ; les actions sur la sélection sont renvoyées pour être
    /// traitées comme celles du menu contextuel.
    pub(super) fn ribbon(&mut self, ui: &mut egui::Ui) -> Vec<ViewAction> {
        let mut actions = Vec::new();
        ui.horizontal(|ui| {
            for (tab, label) in RibbonTab::ALL {
                let text = egui::RichText::new(label).size(14.0);
                let text = if self.ribbon_tab == tab {
                    text.strong()
                } else {
                    text
                };
                ui.selectable_value(&mut self.ribbon_tab, tab, text);
            }
            ui.with_layout(
                egui::Layout::right_to_left(egui::Align::Center),
                zoom_controls,
            );
        });
        ui.add_space(2.0);
        egui::Frame::new()
            .fill(ui.visuals().faint_bg_color)
            .corner_radius(8)
            .inner_margin(egui::Margin::symmetric(8, 6))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.set_min_height(BUTTON_HEIGHT + CAPTION_HEIGHT + 4.0);
                    match self.ribbon_tab {
                        RibbonTab::Home => self.home_tab(ui, &mut actions),
                        RibbonTab::View => self.view_tab(ui),
                        RibbonTab::Export => self.export_tab(ui),
                        RibbonTab::Options => self.options_tab(ui),
                        RibbonTab::Help => self.help_tab(ui),
                    }
                });
            });
        actions
    }

    /// Relance ScanDisk en administrateur sur le dossier affiché, puis ferme cette fenêtre.
    fn relaunch_elevated(&mut self, ctx: &egui::Context) {
        let args: Vec<String> = self
            .session
            .as_ref()
            .filter(|s| s.loaded_from.is_none())
            .map(|s| vec![s.lock().root_path().to_string_lossy().into_owned()])
            .unwrap_or_default();
        match platform::relaunch_elevated(&args) {
            Ok(()) => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            Err(_) => self.info(text::GUI_ELEVATE_CANCELLED.to_string()),
        }
    }

    /// Élément sélectionné dans l'arborescence, s'il est encore dans l'arbre.
    fn selected_node(&self) -> Option<NodeId> {
        let session = self.session.as_ref()?;
        let id = session.view.selected?;
        session.lock().is_attached(id).then_some(id)
    }

    fn home_tab(&mut self, ui: &mut egui::Ui, actions: &mut Vec<ViewAction>) {
        let busy = self.busy();
        let has_session = self.session.is_some();
        group(ui, text::GUI_GROUP_SCAN, |ui| {
            if big_button(ui, Icon::FolderOpen, text::GUI_RB_FOLDER, !busy, false).clicked() {
                self.pick_folder();
            }
            if big_button(ui, Icon::Drive, text::GUI_RB_DRIVES, !busy, false).clicked() {
                self.session = None;
                self.refresh_volumes();
            }
            let root = self
                .session
                .as_ref()
                .map(|s| s.lock().root_path().to_path_buf());
            if big_button(
                ui,
                Icon::Refresh,
                text::GUI_RB_RESCAN,
                root.is_some() && !busy,
                false,
            )
            .clicked()
            {
                if let Some(root) = root {
                    self.start_scan(&root);
                }
            }
            if big_button(ui, Icon::Stop, text::GUI_RB_STOP, busy, false).clicked() {
                if let Some(job) = self.session.as_ref().and_then(|s| s.job.as_ref()) {
                    job.handle.cancel();
                }
            }
            // Windows sans droits administrateur : relancer pour lire directement la MFT.
            if cfg!(windows) && !self.elevated {
                let response = big_button(ui, Icon::Shield, text::GUI_RB_ELEVATE, !busy, false)
                    .on_hover_text(text::GUI_RB_ELEVATE_HINT);
                if response.clicked() {
                    self.relaunch_elevated(ui.ctx());
                }
            }
        });
        group(ui, text::GUI_GROUP_SAVED, |ui| {
            if big_button(ui, Icon::FolderOpen, text::GUI_RB_OPEN, !busy, false).clicked() {
                self.open_snapshot();
            }
            if big_button(
                ui,
                Icon::Save,
                text::GUI_RB_SAVE,
                has_session && !busy,
                false,
            )
            .clicked()
            {
                self.export(ExportKind::Snapshot, None);
            }
            if big_button(
                ui,
                Icon::Compare,
                text::GUI_RB_COMPARE,
                has_session && !busy,
                false,
            )
            .clicked()
            {
                self.compare_snapshot();
            }
        });
        let selected = self.selected_node();
        group(ui, text::GUI_GROUP_SELECTION, |ui| {
            let some = selected.is_some();
            if big_button(ui, Icon::Reveal, text::GUI_RB_REVEAL, some, false).clicked() {
                actions.extend(selected.map(ViewAction::Reveal));
            }
            if big_button(ui, Icon::Copy, text::GUI_RB_COPY, some, false).clicked() {
                actions.extend(selected.map(ViewAction::CopyPath));
            }
            let can_trash = self
                .session
                .as_ref()
                .zip(selected)
                .is_some_and(|(s, id)| s.menu_state().can_trash(id));
            if big_button(ui, Icon::Trash, text::GUI_RB_TRASH, can_trash, false).clicked() {
                actions.extend(selected.map(ViewAction::Trash));
            }
        });
    }

    fn view_tab(&mut self, ui: &mut egui::Ui) {
        let Some(session) = self.session.as_mut() else {
            group(ui, text::GUI_GROUP_SIZES, |ui| self.size_buttons(ui));
            return;
        };
        let has_changes = session.changes.comparison.is_some();
        group(ui, text::GUI_GROUP_VIEWS, |ui| {
            for (tab, icon, label) in [
                (Tab::Tree, Icon::Tree, text::GUI_RB_TREE),
                (Tab::Types, Icon::Grid, text::GUI_RB_TYPES),
                (Tab::Ages, Icon::Clock, text::GUI_RB_AGES),
                (Tab::Search, Icon::Search, text::GUI_RB_SEARCH),
                (Tab::Duplicates, Icon::Duplicates, text::GUI_RB_DUPLICATES),
            ] {
                if big_button(ui, icon, label, true, session.tab == tab).clicked() {
                    session.tab = tab;
                }
            }
            if has_changes
                && big_button(
                    ui,
                    Icon::Compare,
                    text::GUI_RB_CHANGES,
                    true,
                    session.tab == Tab::Changes,
                )
                .clicked()
            {
                session.tab = Tab::Changes;
            }
        });
        group(ui, text::GUI_GROUP_PANEL, |ui| {
            for (mode, icon, label) in [
                (ChartMode::Folders, Icon::Ring, text::GUI_RB_CHART_FOLDERS),
                (ChartMode::Types, Icon::Tag, text::GUI_RB_CHART_TYPES),
            ] {
                let selected = session.show_chart && session.chart.mode == mode;
                if big_button(ui, icon, label, true, selected).clicked() {
                    // Un second clic sur le mode affiché masque le panneau.
                    session.show_chart = !selected;
                    session.chart.mode = mode;
                    session.tab = Tab::Tree;
                }
            }
            if big_button(
                ui,
                Icon::SizeMap,
                text::GUI_RB_SIZE_MAP,
                true,
                session.show_treemap,
            )
            .clicked()
            {
                session.show_treemap = !session.show_treemap;
                session.tab = Tab::Tree;
            }
        });
        group(ui, text::GUI_GROUP_SIZES, |ui| self.size_buttons(ui));
    }

    /// Taille ou taille allouée, unités binaires ou décimales.
    fn size_buttons(&mut self, ui: &mut egui::Ui) {
        let mut changed = false;
        for (basis, icon, label) in [
            (SizeKind::Logical, Icon::Ruler, text::GUI_RB_LOGICAL),
            (SizeKind::Allocated, Icon::Blocks, text::GUI_RB_ALLOCATED),
        ] {
            if big_button(ui, icon, label, true, self.display.basis == basis).clicked() {
                changed |= self.display.basis != basis;
                self.display.basis = basis;
            }
        }
        for (units, icon, label) in [
            (UnitSystem::Binary, Icon::Binary, text::GUI_RB_BINARY),
            (UnitSystem::Decimal, Icon::Decimal, text::GUI_RB_DECIMAL),
        ] {
            if big_button(ui, icon, label, true, self.display.units == units).clicked() {
                changed |= self.display.units != units;
                self.display.units = units;
            }
        }
        if changed {
            self.display_changed();
        }
    }

    fn export_tab(&mut self, ui: &mut egui::Ui) {
        let enabled = self.session.is_some() && !self.busy() && self.export_rx.is_none();
        let scope = self.ribbon_export_scope();
        group(ui, text::GUI_GROUP_REPORT, |ui| {
            if big_button(ui, Icon::Report, text::GUI_RB_PDF, enabled, false).clicked() {
                self.export(ExportKind::Pdf, scope);
            }
            if big_button(ui, Icon::Report, text::GUI_RB_HTML, enabled, false).clicked() {
                self.export(ExportKind::Html, scope);
            }
        });
        group(ui, text::GUI_GROUP_DATA, |ui| {
            if big_button(ui, Icon::Table, text::GUI_RB_CSV, enabled, false).clicked() {
                self.export(ExportKind::Csv, scope);
            }
            if big_button(ui, Icon::Code, text::GUI_RB_JSON, enabled, false).clicked() {
                self.export(ExportKind::Json, scope);
            }
        });
        // Nom du dossier qui serait exporté avec « Dossier sélectionné ».
        let folder_name = self.session.as_ref().map(|session| {
            let tree = session.lock();
            let id = chart_folder(&tree, session.view.selected);
            if id == NodeId::ROOT {
                tree.root_path().to_string_lossy().into_owned()
            } else {
                tree.get(id).name().to_string_lossy().into_owned()
            }
        });
        group(ui, text::GUI_GROUP_SCOPE, |ui| {
            ui.vertical(|ui| {
                ui.radio_value(
                    &mut self.export_selection,
                    false,
                    text::GUI_EXPORT_SCOPE_ALL,
                );
                let label = match &folder_name {
                    Some(name) => format!("{} : {name}", text::GUI_EXPORT_SCOPE_SELECTION),
                    None => text::GUI_EXPORT_SCOPE_SELECTION.to_string(),
                };
                ui.radio_value(&mut self.export_selection, true, label)
                    .on_hover_text(text::GUI_EXPORT_SCOPE_HINT);
            });
        });
        group(ui, text::GUI_GROUP_CONTENT, |ui| {
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    ui.label(text::GUI_EXPORT_LEVELS);
                    let listing = &mut self.export_listing;
                    let current = levels_label(listing.full, listing.levels);
                    egui::ComboBox::from_id_salt("export_levels")
                        .selected_text(current)
                        .show_ui(ui, |ui| {
                            for (full, levels) in LEVEL_CHOICES {
                                let selected =
                                    listing.full == full && (!full || listing.levels == levels);
                                if ui
                                    .selectable_label(selected, levels_label(full, levels))
                                    .clicked()
                                {
                                    listing.full = full;
                                    listing.levels = levels;
                                }
                            }
                        })
                        .response
                        .on_hover_text(text::GUI_EXPORT_LEVELS_HINT);
                });
                ui.add_enabled(
                    self.export_listing.full,
                    egui::Checkbox::new(
                        &mut self.export_listing.files,
                        text::GUI_EXPORT_WITH_FILES,
                    ),
                );
            });
        });
    }

    fn help_tab(&mut self, ui: &mut egui::Ui) {
        group(ui, text::GUI_GROUP_HELP, |ui| {
            if big_button(ui, Icon::Info, text::GUI_RB_NEWS, true, self.news.is_some()).clicked() {
                self.news = Some(crate::help::all());
            }
            ui.label(
                egui::RichText::new(format!("{} {}", text::GUI_VERSION, crate::help::VERSION))
                    .weak(),
            );
        });
    }

    fn options_tab(&mut self, ui: &mut egui::Ui) {
        group(ui, text::GUI_GROUP_THEME, |ui| {
            let mut changed = false;
            for (pref, icon, label) in [
                (
                    egui::ThemePreference::System,
                    Icon::Monitor,
                    text::GUI_RB_THEME_SYSTEM,
                ),
                (
                    egui::ThemePreference::Light,
                    Icon::Sun,
                    text::GUI_RB_THEME_LIGHT,
                ),
                (
                    egui::ThemePreference::Dark,
                    Icon::Moon,
                    text::GUI_RB_THEME_DARK,
                ),
            ] {
                if big_button(ui, icon, label, true, self.theme == pref).clicked() {
                    changed |= self.theme != pref;
                    self.theme = pref;
                }
            }
            if changed {
                ui.ctx().set_theme(self.theme);
            }
        });
        group(ui, text::GUI_GROUP_SCAN_OPTIONS, |ui| {
            ui.vertical(|ui| {
                ui.checkbox(&mut self.options.follow_links, text::GUI_OPT_FOLLOW);
                ui.checkbox(&mut self.options.cross_mounts, text::GUI_OPT_CROSS);
                if cfg!(windows) {
                    ui.checkbox(&mut self.options.fast_ntfs, text::GUI_OPT_FAST_NTFS);
                }
                ui.label(egui::RichText::new(text::GUI_OPT_SCAN_NOTE).weak().small());
            });
        });
    }
}
