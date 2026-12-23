//! Haut de page : titre de l'écran à gauche ; diagrammes affichés, analyse, rapport et réglages
//! à droite. Quand la place manque, les boutons perdent leur nom un par un, jamais leur icône.

use eframe::egui::{self, Frame, Margin, PopupCloseBehavior, RichText};
use scandisk_core::copy_estimate::CopyRate;
use scandisk_core::lang::Lang;
use scandisk_core::{SizeKind, UnitSystem, text};
use update_notice::Trigger;

use super::{ScanDiskApp, Tab, sidebar, zoom_controls};
use crate::fonts::Weighted;
use crate::format;
use crate::icons::{self, Icon};
use crate::prefs::LanguageChoice;
use crate::widgets::{COMFORTABLE, checkbox, elide, follow_focus, page_margin, row};

/// Largeur du menu des réglages.
const SETTINGS_WIDTH: f32 = 316.0;
const SETTINGS_MARGIN: i8 = 14;
/// Part de la marge droite laissée à la poignée de défilement.
const SETTINGS_SCROLL: i8 = 10;
/// Place gardée sous ce menu.
const MENU_MARGIN: f32 = 40.0;
/// Écart entre le titre et les boutons, et entre les diagrammes et les autres boutons.
const TITLE_GAP: f32 = 16.0;
const GROUP_GAP: f32 = 6.0;

/// Bouton du haut de page, dans l'ordre où les noms disparaissent.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Button {
    Chart,
    Settings,
    Report,
    Elevate,
    Scan,
}

/// Boutons qui gardent leur nom.
struct Names(Vec<Button>);

impl Names {
    /// `shown` : boutons affichés et leur nom, dans l'ordre où les noms disparaissent ; `extra` :
    /// largeur du reste.
    fn fit(ui: &egui::Ui, shown: &[(Button, &str)], extra: f32, room: f32) -> Names {
        let font = egui::TextStyle::Button.resolve(ui.style());
        let spacing = ui.spacing();
        let mut named: Vec<(Button, f32)> = shown
            .iter()
            .map(|&(button, label)| {
                let label = ui.painter().layout_no_wrap(
                    label.to_owned(),
                    font.clone(),
                    egui::Color32::WHITE,
                );
                // Le nom choisi est en demi-gras, un peu plus large.
                let width = label.size().x * 1.04 + spacing.icon_spacing;
                (button, width + 2.0 * spacing.button_padding.x + icons::SIZE)
            })
            .collect();
        let gaps = shown.len() as f32 * spacing.item_spacing.x;
        let icons_only = shown.len() as f32 * icons::BUTTON;
        while !named.is_empty() {
            let names: f32 = named.iter().map(|(_, width)| width - icons::BUTTON).sum();
            if icons_only + names + gaps + extra <= room {
                break;
            }
            named.remove(0);
        }
        Names(named.into_iter().map(|(button, _)| button).collect())
    }

    /// Bouton avec son nom, ou son icône seule et le nom au survol.
    fn button(
        &self,
        ui: &mut egui::Ui,
        button: Button,
        enabled: bool,
        icon: Icon,
        label: &str,
    ) -> egui::Response {
        ui.add_enabled_ui(enabled, |ui| {
            if self.0.contains(&button) {
                icons::button(ui, icon, label)
            } else {
                icons::icon_button(ui, icon, label).on_disabled_hover_text(label)
            }
        })
        .inner
    }
}

impl ScanDiskApp {
    /// Titre, boutons et sous-titre, sur le fond de la page.
    pub(super) fn toolbar_panel(&mut self, ui: &mut egui::Ui) {
        let margin = page_margin(ui.ctx());
        let inside = Margin {
            left: margin.x as i8,
            right: margin.x as i8,
            top: margin.y as i8,
            bottom: 12,
        };
        let fill = ui.visuals().panel_fill;
        egui::Panel::top("toolbar")
            .show_separator_line(false)
            .frame(Frame::new().fill(fill).inner_margin(inside))
            .show(ui, |ui| self.toolbar(ui));
    }

    /// Titre de l'écran affiché et phrase qui l'accompagne.
    fn page_title(&self) -> (&'static str, &'static str) {
        if self.programs.open {
            return (text::GUI_NAV_PROGRAMS.get(), text::PAGE_PROGRAMS.get());
        }
        match &self.session {
            Some(session) => sidebar::screen_title(session.tab),
            None => (text::GUI_HOME_TITLE.get(), text::PAGE_HOME.get()),
        }
    }

    fn toolbar(&mut self, ui: &mut egui::Ui) {
        let busy = self.busy();
        let (title, purpose) = self.page_title();
        let size = if ui.ctx().content_rect().width() < COMFORTABLE {
            19.0
        } else {
            24.0
        };
        let title_text = |text: &str| {
            RichText::new(text)
                .size(size)
                .semibold()
                .extra_letter_spacing(-size / 48.0)
        };
        let title_width = {
            let extend = Some(egui::TextWrapMode::Extend);
            let galley = egui::WidgetText::from(title_text(title)).into_galley(
                ui,
                extend,
                f32::INFINITY,
                egui::TextStyle::Heading,
            );
            galley.size().x
        };

        // Windows sans droits administrateur : relancer pour lire directement la MFT (sans objet
        // sur un partage réseau).
        let network = self
            .session
            .as_ref()
            .and_then(|s| s.disk.as_ref())
            .is_some_and(|d| d.network);
        let elevate = cfg!(windows) && !self.elevated && !network;
        let charts = !self.programs.open
            && self
                .session
                .as_ref()
                .is_some_and(|session| session.tab == Tab::Tree);
        let scan = if busy {
            text::GUI_RB_STOP.get()
        } else {
            text::GUI_RB_RESCAN.get()
        };
        let mut shown = Vec::new();
        if charts {
            shown.push((Button::Chart, text::GUI_TB_CHART.get()));
        }
        shown.push((Button::Settings, text::GUI_TB_SETTINGS.get()));
        shown.push((Button::Report, text::GUI_TB_REPORT.get()));
        if elevate {
            shown.push((Button::Elevate, text::GUI_RB_ELEVATE.get()));
        }
        shown.push((Button::Scan, scan));
        let map = if charts {
            icons::BUTTON + ui.spacing().item_spacing.x + GROUP_GAP
        } else {
            0.0
        };
        let extra = title_width + TITLE_GAP + map;
        let names = Names::fit(ui, &shown, extra, ui.available_width());

        let line = egui::Vec2::new(ui.available_width(), icons::BUTTON);
        // De droite à gauche : les boutons d'abord, le titre prend la place restante.
        let layout = egui::Layout::right_to_left(egui::Align::Center);
        ui.allocate_ui_with_layout(line, layout, |ui| {
            ui.set_min_height(line.y);
            self.settings_menu(ui, &names);
            let can_report = self.session.is_some() && !busy;
            let label = text::GUI_TB_REPORT.get();
            if names
                .button(ui, Button::Report, can_report, Icon::Report, label)
                .clicked()
            {
                if let Some(session) = self.session.as_mut() {
                    session.tab = Tab::Reports;
                }
                self.programs.open = false;
            }
            if busy {
                if names
                    .button(ui, Button::Scan, true, Icon::Stop, scan)
                    .clicked()
                    && let Some(job) = self.session.as_ref().and_then(|s| s.job.as_ref())
                {
                    job.handle.cancel();
                }
            } else {
                let root = self
                    .session
                    .as_ref()
                    .filter(|s| s.loaded_from.is_none())
                    .map(|s| s.lock().root_path().to_path_buf());
                let response = names.button(ui, Button::Scan, root.is_some(), Icon::Refresh, scan);
                if response.clicked()
                    && let Some(root) = root
                {
                    self.start_scan(&root);
                }
            }
            if elevate {
                let label = text::GUI_RB_ELEVATE.get();
                let response = names
                    .button(ui, Button::Elevate, !busy, Icon::Shield, label)
                    .on_hover_text(text::GUI_RB_ELEVATE_HINT.get());
                if response.clicked() {
                    self.relaunch_elevated(ui.ctx());
                }
            }
            if let Some(session) = self.session.as_mut().filter(|_| charts) {
                ui.add_space(GROUP_GAP);
                let hint = format!(
                    "{}\n{}",
                    text::GUI_TB_SIZE_MAP_HINT.get(),
                    text::PAGE_SIZE_MAP.get()
                );
                if icons::icon_toggle(ui, session.show_treemap, Icon::SizeMap, &hint).clicked() {
                    session.show_treemap = !session.show_treemap;
                }
                let hint = text::GUI_TB_RING_HINT.get();
                let chart = if names.0.contains(&Button::Chart) {
                    let label = text::GUI_TB_CHART.get();
                    icons::selectable(ui, session.show_chart, Icon::Ring, label).on_hover_text(hint)
                } else {
                    icons::icon_toggle(ui, session.show_chart, Icon::Ring, hint)
                };
                if chart.clicked() {
                    session.show_chart = !session.show_chart;
                }
            }
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                let room = ui.available_width();
                if title_width <= room {
                    ui.label(title_text(title));
                } else {
                    let font = crate::fonts::Weight::SemiBold.font(size);
                    let short = elide(ui.painter(), title, &font, room);
                    ui.label(title_text(&short)).on_hover_text(title);
                }
            });
        });
        ui.add(egui::Label::new(RichText::new(purpose).weak()).wrap());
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
    fn settings_menu(&mut self, ui: &mut egui::Ui, names: &Names) {
        let label = text::GUI_TB_SETTINGS.get();
        let response = names.button(ui, Button::Settings, true, Icon::Settings, label);
        // Petite fenêtre ou fort zoom : le menu défile, tous ses réglages restent accessibles.
        let height = ui.ctx().content_rect().bottom() - response.rect.bottom() - MENU_MARGIN;
        let mut inside = egui::Margin::same(SETTINGS_MARGIN);
        inside.right -= SETTINGS_SCROLL;
        let frame = egui::Frame::menu(ui.style()).inner_margin(inside);
        let width = SETTINGS_WIDTH + f32::from(SETTINGS_SCROLL);
        egui::Popup::menu(&response)
            .frame(frame)
            .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
            .width(width)
            .show(|ui| {
                // Des boutons et des champs, pas les lignes d'un menu.
                ui.set_style(ui.ctx().global_style());
                // Sans cela, egui coupe le menu à 400 points même dans une grande fenêtre.
                ui.set_max_height(height);
                ui.set_width(width);
                egui::ScrollArea::vertical()
                    .max_height(height)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui.set_width(SETTINGS_WIDTH);
                        section_title(ui, text::GUI_GROUP_LANGUAGE.get());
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
                        ui.add_space(8.0);
                        row(ui, icons::BUTTON, |ui| {
                            ui.label(RichText::new(text::GUI_TB_ZOOM.get()).small().weak());
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                zoom_controls,
                            );
                        });
                        section(ui, text::GUI_GROUP_SCAN_OPTIONS.get());
                        checkbox(
                            ui,
                            &mut self.options.follow_links,
                            text::GUI_OPT_FOLLOW.get(),
                        );
                        checkbox(
                            ui,
                            &mut self.options.cross_mounts,
                            text::GUI_OPT_CROSS.get(),
                        );
                        if cfg!(windows) {
                            checkbox(
                                ui,
                                &mut self.options.fast_ntfs,
                                text::GUI_OPT_FAST_NTFS.get(),
                            );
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
                            row(ui, icons::BUTTON, |ui| {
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
                                RichText::new(format!(
                                    "{} {}",
                                    text::GUI_VERSION.get(),
                                    crate::help::VERSION
                                ))
                                .weak(),
                            );
                        });
                        follow_focus(ui);
                    });
            });
    }

    /// Recherche des nouvelles versions : case, bouton et résultat en une ligne.
    fn update_settings(&mut self, ui: &mut egui::Ui) {
        if !self.updates.active() {
            return;
        }
        section(ui, text::GUI_GROUP_UPDATES.get());
        if checkbox(
            ui,
            &mut self.prefs.update_check,
            text::GUI_UPDATE_AUTO.get(),
        )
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
        let now = ui.horizontal(|ui| icons::button_enabled(ui, !checking, Icon::Refresh, label));
        if now.inner.clicked() {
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
    ui.add_space(f32::from(SETTINGS_MARGIN) - ui.spacing().item_spacing.y);
    section_title(ui, label);
}

fn section_title(ui: &mut egui::Ui, label: &str) {
    ui.label(RichText::new(label).small().weak());
}
