//! Journal des plantages. Sous Windows, la fenêtre n'a pas de console : une erreur au
//! démarrage (aucun moteur d'affichage utilisable) ou une panique fermait ScanDisk sans un mot,
//! et un double-clic semblait ne rien faire. Chaque incident est ajouté au journal
//! ([`crate::prefs::crash_log`]) avec la version et l'heure ; un arrêt est aussi annoncé par
//! une boîte de dialogue sous Windows.

use std::backtrace::Backtrace;
use std::fmt::Display;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use scandisk_core::text;

/// Au-delà, le journal repart de zéro (l'ancien est gardé en `.log.old`).
const MAX_LOG_BYTES: u64 = 1024 * 1024;

/// Installe le journal des paniques, en plus de la sortie d'erreur habituelle. Une panique du
/// fil principal, qui arrête ScanDisk, est aussi annoncée par une boîte de dialogue.
pub fn install(path: Option<PathBuf>) {
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let thread = std::thread::current();
        let detail = format!(
            "{}\n{info}\n{}",
            text::crash_thread(thread.name().unwrap_or(text::CRASH_UNNAMED_THREAD.get())),
            Backtrace::force_capture()
        );
        let saved = record(path.as_deref(), text::CRASH_PANIC.get(), &detail);
        default(info);
        if thread.name() == Some("main") {
            let text = message(&info.to_string(), saved);
            // Dans un fil à part : la panique peut survenir pendant que la fenêtre traite un
            // message, et la boîte ne doit pas faire repasser ses messages par elle.
            let _ = std::thread::spawn(move || show(&text)).join();
        }
    }));
}

/// Ajoute une entrée au journal `path` ; renvoie le chemin si l'écriture a réussi.
pub fn record<'a>(path: Option<&'a Path>, kind: &str, detail: &str) -> Option<&'a Path> {
    let path = path?;
    let entry = format!(
        "{}  ScanDisk {}, {kind}\n{detail}\n\n",
        chrono::Local::now().format("%Y-%m-%d %H:%M:%S"),
        env!("CARGO_PKG_VERSION"),
    );
    match append(path, &entry) {
        Ok(()) => Some(path),
        Err(error) => {
            eprintln!("{}", text::crash_log_failed(path, &error));
            None
        }
    }
}

/// Erreur qui arrête ScanDisk : écrite sur la sortie d'erreur, ajoutée au journal et montrée
/// dans une boîte de dialogue sous Windows.
pub fn report_error(path: Option<&Path>, error: &dyn Display) {
    show(&stop(path, error));
}

/// Aucun affichage possible, même celui de secours : la boîte le dit et renvoie à la ligne de
/// commande. L'erreur technique reste dans le journal.
pub fn report_no_display(path: Option<&Path>, error: &dyn Display) {
    show(&no_display(path, error));
}

/// Écrit l'erreur sur la sortie d'erreur et dans le journal ; renvoie le texte de la boîte.
fn stop(path: Option<&Path>, error: &dyn Display) -> String {
    let saved = log_stop(path, error);
    message(&error.to_string(), saved)
}

fn no_display(path: Option<&Path>, error: &dyn Display) -> String {
    let saved = log_stop(path, error);
    message(text::CRASH_NO_DISPLAY.get(), saved)
}

fn log_stop<'a>(path: Option<&'a Path>, error: &dyn Display) -> Option<&'a Path> {
    eprintln!("{}", text::error_line(error));
    record(path, text::CRASH_STOP.get(), &error.to_string())
}

fn message(detail: &str, log: Option<&Path>) -> String {
    let mut message = format!("{}\n\n{detail}", text::CRASH_CANNOT_CONTINUE);
    if let Some(log) = log {
        message.push_str(&format!(
            "\n\n{}\n{}",
            text::CRASH_DETAILS_SAVED,
            log.display()
        ));
    }
    message
}

#[cfg(windows)]
fn show(text: &str) {
    rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Error)
        .set_title("ScanDisk")
        .set_description(text)
        .set_buttons(rfd::MessageButtons::Ok)
        .show();
}

#[cfg(not(windows))]
fn show(_text: &str) {}

fn append(path: &Path, entry: &str) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    if fs::metadata(path).is_ok_and(|meta| meta.len() > MAX_LOG_BYTES) {
        fs::rename(path, path.with_extension("log.old"))?;
    }
    OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?
        .write_all(entry.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_log(name: &str) -> (PathBuf, PathBuf) {
        let dir = std::env::temp_dir().join(format!("scandisk-{name}-{}", std::process::id()));
        let path = dir.join("prefs").join("crash.log");
        (dir, path)
    }

    #[test]
    fn a_startup_error_is_written_to_the_log() {
        let (dir, path) = temp_log("erreur");
        record(
            Some(&path),
            "repli sur le rendu logiciel",
            "première tentative : vulkan",
        );
        // stop() et non report_error() : sous Windows, la boîte attendrait un clic.
        let text = stop(Some(&path), &"aucun moteur d'affichage");
        let log = fs::read_to_string(&path).unwrap();
        fs::remove_dir_all(&dir).unwrap();
        assert!(
            log.contains(concat!("ScanDisk ", env!("CARGO_PKG_VERSION"))),
            "{log}"
        );
        let fallback = log.find("repli sur le rendu logiciel").expect("repli noté");
        let stop = log.find("arrêt sur erreur").expect("arrêt noté");
        assert!(fallback < stop, "{log}");
        assert!(log.contains("aucun moteur d'affichage"), "{log}");
        assert!(text.ends_with(&path.display().to_string()), "{text}");
    }

    #[test]
    fn without_any_display_the_message_points_to_the_command_line() {
        let (dir, path) = temp_log("affichage");
        let text = no_display(Some(&path), &"WGPU error: Adapter selection failed");
        let log = fs::read_to_string(&path).unwrap();
        fs::remove_dir_all(&dir).unwrap();
        assert!(log.contains("WGPU error"), "{log}");
        assert!(!text.contains("WGPU"), "{text}");
        assert!(text.contains("carte graphique"), "{text}");
        assert!(text.contains("scandisk-cli.exe"), "{text}");
        assert!(text.ends_with(&path.display().to_string()), "{text}");
    }

    #[test]
    fn a_panic_is_written_to_the_log() {
        let (dir, path) = temp_log("panique");
        install(Some(path.clone()));
        let result = std::thread::Builder::new()
            .name("essai".into())
            .spawn(|| panic!("panique d'essai"))
            .unwrap()
            .join();
        let _ = std::panic::take_hook();
        assert!(result.is_err());
        let log = fs::read_to_string(&path).unwrap();
        fs::remove_dir_all(&dir).unwrap();
        assert!(log.contains("fil « essai »"), "{log}");
        assert!(log.contains("panique d'essai"), "{log}");
    }

    #[test]
    fn the_message_names_the_log() {
        let text = message("aucun moteur d'affichage", Some(Path::new("crash.log")));
        assert!(text.starts_with("ScanDisk n'a pas pu continuer."), "{text}");
        assert!(text.contains("aucun moteur d'affichage"), "{text}");
        assert!(text.ends_with("crash.log"), "{text}");
        assert!(!message("x", None).contains("Détails"));
    }
}
