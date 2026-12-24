//! Écran « Nettoyage » : ce qui peut libérer de la place (D1), par catégorie, avec le
//! total, une explication et l'outil du système qui s'en charge. ScanDisk ne supprime
//! rien lui-même, à part la corbeille, après confirmation.

use std::io;
use std::path::Path;

use crossbeam_channel::Receiver;
use eframe::egui::{self, Rect, Vec2};
use scandisk_core::cleanup::{self, Category, Found, Remedy};
use scandisk_core::platform::{self, BinContents};
use scandisk_core::text::{self, COLON, QUESTION_MARK};
use scandisk_core::{Tree, format_size};

use crate::actions;
use crate::file_list::{FileList, header};
use crate::fonts::Weighted;
use crate::format;
use crate::icons::{self, Icon};
use crate::migration_view::kind_row;
use crate::view::{DisplayOptions, MenuState, ViewAction, empty_state};
use crate::widgets::follow_focus;

/// Colonne de la place à libérer.
const COLUMNS: [f32; 1] = [100.0];
/// Largeur minimale du libellé d'une catégorie.
const LABEL_MIN: f32 = 240.0;
/// Hauteur sous laquelle toute la page défile, au lieu de la seule liste des catégories.
const LOW_PAGE: f32 = 300.0;
/// Hauteur gardée alors par le détail d'une catégorie.
const DETAIL_MIN: f32 = 240.0;

fn icon(category: Category) -> Icon {
    match category {
        Category::RecycleBin | Category::OtherRecycleBins => Icon::Trash,
        Category::WindowsOld | Category::WindowsUpdate => Icon::Drive,
        Category::RestorePoints => Icon::Shield,
        Category::BrowserCache | Category::TeamsCache | Category::AppCache => Icon::Clock,
        Category::PackageCache | Category::Journal => Icon::Report,
        Category::Temp => Icon::File,
    }
}

/// Fin du clic sur « Vider » : la corbeille, mesurée de nouveau dans le même thread, a
/// été vidée (ou le vidage a échoué), ou bien elle avait changé et rien n'a été vidé.
enum Emptying {
    Done(io::Result<()>),
    Changed(io::Result<BinContents>),
}

/// État de l'écran.
#[derive(Default)]
pub struct CleanupView {
    pub(crate) found: Option<Vec<Found>>,
    pub selected: Option<Category>,
    pub list: FileList,
    /// Ce que le système viderait, mesuré après le clic sur « Vider la corbeille… » :
    /// la confirmation est alors affichée.
    pub confirm_empty: Option<BinContents>,
    measuring: Option<Receiver<io::Result<BinContents>>>,
    /// La mesure refaite au clic différait : la confirmation affiche le nouveau total.
    bin_changed: bool,
    measure_failed: Option<String>,
    /// Mesure de la corbeille (`platform::recycle_bin_contents` ; remplacée en test).
    pub(crate) measure_bin: Option<fn(&Path) -> io::Result<BinContents>>,
    /// Liste de premier niveau relue juste avant le vidage
    /// (`platform::recycle_bin_listing` ; remplacée en test).
    pub(crate) list_bin: Option<fn(&Path) -> io::Result<u64>>,
    /// Vidage de la corbeille (`platform::empty_recycle_bin` ; remplacé en test).
    pub(crate) empty_bin: Option<fn(&Path) -> io::Result<()>>,
    emptying: Option<Receiver<Emptying>>,
    /// Résultat du dernier vidage de la corbeille.
    pub emptied: Option<Result<(), String>>,
    /// Lignes des catégories au dernier affichage (tests).
    pub(crate) rows: Vec<(Category, Rect)>,
    /// Message du dernier vidage au dernier affichage (tests).
    pub(crate) emptied_rect: Option<Rect>,
    /// Bouton « Vider la corbeille… » au dernier affichage (tests).
    pub(crate) empty_button: Option<Rect>,
    /// Question de la confirmation au dernier affichage (tests).
    pub(crate) confirm_text: Option<String>,
    /// Bouton « Vider » de la confirmation au dernier affichage (tests).
    pub(crate) yes_button: Option<Rect>,
}

impl CleanupView {
    /// L'arbre a changé : tout sera recalculé au prochain affichage.
    pub fn invalidate(&mut self) {
        self.found = None;
    }

    /// Ce qui peut partir (calculé au premier affichage après chaque analyse).
    pub fn found(&mut self, tree: &Tree) -> &[Found] {
        self.found.get_or_insert_with(|| cleanup::find(tree))
    }

    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        tree: &Tree,
        opts: DisplayOptions,
        menu: MenuState,
        actions: &mut Vec<ViewAction>,
    ) {
        self.rows.clear();
        self.empty_button = None;
        self.confirm_text = None;
        self.yes_button = None;
        let finished = self.emptying.as_ref().and_then(|rx| rx.try_recv().ok());
        if finished.is_some() {
            self.emptying = None;
        }
        match finished {
            Some(Emptying::Changed(Ok(now))) => {
                self.confirm_empty = Some(now);
                self.bin_changed = true;
            }
            Some(Emptying::Changed(Err(error))) => self.measure_failed = Some(error.to_string()),
            Some(Emptying::Done(result)) => self.emptied_bin(result, actions),
            None => {}
        }
        if menu.busy() {
            empty_state(
                ui,
                Icon::Trash,
                text::GUI_EMPTY_SCANNING.get(),
                Some(text::GUI_CLEAN_WAIT.get()),
            );
            return;
        }
        // En tête de l'écran : après le vidage, la corbeille réanalysée quitte la liste
        // (ou l'écran n'a plus rien), et le message doit rester visible.
        self.emptied_rect = self.emptied.as_ref().map(|result| match result {
            Ok(()) => ui.label(text::GUI_CLEAN_EMPTIED.get()).rect,
            Err(error) => {
                ui.label(
                    egui::RichText::new(format!(
                        "{}{COLON}{error}",
                        text::GUI_CLEAN_EMPTY_FAILED.get()
                    ))
                    .color(ui.visuals().error_fg_color),
                )
                .rect
            }
        });
        if ui.available_height() >= LOW_PAGE {
            self.places(ui, tree, opts, menu, actions, false);
            return;
        }
        egui::ScrollArea::vertical()
            .id_salt("cleanup-page")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                self.places(ui, tree, opts, menu, actions, true);
                follow_focus(ui);
            });
    }

    /// Les emplacements trouvés, et le détail de celui qui est choisi. `low` : la page défile,
    /// et toutes les catégories sont affichées.
    fn places(
        &mut self,
        ui: &mut egui::Ui,
        tree: &Tree,
        opts: DisplayOptions,
        menu: MenuState,
        actions: &mut Vec<ViewAction>,
        low: bool,
    ) {
        let found = self.found(tree).to_vec();
        if found.is_empty() {
            empty_state(
                ui,
                Icon::Check,
                text::GUI_CLEAN_NONE.get(),
                Some(text::GUI_CLEAN_NONE_DETAIL.get()),
            );
            return;
        }
        if self
            .selected
            .is_none_or(|c| !found.iter().any(|f| f.category == c))
        {
            self.selected = found.first().map(|f| f.category);
        }
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(format!(
                    "{} {}",
                    format_size(cleanup::total(&found), opts.units),
                    text::GUI_CLEAN_TOTAL.get()
                ))
                .semibold()
                .size(16.0),
            );
            if cfg!(windows)
                && icons::button(ui, Icon::Drive, text::GUI_CLEAN_OPEN_CLEANMGR.get()).clicked()
            {
                actions::open_disk_cleanup(tree.root_path());
            }
        });
        ui.label(egui::RichText::new(text::GUI_CLEAN_NOTE.get()).weak());
        if let Some(caveat) = cleanup::caveat(&found) {
            ui.label(egui::RichText::new(caveat).color(ui.visuals().warn_fg_color));
        }
        ui.add_space(6.0);

        let total_width = ui.available_width();
        let table_min = LABEL_MIN + COLUMNS.iter().sum::<f32>();
        let left = (total_width * 0.4)
            .max(table_min)
            .min((total_width - 360.0).max(table_min));
        let height = if low {
            DETAIL_MIN
        } else {
            ui.available_height()
        };
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(
                Vec2::new(left, height),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_width(left);
                    self.table(ui, &found, opts, low);
                },
            );
            ui.separator();
            ui.vertical(|ui| {
                ui.set_max_height(height);
                let Some(entry) = found.iter().find(|f| Some(f.category) == self.selected) else {
                    return;
                };
                self.detail(ui, tree, entry, opts, menu, actions);
            });
        });
    }

    fn table(&mut self, ui: &mut egui::Ui, found: &[Found], opts: DisplayOptions, low: bool) {
        let label_width = (ui.available_width() - COLUMNS.iter().sum::<f32>()).max(LABEL_MIN);
        header(
            ui,
            label_width,
            &[text::GUI_CLEAN_COL_SIZE.get()],
            &COLUMNS,
            text::GUI_CLEAN_COL_WHAT.get(),
        );
        ui.spacing_mut().item_spacing.y = 0.0;
        if low {
            self.kinds(ui, found, opts, label_width);
            return;
        }
        egui::ScrollArea::vertical()
            .id_salt("cleanup-kinds")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                self.kinds(ui, found, opts, label_width);
                follow_focus(ui);
            });
    }

    fn kinds(
        &mut self,
        ui: &mut egui::Ui,
        found: &[Found],
        opts: DisplayOptions,
        label_width: f32,
    ) {
        for entry in found {
            let selected = self.selected == Some(entry.category);
            let (rect, clicked) = kind_row(
                ui,
                icon(entry.category),
                entry.category.label(),
                entry.items.len(),
                selected,
                label_width,
                Some(&format_size(entry.allocated, opts.units)),
            );
            self.rows.push((entry.category, rect));
            if clicked && !selected {
                self.selected = Some(entry.category);
                self.list.selected = None;
                self.confirm_empty = None;
                self.measure_failed = None;
            }
        }
    }

    /// Explication, action et dossiers d'une catégorie.
    fn detail(
        &mut self,
        ui: &mut egui::Ui,
        tree: &Tree,
        entry: &Found,
        opts: DisplayOptions,
        menu: MenuState,
        actions: &mut Vec<ViewAction>,
    ) {
        ui.label(
            egui::RichText::new(format!(
                "{}{COLON}{} · {} {}",
                entry.category.label(),
                format_size(entry.allocated, opts.units),
                format::count(entry.files),
                text::plural(entry.files, &text::FILE_ONE, &text::GUI_ESTIMATE_FILES)
            ))
            .semibold(),
        );
        ui.label(egui::RichText::new(entry.category.hint()).weak());
        ui.add_space(4.0);
        match entry.category.remedy() {
            Remedy::DiskCleanup if cfg!(windows) => {
                if icons::button(ui, Icon::Drive, text::GUI_CLEAN_OPEN_CLEANMGR.get()).clicked() {
                    actions::open_disk_cleanup(tree.root_path());
                }
            }
            Remedy::SystemProtection if cfg!(windows) => {
                if icons::button(ui, Icon::Shield, text::GUI_CLEAN_OPEN_PROTECTION.get()).clicked()
                {
                    actions::open_system_protection();
                }
            }
            Remedy::EmptyRecycleBin if menu.live() => self.recycle_bin(ui, tree, entry, opts),
            Remedy::EmptyRecycleBin => {
                ui.label(egui::RichText::new(text::GUI_CLEAN_EMPTY_LIVE_ONLY.get()).weak());
            }
            _ => {}
        }
        ui.add_space(6.0);
        self.list
            .show(ui, "cleanup", tree, &entry.items, opts, menu, actions);
    }

    /// Fin du vidage : message, et la corbeille est réanalysée pour relire sa taille.
    fn emptied_bin(&mut self, result: io::Result<()>, actions: &mut Vec<ViewAction>) {
        let bin = self
            .found
            .iter()
            .flatten()
            .find(|f| f.category == Category::RecycleBin)
            .and_then(|f| f.items.first().copied());
        if let (Ok(()), Some(id)) = (&result, bin) {
            actions.push(ViewAction::Rescan(id));
        }
        self.emptied = Some(result.map_err(|e| e.to_string()));
    }

    /// Vider la corbeille. Le système vide toute la corbeille de la session, pas seulement
    /// ce que montre l'analyse : il la mesure d'abord (dans un thread), et la confirmation
    /// annonce ce total. Au clic sur « Vider », un seul thread mesure de nouveau la
    /// corbeille puis, seulement si elle n'a pas changé, la fait vider par le système :
    /// aucun résultat en attente ne peut déclencher un vidage plus tard. Si elle a changé,
    /// le nouveau total est présenté et il faut cliquer encore. Puis réanalyse.
    fn recycle_bin(&mut self, ui: &mut egui::Ui, tree: &Tree, entry: &Found, opts: DisplayOptions) {
        if let Some(result) = self.measuring.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.measuring = None;
            match result {
                Ok(now) => self.confirm_empty = Some(now),
                Err(error) => self.measure_failed = Some(error.to_string()),
            }
        }
        if self.emptying.is_some() || self.measuring.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(if self.emptying.is_some() {
                    text::GUI_CLEAN_EMPTYING.get()
                } else {
                    text::GUI_CLEAN_MEASURING.get()
                });
            });
            return;
        }
        let Some(contents) = self.confirm_empty else {
            if let Some(error) = &self.measure_failed {
                ui.label(
                    egui::RichText::new(format!(
                        "{}{COLON}{error}",
                        text::GUI_CLEAN_MEASURE_FAILED.get()
                    ))
                    .color(ui.visuals().error_fg_color),
                );
            }
            let button = icons::button(ui, Icon::Trash, text::GUI_CLEAN_EMPTY.get());
            self.empty_button = Some(button.rect);
            if button.clicked() {
                self.emptied = None;
                self.measure_failed = None;
                self.start_measure(ui.ctx(), tree);
            }
            return;
        };
        if contents.items == 0 {
            ui.label(text::GUI_CLEAN_ALREADY_EMPTY.get());
            if icons::plain(ui, text::GUI_CLEAN_EMPTY_NO.get()).clicked() {
                self.cancel_empty();
            }
            return;
        }
        if self.bin_changed {
            ui.label(
                egui::RichText::new(text::GUI_CLEAN_BIN_CHANGED.get())
                    .color(ui.visuals().warn_fg_color),
            );
        }
        let question = format!(
            "{}{COLON}{} ({} {}){QUESTION_MARK}",
            text::GUI_CLEAN_EMPTY_CONFIRM.get(),
            format_size(contents.bytes, opts.units),
            format::count(contents.items),
            text::plural(
                contents.items,
                &text::GUI_CLEAN_ITEM,
                &text::GUI_CLEAN_ITEMS
            )
        );
        ui.label(egui::RichText::new(&question).semibold());
        if contents.mounted {
            let note = egui::RichText::new(text::GUI_CLEAN_MOUNTED.get());
            ui.label(note.medium().color(ui.visuals().warn_fg_color));
        }
        ui.label(
            egui::RichText::new(format!(
                "{} {} {}.",
                text::GUI_CLEAN_EMPTY_SCOPE.get(),
                text::GUI_CLEAN_EMPTY_IN_SCAN.get(),
                format_size(entry.allocated, opts.units)
            ))
            .weak(),
        );
        self.confirm_text = Some(question);
        ui.horizontal(|ui| {
            let yes = icons::danger(ui, Icon::Trash, text::GUI_CLEAN_EMPTY_YES.get());
            self.yes_button = Some(yes.rect);
            if yes.clicked() {
                self.bin_changed = false;
                self.confirm_empty = None;
                self.start_emptying(ui.ctx(), tree, contents);
            }
            if icons::plain(ui, text::GUI_CLEAN_EMPTY_NO.get()).clicked() {
                self.cancel_empty();
            }
        });
    }

    /// Mesure la corbeille dans un thread ; le résultat arrive au prochain affichage.
    fn start_measure(&mut self, ctx: &egui::Context, tree: &Tree) {
        let (tx, rx) = crossbeam_channel::bounded(1);
        let root = tree.root_path().to_path_buf();
        let measure = self.measure_bin.unwrap_or(platform::recycle_bin_contents);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(measure(&root));
            ctx.request_repaint();
        });
        self.measuring = Some(rx);
    }

    /// Au clic sur « Vider » : dans un même thread, mesure de nouveau la corbeille, puis
    /// la fait vider par le système seulement si elle contient toujours `shown`, le total
    /// que l'utilisateur vient de confirmer, et si sa liste de premier niveau, relue juste
    /// avant le vidage, n'a pas changé pendant la mesure.
    fn start_emptying(&mut self, ctx: &egui::Context, tree: &Tree, shown: BinContents) {
        let (tx, rx) = crossbeam_channel::bounded(1);
        let root = tree.root_path().to_path_buf();
        let measure = self.measure_bin.unwrap_or(platform::recycle_bin_contents);
        let listing = self.list_bin.unwrap_or(platform::recycle_bin_listing);
        let empty = self.empty_bin.unwrap_or(platform::empty_recycle_bin);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let outcome = match measure(&root) {
                Ok(now) if now == shown => match listing(&root) {
                    Ok(list) if list == now.listing => Emptying::Done(empty(&root)),
                    _ => Emptying::Changed(measure(&root)),
                },
                other => Emptying::Changed(other),
            };
            let _ = tx.send(outcome);
            ctx.request_repaint();
        });
        self.emptying = Some(rx);
    }

    /// Abandonne la confirmation en cours : la corbeille a pu changer (ScanDisk vient d'y
    /// mettre un élément, par exemple), elle sera mesurée de nouveau au prochain clic.
    pub fn cancel_empty(&mut self) {
        self.confirm_empty = None;
        self.bin_changed = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{Event, Modifiers, PointerButton, Pos2, RawInput};
    use scandisk_core::{CancelToken, NodeId, Progress, ScanOptions, SizeKind, UnitSystem, scan};
    use std::fs;
    use std::sync::atomic::{AtomicU64, Ordering};

    fn frame(ctx: &egui::Context, view: &mut CleanupView, tree: &Tree, events: Vec<Event>) {
        frame_as(ctx, view, tree, events, MenuState::Local);
    }

    fn frame_as(
        ctx: &egui::Context,
        view: &mut CleanupView,
        tree: &Tree,
        events: Vec<Event>,
        menu: MenuState,
    ) {
        let raw = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1000.0, 700.0))),
            events,
            ..Default::default()
        };
        let mut actions = Vec::new();
        let mut output = ctx.run_ui(raw, |ui| {
            let opts = DisplayOptions {
                units: UnitSystem::Binary,
                basis: SizeKind::Allocated,
            };
            view.show(ui, tree, opts, menu, &mut actions);
        });
        output.textures_delta.clear();
    }

    fn click(ctx: &egui::Context, view: &mut CleanupView, tree: &Tree, pos: Pos2) {
        let press = |pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        frame(ctx, view, tree, vec![Event::PointerMoved(pos)]);
        frame(ctx, view, tree, vec![press(true)]);
        frame(ctx, view, tree, vec![press(false)]);
    }

    #[test]
    fn categories_are_listed_and_the_recycle_bin_asks_before_emptying() {
        let dir = std::env::temp_dir().join(format!("scandisk-nettoyage-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("Temp")).expect("création");
        fs::create_dir_all(dir.join("Corbeille")).expect("création");
        fs::write(dir.join("Temp/a.tmp"), vec![1u8; 9000]).expect("écriture");
        fs::write(dir.join("Corbeille/b.doc"), vec![1u8; 100]).expect("écriture");
        let tree = scan(
            &dir,
            &ScanOptions::default(),
            &CancelToken::default(),
            &Progress::default(),
        )
        .expect("analyse")
        .tree;
        let child = |name: &str| {
            tree.children(NodeId::ROOT)
                .find(|&id| tree.get(id).name() == name)
                .expect("élément")
        };
        let found = |category, id: NodeId| Found {
            category,
            items: vec![id],
            allocated: tree.get(id).allocated,
            files: 1,
        };
        let mut view = CleanupView {
            found: Some(vec![
                found(Category::Temp, child("Temp")),
                found(Category::RecycleBin, child("Corbeille")),
            ]),
            ..CleanupView::default()
        };
        let ctx = egui::Context::default();
        frame(&ctx, &mut view, &tree, vec![]);
        assert_eq!(view.selected, Some(Category::Temp), "première catégorie");
        assert_eq!(view.rows.len(), 2);
        let bin = view.rows[1].1;
        click(&ctx, &mut view, &tree, bin.center());
        assert_eq!(view.selected, Some(Category::RecycleBin));
        assert!(view.confirm_empty.is_none(), "rien sans demande");
        assert!(
            view.empty_button.is_some(),
            "analyse en direct : bouton proposé"
        );
        frame_as(&ctx, &mut view, &tree, vec![], MenuState::Snapshot);
        assert!(
            view.empty_button.is_none(),
            "analyse rouverte : pas de vidage"
        );

        // Corbeille vidée puis réanalysée : elle quitte la liste, le message reste.
        view.found = Some(vec![found(Category::Temp, child("Temp"))]);
        view.emptied = Some(Ok(()));
        frame(&ctx, &mut view, &tree, vec![]);
        assert_eq!(view.selected, Some(Category::Temp));
        assert!(view.emptied_rect.is_some(), "message du vidage affiché");
        view.found = Some(Vec::new());
        frame(&ctx, &mut view, &tree, vec![]);
        assert!(view.emptied_rect.is_some(), "aussi quand il ne reste rien");
        let _ = fs::remove_dir_all(&dir);
    }

    /// Analyse d'un seul sous-dossier de la corbeille : le système viderait toute la
    /// corbeille, et la confirmation doit annoncer ce total, pas celui de l'analyse.
    #[test]
    fn emptying_announces_the_whole_recycle_bin() {
        let dir = std::env::temp_dir().join(format!("scandisk-corbeille-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("Trash/files/photos")).expect("création");
        fs::write(dir.join("Trash/files/photos/a.jpg"), vec![1u8; 100]).expect("écriture");
        let tree = scan(
            &dir.join("Trash/files/photos"),
            &ScanOptions::default(),
            &CancelToken::default(),
            &Progress::default(),
        )
        .expect("analyse")
        .tree;
        let opts_units = UnitSystem::Binary;
        let in_scan = tree.get(NodeId::ROOT).allocated;
        let mut view = CleanupView {
            found: Some(vec![Found {
                category: Category::RecycleBin,
                items: vec![NodeId::ROOT],
                allocated: in_scan,
                files: 1,
            }]),
            measure_bin: Some(|_| {
                Ok(BinContents {
                    bytes: 5 << 30,
                    items: 7,
                    ..BinContents::default()
                })
            }),
            ..CleanupView::default()
        };
        let ctx = egui::Context::default();
        frame(&ctx, &mut view, &tree, vec![]);
        let button = view.empty_button.expect("bouton proposé");
        click(&ctx, &mut view, &tree, button.center());
        for _ in 0..200 {
            if view.confirm_text.is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
            frame(&ctx, &mut view, &tree, vec![]);
        }
        let question = view.confirm_text.clone().expect("confirmation affichée");
        assert!(
            question.contains(&format_size(5 << 30, opts_units)),
            "{question}"
        );
        assert!(question.contains("7 éléments"), "{question}");
        assert!(
            !question.contains(&format_size(in_scan, opts_units)),
            "pas la taille de l'analyse : {question}"
        );

        view.confirm_empty = None;
        view.measure_bin = Some(|_| Err(io::ErrorKind::PermissionDenied.into()));
        frame(&ctx, &mut view, &tree, vec![]);
        let button = view.empty_button.expect("bouton proposé");
        click(&ctx, &mut view, &tree, button.center());
        for _ in 0..200 {
            if view.measure_failed.is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
            frame(&ctx, &mut view, &tree, vec![]);
        }
        assert!(
            view.measure_failed.is_some(),
            "mesure impossible : pas de vidage"
        );
        assert!(view.confirm_text.is_none());
        let _ = fs::remove_dir_all(&dir);
    }

    /// Un point de montage dans la corbeille : la confirmation prévient avant de la vider.
    #[test]
    fn emptying_warns_about_a_mount_in_the_bin() {
        let dir = std::env::temp_dir().join(format!("scandisk-bac-monte-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("Trash/files")).expect("création");
        fs::write(dir.join("Trash/files/a.jpg"), vec![1u8; 100]).expect("écriture");
        let (cancel, progress) = (CancelToken::default(), Progress::default());
        let out = scan(&dir, &ScanOptions::default(), &cancel, &progress);
        let tree = out.expect("analyse").tree;
        let shown = [false, true].map(|mounted| {
            let mut view = CleanupView {
                found: Some(vec![Found {
                    category: Category::RecycleBin,
                    items: vec![NodeId::ROOT],
                    allocated: tree.get(NodeId::ROOT).allocated,
                    files: 1,
                }]),
                confirm_empty: Some(BinContents {
                    bytes: 100,
                    items: 1,
                    mounted,
                    ..BinContents::default()
                }),
                ..CleanupView::default()
            };
            let ctx = egui::Context::default();
            frame(&ctx, &mut view, &tree, vec![]);
            assert!(view.confirm_text.is_some());
            view.yes_button.expect("bouton Vider").top()
        });
        fs::remove_dir_all(&dir).expect("nettoyage");
        assert!(shown[1] > shown[0] + 10.0, "{shown:?}");
    }

    /// Le vidage suit la nouvelle mesure dans le même thread, sans attendre un affichage
    /// de l'écran : un résultat resté en attente (onglet quitté) ne peut pas déclencher de
    /// vidage plus tard, sans clic.
    #[test]
    fn emptying_does_not_wait_for_the_screen() {
        static EMPTIED_NOW: AtomicU64 = AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!("scandisk-enchaine-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("Trash/files")).expect("création");
        fs::write(dir.join("Trash/files/a.jpg"), vec![1u8; 100]).expect("écriture");
        let tree = scan(
            &dir.join("Trash/files"),
            &ScanOptions::default(),
            &CancelToken::default(),
            &Progress::default(),
        )
        .expect("analyse")
        .tree;
        let mut view = CleanupView {
            found: Some(vec![Found {
                category: Category::RecycleBin,
                items: vec![NodeId::ROOT],
                allocated: tree.get(NodeId::ROOT).allocated,
                files: 1,
            }]),
            measure_bin: Some(|_| {
                Ok(BinContents {
                    bytes: 3 << 20,
                    items: 3,
                    ..BinContents::default()
                })
            }),
            list_bin: Some(|_| Ok(0)),
            empty_bin: Some(|_| {
                EMPTIED_NOW.fetch_add(1, Ordering::SeqCst);
                Ok(())
            }),
            ..CleanupView::default()
        };
        let ctx = egui::Context::default();
        frame(&ctx, &mut view, &tree, vec![]);
        let button = view.empty_button.expect("bouton proposé");
        click(&ctx, &mut view, &tree, button.center());
        for _ in 0..200 {
            if view.yes_button.is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
            frame(&ctx, &mut view, &tree, vec![]);
        }
        let yes = view.yes_button.expect("confirmation affichée");
        click(&ctx, &mut view, &tree, yes.center());
        for _ in 0..200 {
            if EMPTIED_NOW.load(Ordering::SeqCst) > 0 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let _ = fs::remove_dir_all(&dir);
        assert_eq!(
            EMPTIED_NOW.load(Ordering::SeqCst),
            1,
            "vidage laissé en attente d'un affichage"
        );
    }

    /// Un élément arrive dans la corbeille pendant la mesure, après la lecture de la liste
    /// de premier niveau : la liste relue juste avant le vidage diffère, rien n'est vidé
    /// et la confirmation est présentée de nouveau.
    #[test]
    fn emptying_rechecks_the_top_level_after_the_walk() {
        static EMPTIED_LATE: AtomicU64 = AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!("scandisk-liste-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("Trash/files")).expect("création");
        fs::write(dir.join("Trash/files/a.jpg"), vec![1u8; 100]).expect("écriture");
        let tree = scan(
            &dir.join("Trash/files"),
            &ScanOptions::default(),
            &CancelToken::default(),
            &Progress::default(),
        )
        .expect("analyse")
        .tree;
        let mut view = CleanupView {
            found: Some(vec![Found {
                category: Category::RecycleBin,
                items: vec![NodeId::ROOT],
                allocated: tree.get(NodeId::ROOT).allocated,
                files: 1,
            }]),
            measure_bin: Some(|_| {
                Ok(BinContents {
                    bytes: 2 << 20,
                    items: 2,
                    listing: 41,
                    mounted: false,
                })
            }),
            list_bin: Some(|_| Ok(42)),
            empty_bin: Some(|_| {
                EMPTIED_LATE.fetch_add(1, Ordering::SeqCst);
                Ok(())
            }),
            ..CleanupView::default()
        };
        let ctx = egui::Context::default();
        frame(&ctx, &mut view, &tree, vec![]);
        let button = view.empty_button.expect("bouton proposé");
        click(&ctx, &mut view, &tree, button.center());
        for _ in 0..200 {
            if view.yes_button.is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
            frame(&ctx, &mut view, &tree, vec![]);
        }
        let yes = view.yes_button.expect("confirmation affichée");
        click(&ctx, &mut view, &tree, yes.center());
        for _ in 0..200 {
            frame(&ctx, &mut view, &tree, vec![]);
            if view.bin_changed || EMPTIED_LATE.load(Ordering::SeqCst) > 0 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let _ = fs::remove_dir_all(&dir);
        assert_eq!(
            EMPTIED_LATE.load(Ordering::SeqCst),
            0,
            "vidé alors que la liste a changé"
        );
        assert!(view.bin_changed, "nouvelle confirmation attendue");
    }

    static MEASURES: AtomicU64 = AtomicU64::new(0);
    static EMPTIED: AtomicU64 = AtomicU64::new(0);

    /// Entre la confirmation et le clic, un élément arrive dans la corbeille : le clic
    /// revérifie, présente le nouveau total, et ne vide qu'après une nouvelle confirmation.
    #[test]
    fn emptying_rechecks_the_bin_at_the_click() {
        let dir = std::env::temp_dir().join(format!("scandisk-revérif-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("Trash/files")).expect("création");
        fs::write(dir.join("Trash/files/a.jpg"), vec![1u8; 100]).expect("écriture");
        let tree = scan(
            &dir.join("Trash/files"),
            &ScanOptions::default(),
            &CancelToken::default(),
            &Progress::default(),
        )
        .expect("analyse")
        .tree;
        let mut view = CleanupView {
            found: Some(vec![Found {
                category: Category::RecycleBin,
                items: vec![NodeId::ROOT],
                allocated: tree.get(NodeId::ROOT).allocated,
                files: 1,
            }]),
            measure_bin: Some(|_| {
                let items = 7 + MEASURES.fetch_add(1, Ordering::SeqCst).min(1);
                Ok(BinContents {
                    bytes: items << 20,
                    items,
                    ..BinContents::default()
                })
            }),
            list_bin: Some(|_| Ok(0)),
            empty_bin: Some(|_| {
                EMPTIED.fetch_add(1, Ordering::SeqCst);
                Ok(())
            }),
            ..CleanupView::default()
        };
        let ctx = egui::Context::default();
        let wait = |view: &mut CleanupView, done: &dyn Fn(&CleanupView) -> bool| {
            for _ in 0..200 {
                frame(&ctx, view, &tree, vec![]);
                if done(view) {
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        };
        let asks = |items: &'static str| {
            move |view: &CleanupView| {
                view.confirm_text
                    .as_deref()
                    .is_some_and(|q| q.contains(items))
            }
        };
        frame(&ctx, &mut view, &tree, vec![]);
        let button = view.empty_button.expect("bouton proposé");
        click(&ctx, &mut view, &tree, button.center());
        wait(&mut view, &asks("7 éléments"));
        let yes = view.yes_button.expect("confirmation affichée");

        click(&ctx, &mut view, &tree, yes.center());
        wait(&mut view, &|view: &CleanupView| {
            EMPTIED.load(Ordering::SeqCst) > 0 || asks("8 éléments")(view)
        });
        assert_eq!(
            EMPTIED.load(Ordering::SeqCst),
            0,
            "vidé sur un total qui n'est plus le bon"
        );
        assert!(asks("8 éléments")(&view), "{:?}", view.confirm_text);
        assert!(view.bin_changed);

        let yes = view.yes_button.expect("nouvelle confirmation");
        click(&ctx, &mut view, &tree, yes.center());
        wait(&mut view, &|_: &CleanupView| {
            EMPTIED.load(Ordering::SeqCst) > 0
        });
        assert_eq!(
            EMPTIED.load(Ordering::SeqCst),
            1,
            "vidé après la nouvelle confirmation"
        );
        let _ = fs::remove_dir_all(&dir);
    }
}
