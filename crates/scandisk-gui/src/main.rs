//! ScanDisk : analyse graphique de l'occupation disque (Linux et Windows).
//!
//! Usage : `scandisk [--types|--ages|--search|--duplicates|--migration|--cleanup|--reports]
//! [--compare ANCIENNE.scandisk] [--verify-copy COPIE [--verify-content]]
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
mod cleanup_view;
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

use std::path::{Path, PathBuf};

use eframe::egui;
use scandisk_core::{platform, text};

const ICON_SIZE: u32 = 64;

fn main() -> eframe::Result {
    if elevate_at_launch() {
        return Ok(());
    }
    let Launch {
        start_tab,
        initial,
        compare_with,
        verify_copy,
        verify_content,
    } = Launch::parse(&args());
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
            app.auto_verify = verify_copy.map(|copy| (copy, verify_content));
            app.announce_news(existing_user);
            Ok(Box::new(app))
        }),
    )
}

fn args() -> Vec<String> {
    std::env::args_os()
        .skip(1)
        .map(|a| a.to_string_lossy().into_owned())
        .collect()
}

/// Ligne de commande : onglet ouvert, dossier à analyser (ou analyse à rouvrir), analyse à
/// comparer, copie à vérifier.
struct Launch {
    start_tab: app::Tab,
    initial: Option<PathBuf>,
    compare_with: Option<PathBuf>,
    verify_copy: Option<PathBuf>,
    verify_content: bool,
}

impl Launch {
    fn parse(args: &[String]) -> Launch {
        let mut launch = Launch {
            start_tab: app::Tab::Tree,
            initial: None,
            compare_with: None,
            verify_copy: None,
            verify_content: false,
        };
        let mut args = args.iter();
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--compare" => launch.compare_with = args.next().map(|a| path_arg(a)),
                "--verify-copy" => launch.verify_copy = args.next().map(|a| path_arg(a)),
                "--verify-content" => launch.verify_content = true,
                "--types" => launch.start_tab = app::Tab::Types,
                "--ages" => launch.start_tab = app::Tab::Ages,
                "--search" => launch.start_tab = app::Tab::Search,
                "--duplicates" => launch.start_tab = app::Tab::Duplicates,
                "--migration" => launch.start_tab = app::Tab::Migration,
                "--cleanup" => launch.start_tab = app::Tab::Cleanup,
                "--reports" => launch.start_tab = app::Tab::Reports,
                _ => launch.initial = Some(path_arg(arg)),
            }
        }
        launch
    }
}

/// Chemin reçu en argument. Windows : l'Explorateur (« Analyser avec ScanDisk ») passe un
/// lecteur sous la forme `"C:\"`, que la ligne de commande lit `C:"` : la barre oblique
/// inverse y protège le guillemet. Un nom Windows ne contient jamais de guillemet, donc un
/// guillemet final redevient la barre oblique inverse.
fn path_arg(arg: &str) -> PathBuf {
    match arg.strip_suffix('"').filter(|_| cfg!(windows)) {
        Some(path) => PathBuf::from(format!("{path}\\")),
        None => PathBuf::from(arg),
    }
}

/// Windows : un administrateur reçoit l'invite du contrôle de compte au lancement, pour la
/// lecture directe de la MFT (10 à 20 fois plus rapide). Pas pour un partage réseau : la MFT
/// n'y sert à rien, et une session élevée ne voit pas toujours les lecteurs réseau ni les
/// identifiants du partage. Vrai si ScanDisk a été relancé en administrateur (cette instance
/// s'arrête) ; faux sinon, invite refusée comprise : ScanDisk continue sans élévation.
fn elevate_at_launch() -> bool {
    if !platform::can_elevate() {
        return false;
    }
    let args = args();
    let network = Launch::parse(&args)
        .initial
        .and_then(|target| platform::resolve_arg(&target).ok())
        .is_some_and(|path| disk::is_network(&path));
    if network {
        return false;
    }
    let cwd = std::env::current_dir().unwrap_or_default();
    platform::relaunch_elevated(&elevated_args(&args, &cwd)).is_ok()
}

/// Arguments de la relance en administrateur : l'instance élevée ne démarre pas dans le
/// même dossier, donc les chemins relatifs sont complétés par `cwd`.
fn elevated_args(args: &[String], cwd: &Path) -> Vec<String> {
    args.iter()
        .map(|arg| {
            let relative = !arg.starts_with("--")
                && !platform::is_smb_url(arg)
                && Path::new(arg).is_relative();
            if relative {
                cwd.join(arg).to_string_lossy().into_owned()
            } else {
                arg.clone()
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strings(args: &[&str]) -> Vec<String> {
        args.iter().map(|a| a.to_string()).collect()
    }

    #[test]
    fn launch_arguments_name_the_tab_the_target_and_the_comparison() {
        let launch = Launch::parse(&strings(&[
            "--types",
            "--compare",
            "avant.scandisk",
            "--verify-copy",
            "D:\\Copie",
            "--verify-content",
            "smb://nas/photos",
        ]));
        assert_eq!(launch.verify_copy, Some(PathBuf::from("D:\\Copie")));
        assert!(launch.verify_content);
        assert!(launch.start_tab == app::Tab::Types);
        assert_eq!(launch.initial, Some(PathBuf::from("smb://nas/photos")));
        assert_eq!(launch.compare_with, Some(PathBuf::from("avant.scandisk")));
        let empty = Launch::parse(&[]);
        assert!(empty.start_tab == app::Tab::Tree && empty.initial.is_none());
    }

    #[cfg(windows)]
    #[test]
    fn explorer_drive_argument_keeps_its_backslash() {
        let launch = Launch::parse(&strings(&["C:\"", "--verify-copy", "E:\""]));
        assert_eq!(launch.initial, Some(PathBuf::from("C:\\")));
        assert_eq!(launch.verify_copy, Some(PathBuf::from("E:\\")));
        let folder = Launch::parse(&strings(&["C:\\Users\\Jean"]));
        assert_eq!(folder.initial, Some(PathBuf::from("C:\\Users\\Jean")));
    }

    #[cfg(unix)]
    #[test]
    fn relative_paths_are_completed_for_the_elevated_instance() {
        assert_eq!(
            elevated_args(
                &strings(&[
                    "--compare",
                    "avant.scandisk",
                    "Documents",
                    "/srv",
                    "smb://nas/x"
                ]),
                Path::new("/home/moi"),
            ),
            strings(&[
                "--compare",
                "/home/moi/avant.scandisk",
                "/home/moi/Documents",
                "/srv",
                "smb://nas/x"
            ])
        );
    }
}
