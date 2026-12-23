//! Annonce d'une version plus récente : bandeau et réglage.
//!
//! La lecture, les contrôles et la mémoire sont dans la crate `update-notice`. Sans vraie clé
//! publique dans `packaging/update-notice.conf`, rien n'est affiché et aucune requête ne part.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crossbeam_channel::{Receiver, TryRecvError};
use eframe::egui;
use scandisk_core::filter::now_secs;
use scandisk_core::text;
use update_notice::{Checker, Error, Program, Status, Trigger, Version};

use crate::help::VERSION;
use crate::icons;
use crate::palette::Palette;

const PROGRAM: Program = Program {
    config: include_str!("../../../packaging/update-notice.conf"),
    installed: VERSION,
};
/// Rythme auquel une fenêtre restée ouverte regarde si la vérification du jour est à faire.
const TICK: Duration = Duration::from_secs(15 * 60);

/// Largeur à partir de laquelle les boutons du bandeau tiennent à droite de l'annonce.
const BANNER_ROW: f32 = 540.0;

/// Réponse au bandeau.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    Open,
    Ignore,
}

#[derive(Default)]
pub struct Updates {
    /// `None` sans clé publique ou sans dossier de préférences : la fonction est inactive.
    checker: Option<Arc<Checker>>,
    running: Option<Receiver<(Trigger, Result<Status, Error>)>>,
    /// Prochain regard sur la vérification du jour ; tout de suite au lancement.
    next: Option<Instant>,
    /// Version du bandeau.
    announced: Option<Version>,
    /// Dernière version annoncée, même ignorée ou déjà installée.
    latest: Option<Version>,
    /// Réponse à « Vérifier maintenant », montrée jusqu'à la prochaine réussite.
    failure: Option<Error>,
    /// Ouverture demandée : l'adresse, et la réussite quand elle est connue.
    opening: Option<(String, Receiver<bool>)>,
}

impl Updates {
    /// `file` : mémoire des annonces. Ce qui est déjà connu est montré sans attendre.
    pub fn new(file: Option<PathBuf>) -> Updates {
        let mut updates = Updates {
            checker: file
                .and_then(|file| Checker::new(PROGRAM, file))
                .map(Arc::new),
            ..Updates::default()
        };
        if let Some(checker) = &updates.checker {
            let status = checker.status();
            updates.show(&status);
        }
        updates
    }

    pub fn active(&self) -> bool {
        self.checker.is_some()
    }

    pub fn checking(&self) -> bool {
        self.running.is_some()
    }

    fn show(&mut self, status: &Status) {
        self.announced = status.announced.as_ref().map(|notice| notice.version);
        self.latest = status.latest.as_ref().map(|notice| notice.version);
    }

    /// À chaque image : reçoit la réponse attendue, puis fait la vérification du jour si
    /// `automatic` le permet et qu'elle reste à faire. `confirm` relit alors le choix enregistré,
    /// qu'une autre fenêtre a pu changer. Rend le choix en vigueur.
    pub fn poll(
        &mut self,
        ctx: &egui::Context,
        automatic: bool,
        confirm: impl FnOnce() -> bool,
    ) -> bool {
        let received = self.running.as_ref().map(Receiver::try_recv);
        match received {
            Some(Ok((trigger, result))) => {
                self.running = None;
                self.receive(trigger, result);
            }
            Some(Err(TryRecvError::Disconnected)) => self.running = None,
            _ => {}
        }
        let Some(checker) = self.checker.as_ref().filter(|_| automatic) else {
            // Case recochée : sans attendre le prochain regard.
            self.next = None;
            return automatic;
        };
        let now = Instant::now();
        if self.next.is_none_or(|next| next <= now) {
            let due = checker.due(seconds());
            self.next = Some(now + TICK);
            if due {
                if !confirm() {
                    self.next = None;
                    return false;
                }
                self.check(ctx, Trigger::Daily);
            }
        }
        if let Some(next) = self.next {
            ctx.request_repaint_after(next.saturating_duration_since(now));
        }
        true
    }

    /// Une vérification automatique qui échoue ne dit rien ; seule celle demandée par
    /// l'utilisateur affiche son échec, dans les réglages.
    fn receive(&mut self, trigger: Trigger, result: Result<Status, Error>) {
        match result {
            Ok(status) => {
                self.failure = None;
                self.show(&status);
            }
            Err(error) if trigger == Trigger::Manual => self.failure = Some(error),
            Err(_) => {}
        }
    }

    /// Cherche dans un autre thread : la requête peut durer.
    pub fn check(&mut self, ctx: &egui::Context, trigger: Trigger) {
        let Some(checker) = self.checker.as_ref().filter(|_| self.running.is_none()) else {
            return;
        };
        let (checker, ctx) = (Arc::clone(checker), ctx.clone());
        let (tx, rx) = crossbeam_channel::bounded(1);
        self.running = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send((trigger, checker.check(seconds(), trigger)));
            ctx.request_repaint();
        });
    }

    /// Bandeau sous la barre d'outils ; rien sans version annoncée.
    pub fn banner(&self, ui: &mut egui::Ui) -> Option<Choice> {
        let version = self.announced?;
        let mut choice = None;
        crate::app::banner_panel(ui, "update", |ui| {
            let palette = Palette::of(ui);
            crate::app::news(palette).show(ui, |ui| {
                let available = text::GUI_UPDATE_AVAILABLE.fill(version);
                if ui.available_width() < BANNER_ROW {
                    ui.set_width(ui.available_width());
                    ui.add(egui::Label::new(available).wrap());
                    ui.add_space(10.0 - ui.spacing().item_spacing.y);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = egui::Vec2::splat(10.0);
                        if icons::plain(ui, text::GUI_UPDATE_OPEN.get()).clicked() {
                            choice = Some(Choice::Open);
                        }
                        if icons::plain(ui, text::GUI_UPDATE_IGNORE.get()).clicked() {
                            choice = Some(Choice::Ignore);
                        }
                    });
                    return;
                }
                ui.horizontal(|ui| {
                    ui.label(available);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if icons::plain(ui, text::GUI_UPDATE_IGNORE.get()).clicked() {
                            choice = Some(Choice::Ignore);
                        }
                        if icons::plain(ui, text::GUI_UPDATE_OPEN.get()).clicked() {
                            choice = Some(Choice::Open);
                        }
                    });
                });
            });
        });
        choice
    }

    #[cfg(test)]
    pub fn announcing(version: &str) -> Updates {
        Updates {
            announced: Version::parse(version),
            ..Updates::default()
        }
    }

    /// Ouvre la page exacte de la version annoncée, dans un autre thread.
    pub fn open(&mut self, ctx: &egui::Context) {
        let (Some(checker), Some(version)) = (&self.checker, self.announced) else {
            return;
        };
        let (page, ctx) = (checker.page(version), ctx.clone());
        let (tx, rx) = crossbeam_channel::bounded(1);
        self.opening = Some((page.clone(), rx));
        std::thread::spawn(move || {
            let _ = tx.send(crate::actions::open_page(&page));
            ctx.request_repaint();
        });
    }

    /// Adresse de la page que le navigateur n'a pas pu ouvrir, rendue une seule fois.
    pub fn unopened(&mut self) -> Option<String> {
        let opened = self.opening.as_ref()?.1.try_recv();
        if opened == Err(TryRecvError::Empty) {
            return None;
        }
        let (page, _) = self.opening.take()?;
        (opened != Ok(true)).then_some(page)
    }

    /// N'annonce plus cette version. Faux si ce choix n'a pas pu être enregistré : il ne vaut
    /// alors que jusqu'à la fermeture.
    pub fn ignore(&mut self) -> bool {
        let (Some(checker), Some(version)) = (&self.checker, self.announced) else {
            return true;
        };
        let result = checker.ignore(version);
        let status = checker.status();
        self.show(&status);
        result.is_ok_and(|status| status.saved)
    }

    /// Résultat de la recherche, vide avant la première. Jamais « vous êtes à jour » : une
    /// annonce peut manquer.
    pub fn result(&self) -> String {
        match (&self.failure, self.latest) {
            (Some(Error::NoClient), _) => text::GUI_UPDATE_NO_CURL.get().to_owned(),
            (Some(_), _) => text::GUI_UPDATE_FAILED.get().to_owned(),
            (None, None) => String::new(),
            (None, Some(version)) if Version::parse(VERSION).is_some_and(|here| version > here) => {
                text::GUI_UPDATE_AVAILABLE.fill(version)
            }
            (None, Some(_)) => text::GUI_UPDATE_NONE.get().to_owned(),
        }
    }
}

fn seconds() -> u64 {
    u64::try_from(now_secs()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use scandisk_core::lang::{Lang, scoped};

    fn version(text: &str) -> Version {
        Version::parse(text).expect("version")
    }

    /// Une image du bandeau : textes dessinés, puis réponse au clic en `click`.
    fn frame(
        ctx: &egui::Context,
        updates: &Updates,
        events: Vec<egui::Event>,
    ) -> (Vec<(String, egui::Pos2)>, Option<Choice>) {
        fn collect(shape: &egui::Shape, out: &mut Vec<(String, egui::Pos2)>) {
            match shape {
                egui::Shape::Text(text) => out.push((
                    text.galley.text().to_owned(),
                    text.pos + text.galley.rect.center().to_vec2(),
                )),
                egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| collect(s, out)),
                _ => {}
            }
        }
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(800.0, 600.0),
            )),
            events,
            ..Default::default()
        };
        let mut choice = None;
        let mut output = ctx.run_ui(raw, |ui| choice = choice.or(updates.banner(ui)));
        output.textures_delta.clear();
        let mut texts = Vec::new();
        for clipped in &output.shapes {
            collect(&clipped.shape, &mut texts);
        }
        (texts, choice)
    }

    #[test]
    fn the_banner_is_short_and_its_buttons_answer() {
        let _fr = scoped(Lang::Fr);
        let ctx = egui::Context::default();
        let mut updates = Updates::default();
        assert!(
            frame(&ctx, &updates, vec![]).0.is_empty(),
            "rien à annoncer"
        );
        updates.announced = Some(version("9.0.0"));
        frame(&ctx, &updates, vec![]);
        let (texts, _) = frame(&ctx, &updates, vec![]);
        let mut shown: Vec<&str> = texts.iter().map(|(text, _)| text.as_str()).collect();
        shown.sort_unstable();
        assert_eq!(
            shown,
            [
                "Ignorer cette version",
                "Mise à jour disponible : ScanDisk 9.0.0",
                "Voir la version"
            ]
        );
        for (label, expected) in [
            ("Voir la version", Choice::Open),
            ("Ignorer cette version", Choice::Ignore),
        ] {
            let pos = texts
                .iter()
                .find(|(text, _)| text == label)
                .map(|(_, pos)| *pos)
                .expect("bouton");
            let press = |pressed| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            frame(&ctx, &updates, vec![egui::Event::PointerMoved(pos)]);
            frame(&ctx, &updates, vec![press(true)]);
            assert_eq!(frame(&ctx, &updates, vec![press(false)]).1, Some(expected));
        }
    }

    #[test]
    fn the_result_is_one_short_line() {
        let _en = scoped(Lang::En);
        let mut updates = Updates::default();
        assert_eq!(updates.result(), "", "avant la première recherche");
        updates.latest = Some(version(VERSION));
        assert_eq!(updates.result(), "No new version found.");
        updates.latest = Some(version("9.0.0"));
        assert_eq!(updates.result(), "Update available: ScanDisk 9.0.0");
        updates.receive(Trigger::Daily, Err(Error::Unreachable));
        assert_eq!(updates.result(), "Update available: ScanDisk 9.0.0");
        updates.receive(Trigger::Manual, Err(Error::Unreachable));
        assert_eq!(updates.result(), "Could not check.");
    }

    #[test]
    fn a_page_that_did_not_open_is_given_once() {
        let mut updates = Updates::default();
        for (answer, shown) in [(false, Some("https://exemple.test/")), (true, None)] {
            let (tx, rx) = crossbeam_channel::bounded(1);
            updates.opening = Some(("https://exemple.test/".to_owned(), rx));
            assert_eq!(updates.unopened(), None, "pas encore de réponse");
            tx.send(answer).expect("réponse");
            assert_eq!(updates.unopened().as_deref(), shown);
            assert_eq!(updates.unopened(), None);
        }
    }

    /// Case décochée : aucune recherche ne part ; et sans fichier de mémoire, jamais.
    #[test]
    fn nothing_is_sent_when_the_check_is_off() {
        let ctx = egui::Context::default();
        let dir = tempfile::tempdir().expect("dossier");
        let mut updates = Updates::new(Some(dir.path().join("avis.json")));
        assert!(updates.active(), "la clé intégrée est acceptée");
        assert!(!updates.poll(&ctx, false, || true));
        assert!(!updates.checking());
        assert!(updates.next.is_none());
        // Case décochée dans une autre fenêtre depuis le démarrage de celle-ci.
        assert!(!updates.poll(&ctx, true, || false));
        assert!(!updates.checking());
        let mut inactive = Updates::new(None);
        assert!(inactive.poll(&ctx, true, || true));
        inactive.check(&ctx, Trigger::Manual);
        assert!(!inactive.checking());
        assert_eq!(std::fs::read_dir(dir.path()).expect("dossier").count(), 0);
    }
}
