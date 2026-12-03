//! ScanDisk : analyse graphique de l'occupation disque (Linux et Windows).
//!
//! Usage : `scandisk [--types|--ages|--search|--duplicates|--migration|--reports]
//! [--compare ANCIENNE.scandisk]
//! [dossier | smb://serveur/partage | analyse.scandisk]` — sans argument, affiche la liste
//! des lecteurs ; un fichier `.scandisk` est rouvert ; les options ouvrent directement
//! l'onglet voulu.

// Sous Windows, pas de console qui s'ouvre avec la fenêtre.
#![windows_subsystem = "windows"]

mod actions;
mod age_view;
mod app;
mod changes_view;
mod chart_view;
mod disk;
mod duplicates_view;
mod file_list;
mod format;
mod help;
mod home;
mod icon;
mod icons;
mod migration_view;
mod prefs;
mod search_view;
mod style;
mod treemap_view;
mod types_view;
mod view;
mod window;

use eframe::egui;
use scandisk_core::text;

const ICON_SIZE: u32 = 64;

fn main() -> eframe::Result {
    let mut start_tab = app::Tab::Tree;
    let mut initial = None;
    let mut compare_with = None;
    let mut args = std::env::args_os().skip(1);
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--compare") => compare_with = args.next().map(std::path::PathBuf::from),
            Some("--types") => start_tab = app::Tab::Types,
            Some("--ages") => start_tab = app::Tab::Ages,
            Some("--search") => start_tab = app::Tab::Search,
            Some("--duplicates") => start_tab = app::Tab::Duplicates,
            Some("--migration") => start_tab = app::Tab::Migration,
            Some("--reports") => start_tab = app::Tab::Reports,
            _ => initial = Some(std::path::PathBuf::from(arg)),
        }
    }
    let icon = egui::IconData {
        rgba: icon::rgba(ICON_SIZE),
        width: ICON_SIZE,
        height: ICON_SIZE,
    };
    let existing_user = prefs::stored();
    let prefs = prefs::Prefs::load();
    let (size, position) = window::initial(&prefs);
    let mut viewport = egui::ViewportBuilder::default()
        .with_title(text::GUI_APP_TITLE)
        .with_app_id("org.scandisk.ScanDisk")
        .with_inner_size(size)
        .with_min_inner_size(window::MIN_SIZE)
        .with_icon(icon);
    if let Some(position) = position {
        viewport = viewport.with_position(position);
    }
    let options = eframe::NativeOptions {
        viewport,
        centered: position.is_none(),
        ..Default::default()
    };
    eframe::run_native(
        text::GUI_APP_TITLE,
        options,
        Box::new(move |cc| {
            style::apply(&cc.egui_ctx);
            let mut app =
                app::ScanDiskApp::with_prefs(initial, start_tab, &cc.egui_ctx, prefs, true);
            app.auto_compare = compare_with;
            app.announce_news(existing_user);
            Ok(Box::new(app))
        }),
    )
}
