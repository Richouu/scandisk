//! Barre d'outils au-dessus de l'écran : titre de l'écran et poste analysé à gauche ;
//! diagrammes affichés, analyse, rapport et réglages à droite.

use eframe::egui::{self, PopupCloseBehavior};
use scandisk_core::copy_estimate::CopyRate;
use scandisk_core::lang::Lang;
use scandisk_core::{SizeKind, UnitSystem, text};
use update_notice::Trigger;

use super::{ScanDiskApp, Tab, sidebar, zoom_controls};
use crate::format;
use crate::icons::{self, Icon};
use crate::prefs::LanguageChoice;

/// Largeur du menu des réglages.
const SETTINGS_WIDTH: f32 = 300.0;
/// Largeur à partir de laquelle le bouton du diagramme porte son nom.
const CHART_NAMED_FROM: f32 = 860.0;
/// Place gardée sous ce menu.
const MENU_MARGIN: f32 = 24.0;

impl ScanDiskApp {
    pub(super) fn toolbar(&mut self, ui: &mut egui::Ui) {
        let busy = self.busy();
        let named = ui.available_width() >= CHART_NAMED_FROM;
        ui.horizontal(|ui| {
            ui.set_min_height(30.0);
            // De droite à gauche : les boutons d'abord, le titre prend la place restante.
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                self.settings_menu(ui);
                let can_report = self.session.is_some() && !busy;
                if icons::button_enabled(ui, can_report, Icon::Report, text::GUI_TB_REPORT.get())
                    .clicked()
                {
                    if let Some(session) = self.session.as_mut() {
                        session.tab = Tab::Reports;
                    }
                    self.programs.open = false;
                }
                if busy {
                    if icons::button(ui, Icon::Stop, text::GUI_RB_STOP.get()).clicked() {
                        if let Some(job) = self.session.as_ref().and_then(|s| s.job.as_ref()) {
                            job.handle.cancel();
                        }
                    }
                } else {
                    let root = self
                        .session
                        .as_ref()
                        .filter(|s| s.loaded_from.is_none())
                        .map(|s| s.lock().root_path().to_path_buf());
                    if icons::button_enabled(
                        ui,
                        root.is_some(),
                        Icon::Refresh,
                        text::GUI_RB_RESCAN.get(),
                    )
                    .clicked()
                    {
                        if let Some(root) = root {
                            self.start_scan(&root);
                        }
                    }
                }
                // Windows sans droits administrateur : relancer pour lire directement la MFT
                // (sans objet sur un partage réseau).
                let network = self
                    .session
                    .as_ref()
                    .and_then(|s| s.disk.as_ref())
                    .is_some_and(|d| d.network);
                if cfg!(windows) && !self.elevated && !network {
                    let response =
                        icons::button_enabled(ui, !busy, Icon::Shield, text::GUI_RB_ELEVATE.get())
                            .on_hover_text(text::GUI_RB_ELEVATE_HINT.get());
                    if response.clicked() {
                        self.relaunch_elevated(ui.ctx());
                    }
                }
                let programs = self.programs.open;
                let tree_shown = |s: &&mut super::Session| s.tab == Tab::Tree && !programs;
                if let Some(session) = self.session.as_mut().filter(tree_shown) {
                    ui.add_space(8.0);
                    if icons::icon_toggle(
                        ui,
                        session.show_treemap,
                        Icon::SizeMap,
                        text::GUI_TB_SIZE_MAP_HINT.get(),
                    )
                    .clicked()
                    {
                        session.show_treemap = !session.show_treemap;
                    }
                    let hint = text::GUI_TB_RING_HINT.get();
                    let chart = if named {
                        let label = text::GUI_TB_CHART.get();
                        icons::selectable(ui, session.show_chart, Icon::Ring, label)
                            .on_hover_text(hint)
                    } else {
                        icons::icon_toggle(ui, session.show_chart, Icon::Ring, hint)
                    };
                    if chart.clicked() {
                        session.show_chart = !session.show_chart;
                    }
                }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    let session = self.session.as_ref().filter(|_| !programs);
                    let title = if programs {
                        text::GUI_NAV_PROGRAMS.get()
                    } else {
                        session.map_or(text::GUI_NAV_HOME.get(), |s| sidebar::screen_title(s.tab))
                    };
                    // Barre latérale dépliée dans une petite fenêtre : elle montre déjà l'écran
                    // choisi, le titre laisse la place aux boutons.
                    let title = egui::RichText::new(title).strong().size(15.0);
                    let extend = Some(egui::TextWrapMode::Extend);
                    let title = egui::WidgetText::from(title).into_galley(
                        ui,
                        extend,
                        f32::INFINITY,
                        egui::TextStyle::Body,
                    );
                    if title.size().x > ui.available_width() {
                        return;
                    }
                    ui.label(title);
                    if let Some(session) = session {
                        ui.add(
                            egui::Label::new(egui::RichText::new(session.machine.summary()).weak())
                                .truncate(),
                        );
                    }
                });
            });
        });
    }

    /// Relance ScanDisk en administrateur sur le dossier affiché, puis ferme cette fenêtre.
    fn relaunch_elevated(&mut self, ctx: &egui::Context) {
        let args: Vec<String> = self
            .session
            .as_ref()
            .filter(|s| s.loaded_from.is_none())
            .map(|s| vec![s.lock().root_path().to_string_lossy().into_owned()])
            .unwrap_or_default();
        match scandisk_core::platform::relaunch_elevated(&args) {
            Ok(()) => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            Err(_) => self.info(text::GUI_ELEVATE_CANCELLED.get().to_string()),
        }
    }

    /// Menu « Réglages » : thème, tailles, zoom, options d'analyse, nouveautés.
    fn settings_menu(&mut self, ui: &mut egui::Ui) {
        let response = icons::button(ui, Icon::Settings, text::GUI_TB_SETTINGS.get());
        // Petite fenêtre ou fort zoom : le menu défile, tous ses réglages restent accessibles.
        let height = ui.ctx().content_rect().bottom() - response.rect.bottom() - MENU_MARGIN;
        egui::Popup::menu(&response)
            .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
            .width(SETTINGS_WIDTH)
            .show(|ui| {
                // Sans cela, egui coupe le menu à 400 points même dans une grande fenêtre.
                ui.set_max_height(height);
                egui::ScrollArea::vertical()
                    .max_height(height)
                    .show(ui, |ui| {
                        ui.set_width(SETTINGS_WIDTH);
                        section(ui, text::GUI_GROUP_LANGUAGE.get());
                        ui.horizontal(|ui| {
                            let chosen = self.prefs.language_choice();
                            for choice in LanguageChoice::ALL {
                                let (icon, label) = match choice {
                                    LanguageChoice::System => {
                                        (Icon::Monitor, text::GUI_RB_LANG_SYSTEM.get())
                                    }
                                    LanguageChoice::Fr => (Icon::Globe, Lang::Fr.native_name()),
                                    LanguageChoice::En => (Icon::Globe, Lang::En.native_name()),
                                };
                                let mut response =
                                    icons::selectable(ui, chosen == choice, icon, label);
                                if choice == LanguageChoice::System {
                                    response =
                                        response.on_hover_text(text::GUI_RB_LANG_SYSTEM_HINT.get());
                                }
                                if response.clicked() {
                                    self.set_language(choice);
                                }
                            }
                        });
                        section(ui, text::GUI_GROUP_THEME.get());
                        ui.horizontal(|ui| {
                            for (pref, icon, label) in [
                                (
                                    egui::ThemePreference::System,
                                    Icon::Monitor,
                                    text::GUI_RB_THEME_SYSTEM.get(),
                                ),
                                (
                                    egui::ThemePreference::Light,
                                    Icon::Sun,
                                    text::GUI_RB_THEME_LIGHT.get(),
                                ),
                                (
                                    egui::ThemePreference::Dark,
                                    Icon::Moon,
                                    text::GUI_RB_THEME_DARK.get(),
                                ),
                            ] {
                                if icons::selectable(ui, self.theme == pref, icon, label).clicked()
                                    && self.theme != pref
                                {
                                    self.theme = pref;
                                    ui.ctx().set_theme(pref);
                                }
                            }
                        });
                        section(ui, text::GUI_GROUP_SIZES.get());
                        let mut changed = false;
                        ui.horizontal(|ui| {
                            for (basis, icon, label) in [
                                (SizeKind::Logical, Icon::Ruler, text::GUI_RB_LOGICAL.get()),
                                (
                                    SizeKind::Allocated,
                                    Icon::Blocks,
                                    text::GUI_RB_ALLOCATED.get(),
                                ),
                            ] {
                                if icons::selectable(ui, self.display.basis == basis, icon, label)
                                    .clicked()
                                {
                                    changed |= self.display.basis != basis;
                                    self.display.basis = basis;
                                }
                            }
                        });
                        ui.horizontal(|ui| {
                            for (units, icon, label) in [
                                (UnitSystem::Binary, Icon::Binary, text::GUI_RB_BINARY.get()),
                                (
                                    UnitSystem::Decimal,
                                    Icon::Decimal,
                                    text::GUI_RB_DECIMAL.get(),
                                ),
                            ] {
                                if icons::selectable(ui, self.display.units == units, icon, label)
                                    .clicked()
                                {
                                    changed |= self.display.units != units;
                                    self.display.units = units;
                                }
                            }
                        });
                        if changed {
                            self.display_changed();
                        }
                        section(ui, text::GUI_TB_ZOOM.get());
                        ui.horizontal(|ui| {
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                zoom_controls,
                            );
                        });
                        section(ui, text::GUI_GROUP_SCAN_OPTIONS.get());
                        ui.checkbox(&mut self.options.follow_links, text::GUI_OPT_FOLLOW.get());
                        ui.checkbox(&mut self.options.cross_mounts, text::GUI_OPT_CROSS.get());
                        if cfg!(windows) {
                            ui.checkbox(&mut self.options.fast_ntfs, text::GUI_OPT_FAST_NTFS.get());
                        }
                        section(ui, text::GUI_GROUP_MIGRATION.get());
                        let before = [self.prefs.copy_usb, self.prefs.copy_network];
                        for (label, rate) in [
                            (text::GUI_ESTIMATE_USB.get(), &mut self.prefs.copy_usb),
                            (
                                text::GUI_ESTIMATE_NETWORK.get(),
                                &mut self.prefs.copy_network,
                            ),
                        ] {
                            ui.horizontal(|ui| {
                                ui.label(label);
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        ui.add(
                                            egui::DragValue::new(&mut rate.ms_per_file)
                                                .range(CopyRate::MS_PER_FILE)
                                                .speed(0.5)
                                                .fixed_decimals(1)
                                                .custom_formatter(format::field)
                                                .custom_parser(format::typed)
                                                .suffix(text::GUI_MS_PER_FILE_SUFFIX.get()),
                                        );
                                        ui.add(
                                            egui::DragValue::new(&mut rate.mb_per_s)
                                                .range(CopyRate::MB_PER_S)
                                                .speed(1.0)
                                                .custom_formatter(format::field)
                                                .custom_parser(format::typed)
                                                .suffix(text::GUI_MB_PER_S_SUFFIX.get()),
                                        );
                                    },
                                );
                            });
                        }
                        if before != [self.prefs.copy_usb, self.prefs.copy_network] {
                            self.prefs_dirty_since
                                .get_or_insert_with(std::time::Instant::now);
                        }
                        self.update_settings(ui);
                        ui.separator();
                        ui.horizontal(|ui| {
                            if icons::button(ui, Icon::Info, text::GUI_RB_NEWS.get()).clicked() {
                                self.news = Some(crate::help::all());
                                ui.close();
                            }
                            ui.label(
                                egui::RichText::new(format!(
                                    "{} {}",
                                    text::GUI_VERSION.get(),
                                    crate::help::VERSION
                                ))
                                .weak(),
                            );
                        });
                    });
            });
    }

    /// Recherche des nouvelles versions : case, bouton et résultat en une ligne.
    fn update_settings(&mut self, ui: &mut egui::Ui) {
        if !self.updates.active() {
            return;
        }
        section(ui, text::GUI_GROUP_UPDATES.get());
        if ui
            .checkbox(&mut self.prefs.update_check, text::GUI_UPDATE_AUTO.get())
            .changed()
        {
            self.save_update_choice(ui.ctx());
        }
        let checking = self.updates.checking();
        let label = if checking {
            text::GUI_UPDATE_RUNNING.get()
        } else {
            text::GUI_UPDATE_NOW.get()
        };
        if icons::button_enabled(ui, !checking, Icon::Refresh, label).clicked() {
            self.updates.check(ui.ctx(), Trigger::Manual);
        }
        let result = self.updates.result();
        if !result.is_empty() {
            ui.label(result);
        }
    }
}

/// Titre d'une partie du menu des réglages.
fn section(ui: &mut egui::Ui, label: &str) {
    ui.add_space(6.0);
    ui.label(egui::RichText::new(label).small().weak());
}
