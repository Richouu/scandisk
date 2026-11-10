//! Scan en arrière-plan : un thread dédié parcourt le disque, l'appelant (interface
//! graphique, CLI) reçoit la progression par un canal `crossbeam-channel` et peut lire
//! l'arbre partiel à tout moment.

use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use crossbeam_channel::{Receiver, RecvTimeoutError, Sender};

use crate::model::Tree;
use crate::progress::{CancelToken, Progress, ProgressSnapshot};
use crate::scan::{self, Root, ScanError, ScanOptions};

/// Message envoyé par le thread de scan.
#[derive(Debug, Clone)]
pub enum ScanEvent {
    /// Progression périodique.
    Progress(ProgressSnapshot),
    /// Fin du scan (terminé ou annulé). Toujours le dernier message.
    Finished(ScanSummary),
}

/// Bilan final d'un scan.
#[derive(Debug, Clone)]
pub struct ScanSummary {
    pub cancelled: bool,
    pub progress: ProgressSnapshot,
}

/// Scan en cours d'exécution.
pub struct ScanHandle {
    tree: Arc<Mutex<Tree>>,
    events: Receiver<ScanEvent>,
    cancel: CancelToken,
    progress: Arc<Progress>,
    thread: JoinHandle<()>,
}

/// Démarre un scan dans un thread séparé. `interval` règle la fréquence des messages
/// de progression. Les erreurs de racine (chemin absent…) sont renvoyées immédiatement.
pub fn spawn_scan(
    root: &Path,
    options: ScanOptions,
    interval: Duration,
) -> Result<ScanHandle, ScanError> {
    let root = Root::prepare(root)?;
    let tree = Arc::new(Mutex::new(root.empty_tree()));
    let cancel = CancelToken::new();
    let progress = Arc::new(Progress::new());
    let (tx, events) = crossbeam_channel::unbounded();

    let worker = Worker {
        tree: Arc::clone(&tree),
        cancel: cancel.clone(),
        progress: Arc::clone(&progress),
        tx,
        interval,
    };
    let thread = thread::Builder::new()
        .name("scandisk-scan".into())
        .spawn(move || worker.run(root, &options))
        .map_err(|source| ScanError::Thread { source })?;

    Ok(ScanHandle {
        tree,
        events,
        cancel,
        progress,
        thread,
    })
}

/// État transmis au thread de scan.
struct Worker {
    tree: Arc<Mutex<Tree>>,
    cancel: CancelToken,
    progress: Arc<Progress>,
    tx: Sender<ScanEvent>,
    interval: Duration,
}

impl Worker {
    fn run(self, root: Root, options: &ScanOptions) {
        let (stop_tx, stop_rx) = crossbeam_channel::bounded::<()>(0);
        thread::scope(|ts| {
            ts.spawn(|| self.tick(&stop_rx));
            scan::run(&self.tree, root, options, &self.cancel, &self.progress);
            drop(stop_tx);
        });
        let summary = ScanSummary {
            cancelled: self.cancel.is_cancelled(),
            progress: self.progress.snapshot(),
        };
        // Le destinataire a pu abandonner le scan : rien à faire dans ce cas.
        let _ = self.tx.send(ScanEvent::Finished(summary));
    }

    /// Envoie la progression à intervalle régulier jusqu'à la fin du parcours.
    fn tick(&self, stop: &Receiver<()>) {
        while let Err(RecvTimeoutError::Timeout) = stop.recv_timeout(self.interval) {
            if self
                .tx
                .send(ScanEvent::Progress(self.progress.snapshot()))
                .is_err()
            {
                break;
            }
        }
    }
}

impl ScanHandle {
    /// Arbre partagé, cohérent à tout instant (totaux partiels pendant le scan).
    pub fn tree(&self) -> &Arc<Mutex<Tree>> {
        &self.tree
    }

    /// Canal des événements de progression et de fin.
    pub fn events(&self) -> &Receiver<ScanEvent> {
        &self.events
    }

    /// Demande l'arrêt du scan (les tâches en cours se terminent rapidement).
    pub fn cancel(&self) {
        self.cancel.cancel();
    }

    /// Progression instantanée, sans passer par le canal.
    pub fn progress(&self) -> ProgressSnapshot {
        self.progress.snapshot()
    }

    pub fn is_finished(&self) -> bool {
        self.thread.is_finished()
    }

    /// Attend la fin du scan et récupère l'arbre.
    pub fn join(self) -> Tree {
        // Un panic du thread de scan laisse un arbre partiel mais exploitable.
        let _ = self.thread.join();
        match Arc::try_unwrap(self.tree) {
            Ok(mutex) => mutex.into_inner().unwrap_or_else(PoisonError::into_inner),
            Err(shared) => shared
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone(),
        }
    }
}
