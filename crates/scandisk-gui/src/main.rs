//! ScanDisk : analyse graphique de l'occupation disque (Linux et Windows).
//!
//! Usage : `scandisk [--types|--ages|--search|--duplicates|--migration|--cleanup|--reports]
//! [--programs] [--compare ANCIENNE.scandisk] [--verify-copy COPIE [--verify-content]]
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
mod crash;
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
mod programs_view;
mod search_view;
mod style;
mod treemap_view;
mod types_view;
mod view;
mod window;

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

use eframe::egui;
use eframe::egui_wgpu::{WgpuConfiguration, WgpuSetup, WgpuSetupCreateNew};
use eframe::wgpu;
use scandisk_core::{platform, text, uninstall};

const ICON_SIZE: u32 = 64;

fn main() -> ExitCode {
    if let Some((uninstall::RELAY_OPTION, arguments)) = args()
        .split_first()
        .map(|(option, arguments)| (option.as_str(), arguments))
    {
        return ExitCode::from(uninstall::relay(arguments, &platform::NativeSystem).code());
    }
    let crash_log = prefs::crash_log();
    crash::install(crash_log.clone());
    if elevate_at_launch() {
        return ExitCode::SUCCESS;
    }
    let error = match start(Rendering::Default) {
        Ok(()) => return ExitCode::SUCCESS,
        // Sans moteur d'affichage utilisable (pilote défaillant, session sans GPU), un second
        // essai avec le rendu logiciel de Windows (WARP), qui ne dépend d'aucun pilote.
        Err(eframe::Error::Wgpu(first)) if cfg!(windows) => {
            crash::record(
                crash_log.as_deref(),
                text::CRASH_FALLBACK.get(),
                &text::crash_first_attempt(&first),
            );
            match start(Rendering::Software) {
                Ok(()) => return ExitCode::SUCCESS,
                Err(error) => error,
            }
        }
        Err(error) => error,
    };
    crash::report_error(crash_log.as_deref(), &error);
    ExitCode::FAILURE
}

/// Moteur d'affichage demandé à wgpu.
#[derive(Clone, Copy)]
enum Rendering {
    /// Choix de wgpu : carte graphique, sinon adaptateur logiciel.
    Default,
    /// DirectX 12 sur l'adaptateur logiciel de Windows (WARP) uniquement.
    Software,
}

impl Rendering {
    fn wgpu_options(self) -> WgpuConfiguration {
        let mut options = WgpuConfiguration::default()
            .with_surface_config(eframe::egui_wgpu::SurfaceConfig::LOW_LATENCY);
        if let Rendering::Software = self {
            let mut setup = WgpuSetupCreateNew::without_display_handle();
            setup.instance_descriptor.backends = wgpu::Backends::DX12;
            setup.native_adapter_selector = Some(Arc::new(|adapters, _surface| {
                adapters
                    .iter()
                    .find(|adapter| adapter.get_info().device_type == wgpu::DeviceType::Cpu)
                    .cloned()
                    .ok_or_else(|| text::CRASH_NO_SOFTWARE_ADAPTER.get().to_owned())
            }));
            options.wgpu_setup = WgpuSetup::CreateNew(setup);
        }
        options
    }
}

fn start(rendering: Rendering) -> eframe::Result {
    let Launch {
        start_tab,
        initial,
        compare_with,
        verify_copy,
        verify_content,
        programs,
    } = Launch::parse(&args());
    let icon = egui::IconData {
        rgba: icon::rgba(ICON_SIZE),
        width: ICON_SIZE,
        height: ICON_SIZE,
    };
    let existing_user = prefs::stored();
    let prefs = prefs::Prefs::load();
    scandisk_core::lang::set(prefs.ui_language());
    let (size, position) = window::initial(&prefs);
    let mut viewport = egui::ViewportBuilder::default()
        .with_title(text::GUI_APP_TITLE.get())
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
        wgpu_options: rendering.wgpu_options(),
        ..Default::default()
    };
    eframe::run_native(
        text::GUI_APP_TITLE.get(),
        options,
        Box::new(move |cc| {
            style::apply(&cc.egui_ctx);
            let mut app =
                app::ScanDiskApp::with_prefs(initial, start_tab, &cc.egui_ctx, prefs, true);
            app.auto_compare = compare_with;
            app.auto_verify = verify_copy.map(|copy| (copy, verify_content));
            app.show_programs(programs);
            app.announce_news(existing_user);
            Ok(Box::new(app))
        }),
    )
}

fn args() -> Vec<String> {
    platform::command_line(std::env::args_os())
        .into_iter()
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
    /// Écran « Programmes » (Windows).
    programs: bool,
}

impl Launch {
    fn parse(args: &[String]) -> Launch {
        let mut launch = Launch {
            start_tab: app::Tab::Tree,
            initial: None,
            compare_with: None,
            verify_copy: None,
            verify_content: false,
            programs: false,
        };
        let mut args = args.iter();
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--compare" => launch.compare_with = args.next().map(platform::path_arg),
                "--verify-copy" => launch.verify_copy = args.next().map(platform::path_arg),
                "--verify-content" => launch.verify_content = true,
                "--programs" => launch.programs = true,
                "--types" => launch.start_tab = app::Tab::Types,
                "--ages" => launch.start_tab = app::Tab::Ages,
                "--search" => launch.start_tab = app::Tab::Search,
                "--duplicates" => launch.start_tab = app::Tab::Duplicates,
                "--migration" => launch.start_tab = app::Tab::Migration,
                "--cleanup" => launch.start_tab = app::Tab::Cleanup,
                "--reports" => launch.start_tab = app::Tab::Reports,
                _ => launch.initial = Some(platform::path_arg(arg)),
            }
        }
        launch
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
                Path::new("/opt/moi"),
            ),
            strings(&[
                "--compare",
                "/opt/moi/avant.scandisk",
                "/opt/moi/Documents",
                "/srv",
                "smb://nas/x"
            ])
        );
    }
}
