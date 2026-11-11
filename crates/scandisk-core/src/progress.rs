//! Annulation et progression d'un scan, partagées entre les threads de travail et
//! l'appelant (CLI, interface graphique).

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

/// Jeton d'annulation : un simple drapeau atomique partagé.
#[derive(Debug, Clone, Default)]
pub struct CancelToken(Arc<AtomicBool>);

impl CancelToken {
    pub fn new() -> CancelToken {
        CancelToken::default()
    }

    pub fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

/// Compteurs de progression mis à jour par les threads de scan.
#[derive(Debug)]
pub struct Progress {
    start: Instant,
    files: AtomicU64,
    dirs: AtomicU64,
    bytes: AtomicU64,
    errors: AtomicU64,
    current: Mutex<PathBuf>,
    /// Le scan a lu directement la MFT NTFS.
    fast_ntfs: AtomicBool,
}

impl Default for Progress {
    fn default() -> Progress {
        Progress::new()
    }
}

impl Progress {
    pub fn new() -> Progress {
        Progress {
            start: Instant::now(),
            files: AtomicU64::new(0),
            dirs: AtomicU64::new(0),
            bytes: AtomicU64::new(0),
            errors: AtomicU64::new(0),
            current: Mutex::new(PathBuf::new()),
            fast_ntfs: AtomicBool::new(false),
        }
    }

    pub(crate) fn add(&self, files: u64, dirs: u64, bytes: u64) {
        self.files.fetch_add(files, Ordering::Relaxed);
        self.dirs.fetch_add(dirs, Ordering::Relaxed);
        self.bytes.fetch_add(bytes, Ordering::Relaxed);
    }

    /// Signale que la MFT a été lue directement (scan rapide NTFS, Windows seulement).
    #[cfg_attr(not(windows), allow(dead_code))]
    pub(crate) fn set_fast_ntfs(&self) {
        self.fast_ntfs.store(true, Ordering::Relaxed);
    }

    pub(crate) fn add_error(&self) {
        self.errors.fetch_add(1, Ordering::Relaxed);
    }

    pub(crate) fn set_current(&self, path: &std::path::Path) {
        let mut current = self.current.lock().unwrap_or_else(PoisonError::into_inner);
        current.clear();
        current.push(path);
    }

    /// Nombre d'erreurs d'accès rencontrées jusqu'ici.
    pub fn errors(&self) -> u64 {
        self.errors.load(Ordering::Relaxed)
    }

    /// Photographie cohérente (à peu près) des compteurs.
    pub fn snapshot(&self) -> ProgressSnapshot {
        ProgressSnapshot {
            files: self.files.load(Ordering::Relaxed),
            dirs: self.dirs.load(Ordering::Relaxed),
            bytes: self.bytes.load(Ordering::Relaxed),
            errors: self.errors.load(Ordering::Relaxed),
            elapsed: self.start.elapsed(),
            fast_ntfs: self.fast_ntfs.load(Ordering::Relaxed),
            current_path: self
                .current
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone(),
        }
    }
}

/// État de la progression à un instant donné.
#[derive(Debug, Clone, Default)]
pub struct ProgressSnapshot {
    /// Fichiers vus (liens compris).
    pub files: u64,
    /// Dossiers vus.
    pub dirs: u64,
    /// Octets (taille logique) comptés, hors doublons de liens durs.
    pub bytes: u64,
    /// Erreurs d'accès.
    pub errors: u64,
    pub elapsed: Duration,
    /// Vrai si la MFT NTFS a été lue directement (Windows, administrateur).
    pub fast_ntfs: bool,
    /// Dernier dossier en cours de lecture.
    pub current_path: PathBuf,
}

impl ProgressSnapshot {
    /// Débit moyen en éléments (fichiers + dossiers) par seconde.
    pub fn items_per_sec(&self) -> f64 {
        let secs = self.elapsed.as_secs_f64();
        if secs <= 0.0 {
            0.0
        } else {
            (self.files + self.dirs) as f64 / secs
        }
    }
}
