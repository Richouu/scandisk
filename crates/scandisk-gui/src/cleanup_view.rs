//! Écran « Nettoyage » : ce qui peut partir sans risque (D1), par catégorie, avec le
//! total, une explication et l'outil du système qui s'en charge. ScanDisk ne supprime
//! rien lui-même, à part la corbeille, après confirmation.

use std::io;
use std::path::Path;

use crossbeam_channel::Receiver;
use eframe::egui::{self, Rect, Vec2};
use scandisk_core::cleanup::{self, Category, Found, Remedy};
use scandisk_core::platform::{self, BinContents};
use scandisk_core::{Tree, format_size, text};

use crate::actions;
use crate::file_list::{FileList, header};
use crate::format;
use crate::icons::{self, Icon};
use crate::migration_view::kind_row;
use crate::view::{DisplayOptions, MenuState, ViewAction, empty_state};

/// Colonne de la place à libérer.
const COLUMNS: [f32; 1] = [100.0];
/// Largeur minimale du libellé d'une catégorie.
const LABEL_MIN: f32 = 240.0;

fn icon(category: Category) -> Icon {
    match category {
        Category::RecycleBin => Icon::Trash,
        Category::WindowsOld | Category::WindowsUpdate => Icon::Drive,
        Category::RestorePoints => Icon::Shield,
        Category::BrowserCache | Category::TeamsCache | Category::AppCache => Icon::Clock,
        Category::PackageCache | Category::Journal => Icon::Report,
        Category::Temp => Icon::File,
    }
}

/// État de l'écran.
#[derive(Default)]
pub struct CleanupView {
    found: Option<Vec<Found>>,
    pub selected: Option<Category>,
    pub list: FileList,
    /// Ce que le système viderait, mesuré après le clic sur « Vider la corbeille… » :
    /// la confirmation est alors affichée.
    pub confirm_empty: Option<BinContents>,
    measuring: Option<Receiver<io::Result<BinContents>>>,
    measure_failed: Option<String>,
    /// Mesure de la corbeille (`platform::recycle_bin_contents` ; remplacée en test).
    pub(crate) measure_bin: Option<fn(&Path) -> io::Result<BinContents>>,
    emptying: Option<Receiver<io::Result<()>>>,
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
        if let Some(result) = self.emptying.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.emptying = None;
            // Corbeille vidée : sa taille est relue.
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
        if menu.busy() {
            empty_state(
                ui,
                Icon::Trash,
                text::GUI_EMPTY_SCANNING,
                Some(text::GUI_CLEAN_WAIT),
            );
            return;
        }
        // En tête de l'écran : après le vidage, la corbeille réanalysée quitte la liste
        // (ou l'écran n'a plus rien), et le message doit rester visible.
        self.emptied_rect = self.emptied.as_ref().map(|result| match result {
            Ok(()) => ui.label(text::GUI_CLEAN_EMPTIED).rect,
            Err(error) => {
                ui.label(
                    egui::RichText::new(format!("{} : {error}", text::GUI_CLEAN_EMPTY_FAILED))
                        .color(ui.visuals().error_fg_color),
                )
                .rect
            }
        });
        let found = self.found(tree).to_vec();
        if found.is_empty() {
            empty_state(
                ui,
                Icon::Check,
                text::GUI_CLEAN_NONE,
                Some(text::GUI_CLEAN_NONE_DETAIL),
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
                    text::GUI_CLEAN_TOTAL
                ))
                .strong()
                .size(16.0),
            );
            if cfg!(windows)
                && icons::button(ui, Icon::Drive, text::GUI_CLEAN_OPEN_CLEANMGR).clicked()
            {
                actions::open_disk_cleanup(tree.root_path());
            }
        });
        ui.label(egui::RichText::new(text::GUI_CLEAN_INTRO).weak());
        ui.add_space(6.0);

        let total_width = ui.available_width();
        let table_min = LABEL_MIN + COLUMNS.iter().sum::<f32>();
        let left = (total_width * 0.4)
            .max(table_min)
            .min((total_width - 360.0).max(table_min));
        let height = ui.available_height();
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(
                Vec2::new(left, height),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_width(left);
                    self.table(ui, &found, opts);
                },
            );
            ui.separator();
            ui.vertical(|ui| {
                let Some(entry) = found.iter().find(|f| Some(f.category) == self.selected) else {
                    return;
                };
                self.detail(ui, tree, entry, opts, menu, actions);
            });
        });
    }

    fn table(&mut self, ui: &mut egui::Ui, found: &[Found], opts: DisplayOptions) {
        let label_width = (ui.available_width() - COLUMNS.iter().sum::<f32>()).max(LABEL_MIN);
        header(
            ui,
            label_width,
            &[text::GUI_CLEAN_COL_SIZE],
            &COLUMNS,
            text::GUI_CLEAN_COL_WHAT,
        );
        ui.spacing_mut().item_spacing.y = 0.0;
        for entry in found {
            let selected = self.selected == Some(entry.category);
            let label = format!(
                "{} · {}",
                entry.category.label(),
                format_size(entry.allocated, opts.units)
            );
            let (rect, clicked) = kind_row(
                ui,
                icon(entry.category),
                &label,
                entry.items.len(),
                selected,
                label_width,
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
                "{} : {} · {} {}",
                entry.category.label(),
                format_size(entry.allocated, opts.units),
                format::count(entry.files),
                text::GUI_ESTIMATE_FILES
            ))
            .strong(),
        );
        ui.label(egui::RichText::new(entry.category.hint()).weak());
        ui.add_space(4.0);
        match entry.category.remedy() {
            Remedy::DiskCleanup if cfg!(windows) => {
                if icons::button(ui, Icon::Drive, text::GUI_CLEAN_OPEN_CLEANMGR).clicked() {
                    actions::open_disk_cleanup(tree.root_path());
                }
            }
            Remedy::SystemProtection if cfg!(windows) => {
                if icons::button(ui, Icon::Shield, text::GUI_CLEAN_OPEN_PROTECTION).clicked() {
                    actions::open_system_protection();
                }
            }
            Remedy::EmptyRecycleBin if menu.live() => self.recycle_bin(ui, tree, entry, opts),
            Remedy::EmptyRecycleBin => {
                ui.label(egui::RichText::new(text::GUI_CLEAN_EMPTY_LIVE_ONLY).weak());
            }
            _ => {}
        }
        ui.add_space(6.0);
        self.list
            .show(ui, "cleanup", tree, &entry.items, opts, menu, actions);
    }

    /// Vider la corbeille. Le système vide toute la corbeille de la session, pas seulement
    /// ce que montre l'analyse : il la mesure d'abord (dans un thread), et la confirmation
    /// annonce ce total. Puis vidage par le système dans un thread et réanalyse.
    fn recycle_bin(&mut self, ui: &mut egui::Ui, tree: &Tree, entry: &Found, opts: DisplayOptions) {
        if let Some(result) = self.measuring.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.measuring = None;
            match result {
                Ok(contents) => self.confirm_empty = Some(contents),
                Err(error) => self.measure_failed = Some(error.to_string()),
            }
        }
        if self.emptying.is_some() || self.measuring.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(if self.emptying.is_some() {
                    text::GUI_CLEAN_EMPTYING
                } else {
                    text::GUI_CLEAN_MEASURING
                });
            });
            return;
        }
        let Some(contents) = self.confirm_empty else {
            if let Some(error) = &self.measure_failed {
                ui.label(
                    egui::RichText::new(format!("{} : {error}", text::GUI_CLEAN_MEASURE_FAILED))
                        .color(ui.visuals().error_fg_color),
                );
            }
            let button = icons::button(ui, Icon::Trash, text::GUI_CLEAN_EMPTY);
            self.empty_button = Some(button.rect);
            if button.clicked() {
                self.emptied = None;
                self.measure_failed = None;
                let (tx, rx) = crossbeam_channel::bounded(1);
                let root = tree.root_path().to_path_buf();
                let measure = self.measure_bin.unwrap_or(platform::recycle_bin_contents);
                let ctx = ui.ctx().clone();
                std::thread::spawn(move || {
                    let _ = tx.send(measure(&root));
                    ctx.request_repaint();
                });
                self.measuring = Some(rx);
            }
            return;
        };
        if contents.items == 0 {
            ui.label(text::GUI_CLEAN_ALREADY_EMPTY);
            if ui.button(text::GUI_CLEAN_EMPTY_NO).clicked() {
                self.confirm_empty = None;
            }
            return;
        }
        let question = format!(
            "{} : {} ({} {}) ?",
            text::GUI_CLEAN_EMPTY_CONFIRM,
            format_size(contents.bytes, opts.units),
            format::count(contents.items),
            if contents.items == 1 {
                text::GUI_CLEAN_ITEM
            } else {
                text::GUI_CLEAN_ITEMS
            }
        );
        ui.label(egui::RichText::new(&question).strong());
        ui.label(
            egui::RichText::new(format!(
                "{} {} {}.",
                text::GUI_CLEAN_EMPTY_SCOPE,
                text::GUI_CLEAN_EMPTY_IN_SCAN,
                format_size(entry.allocated, opts.units)
            ))
            .weak(),
        );
        self.confirm_text = Some(question);
        ui.horizontal(|ui| {
            if icons::button(ui, Icon::Trash, text::GUI_CLEAN_EMPTY_YES).clicked() {
                self.confirm_empty = None;
                let (tx, rx) = crossbeam_channel::bounded(1);
                let root = tree.root_path().to_path_buf();
                let ctx = ui.ctx().clone();
                std::thread::spawn(move || {
                    let _ = tx.send(platform::empty_recycle_bin(&root));
                    ctx.request_repaint();
                });
                self.emptying = Some(rx);
            }
            if ui.button(text::GUI_CLEAN_EMPTY_NO).clicked() {
                self.confirm_empty = None;
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{Event, Modifiers, PointerButton, Pos2, RawInput};
    use scandisk_core::{CancelToken, NodeId, Progress, ScanOptions, SizeKind, UnitSystem, scan};
    use std::fs;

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
}
