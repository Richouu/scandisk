//! Écran « Rapports » : portée et contenu, puis rapport PDF ou HTML pour le client, ou
//! données CSV et JSON.

use eframe::egui;
use scandisk_core::{NodeId, text};

use super::{ExportKind, ScanDiskApp, chart_folder};
use crate::icons::{self, Icon};

/// Largeur maximale des cartes de l'écran.
const CARD_WIDTH: f32 = 620.0;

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

/// Carte : titre discret, puis son contenu.
fn card(ui: &mut egui::Ui, title: &str, add: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .fill(ui.visuals().faint_bg_color)
        .corner_radius(8)
        .inner_margin(egui::Margin::same(12))
        .show(ui, |ui| {
            ui.set_width((ui.available_width() - 24.0).min(CARD_WIDTH));
            ui.label(egui::RichText::new(title).strong());
            ui.add_space(6.0);
            add(ui);
        });
    ui.add_space(10.0);
}

impl ScanDiskApp {
    pub(super) fn reports_screen(&mut self, ui: &mut egui::Ui) {
        let enabled = self.session.is_some() && !self.busy() && self.export_rx.is_none();
        let scope = self.export_scope();
        ui.add_space(4.0);
        ui.label(egui::RichText::new(text::GUI_REPORTS_INTRO).weak());
        ui.add_space(10.0);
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
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                card(ui, text::GUI_GROUP_SCOPE, |ui| {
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
                card(ui, text::GUI_GROUP_CONTENT, |ui| {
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
                let mut chosen = None;
                card(ui, text::GUI_GROUP_REPORT, |ui| {
                    ui.horizontal(|ui| {
                        if icons::button_enabled(ui, enabled, Icon::Report, text::GUI_RB_PDF)
                            .clicked()
                        {
                            chosen = Some(ExportKind::Pdf);
                        }
                        if icons::button_enabled(ui, enabled, Icon::Report, text::GUI_RB_HTML)
                            .clicked()
                        {
                            chosen = Some(ExportKind::Html);
                        }
                    });
                });
                card(ui, text::GUI_GROUP_DATA, |ui| {
                    ui.horizontal(|ui| {
                        if icons::button_enabled(ui, enabled, Icon::Table, text::GUI_RB_CSV)
                            .clicked()
                        {
                            chosen = Some(ExportKind::Csv);
                        }
                        if icons::button_enabled(ui, enabled, Icon::Code, text::GUI_RB_JSON)
                            .clicked()
                        {
                            chosen = Some(ExportKind::Json);
                        }
                    });
                });
                if let Some(kind) = chosen {
                    self.export(kind, scope);
                }
            });
    }
}
