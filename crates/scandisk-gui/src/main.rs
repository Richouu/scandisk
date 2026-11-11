//! ScanDisk : analyse graphique de l'occupation disque (Linux et Windows).
//!
//! Usage : `scandisk [--types|--ages|--search|--duplicates] [dossier]` — sans dossier, affiche la liste
//! des lecteurs ; les options ouvrent directement l'onglet correspondant.

// Sous Windows, pas de console qui s'ouvre avec la fenêtre.
#![windows_subsystem = "windows"]

mod actions;
mod age_view;
mod app;
mod duplicates_view;
mod file_list;
mod format;
mod home;
mod icon;
mod search_view;
mod style;
mod treemap_view;
mod types_view;
mod view;

use eframe::egui;
use scandisk_core::text;

const ICON_SIZE: u32 = 64;

fn main() -> eframe::Result {
    let mut start_tab = app::Tab::Tree;
    let mut initial = None;
    for arg in std::env::args_os().skip(1) {
        match arg.to_str() {
            Some("--types") => start_tab = app::Tab::Types,
            Some("--ages") => start_tab = app::Tab::Ages,
            Some("--search") => start_tab = app::Tab::Search,
            Some("--duplicates") => start_tab = app::Tab::Duplicates,
            _ => initial = Some(std::path::PathBuf::from(arg)),
        }
    }
    let icon = egui::IconData {
        rgba: icon::rgba(ICON_SIZE),
        width: ICON_SIZE,
        height: ICON_SIZE,
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(text::GUI_APP_TITLE)
            .with_app_id("scandisk")
            .with_inner_size([1100.0, 700.0])
            .with_min_inner_size([760.0, 420.0])
            .with_icon(icon),
        ..Default::default()
    };
    eframe::run_native(
        text::GUI_APP_TITLE,
        options,
        Box::new(move |cc| {
            style::apply(&cc.egui_ctx);
            Ok(Box::new(app::ScanDiskApp::new(initial, start_tab)))
        }),
    )
}
