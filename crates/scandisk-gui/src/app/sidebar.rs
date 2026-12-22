//! Barre latérale : analyse d'un dossier, écrans de l'analyse (Vue d'ensemble, Types,
//! Âge, Recherche, Doublons, Évolution, Rapports), lecteurs avec leur jauge d'occupation,
//! analyses enregistrées récemment.

use std::path::PathBuf;

use eframe::egui::{self, Align2, Color32, FontId, Rect, Sense, Vec2, pos2};
use scandisk_core::health::{Health, Verdict};
use scandisk_core::platform::Volume;
use scandisk_core::text::{self, COLON};
use scandisk_core::{UnitSystem, format_size};

use super::{ExportKind, ScanDiskApp, Tab};
use crate::home;
use crate::icons::{self, Icon};
use crate::style;
use crate::widgets::elide;

/// Largeur de la barre latérale, et largeur réduite aux icônes quand la fenêtre est
/// étroite (fenêtre par défaut sur un écran de 1024 × 768 ou de 1366 × 768) : le contenu
/// garde alors la place des colonnes de ses tableaux.
pub(super) const WIDTH: f32 = 220.0;
pub(super) const COMPACT_WIDTH: f32 = 52.0;
const COMPACT_BELOW: f32 = 1100.0;

/// Largeur de la barre latérale pour une fenêtre de largeur `window` ; `names` : choix fait
/// avec le bouton de la barre, qui passe avant la largeur.
pub(super) fn width(window: f32, names: Option<bool>) -> f32 {
    if names.unwrap_or(window >= COMPACT_BELOW) {
        WIDTH
    } else {
        COMPACT_WIDTH
    }
}

/// La barre latérale est réduite aux icônes (libellés au survol).
fn compact(ui: &egui::Ui) -> bool {
    ui.available_width() < WIDTH / 2.0
}
/// Hauteur d'une ligne et d'un lecteur (nom, jauge, chiffres).
const ITEM_HEIGHT: f32 = 28.0;
const DRIVE_HEIGHT: f32 = 48.0;
/// Ligne « Santé : bonne » sous les chiffres, quand la santé du disque est connue.
const HEALTH_LINE: f32 = 14.0;
/// Retrait du libellé, après l'icône.
const TEXT_LEFT: f32 = 34.0;

/// Écrans d'une analyse, dans l'ordre de la barre latérale.
const SCREENS: [(Tab, Icon, &text::Tr); 9] = [
    (Tab::Tree, Icon::Tree, &text::GUI_NAV_OVERVIEW),
    (Tab::Types, Icon::Grid, &text::GUI_NAV_TYPES),
    (Tab::Ages, Icon::Clock, &text::GUI_NAV_AGES),
    (Tab::Search, Icon::Search, &text::GUI_NAV_SEARCH),
    (Tab::Duplicates, Icon::Duplicates, &text::GUI_NAV_DUPLICATES),
    (Tab::Migration, Icon::Move, &text::GUI_NAV_MIGRATION),
    (Tab::Cleanup, Icon::Trash, &text::GUI_NAV_CLEANUP),
    (Tab::Changes, Icon::Compare, &text::GUI_NAV_CHANGES),
    (Tab::Reports, Icon::Report, &text::GUI_NAV_REPORTS),
];

/// Titre d'un écran, repris par la barre d'outils.
pub(super) fn screen_title(tab: Tab) -> &'static str {
    SCREENS
        .iter()
        .find(|(t, ..)| *t == tab)
        .map_or(text::GUI_NAV_OVERVIEW.get(), |&(_, _, label)| label)
}

/// Fond et couleur d'une ligne cliquable selon son état.
fn colors(
    ui: &egui::Ui,
    response: &egui::Response,
    selected: bool,
    enabled: bool,
) -> (Color32, Color32) {
    let v = ui.visuals();
    let fill = if selected {
        v.selection.bg_fill
    } else if enabled && response.hovered() {
        v.widgets.hovered.weak_bg_fill
    } else {
        Color32::TRANSPARENT
    };
    let ink = if !enabled {
        v.weak_text_color()
    } else if selected {
        v.selection.stroke.color
    } else {
        v.text_color()
    };
    (fill, ink)
}

/// Ligne pleine largeur : icône et libellé (coupé s'il est trop long), fond accentué si
/// elle est choisie.
fn item(
    ui: &mut egui::Ui,
    selected: bool,
    enabled: bool,
    icon: Icon,
    label: &str,
) -> egui::Response {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let compact = compact(ui);
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), ITEM_HEIGHT), sense);
    if ui.is_rect_visible(rect) {
        let (fill, ink) = colors(ui, &response, selected, enabled);
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 6.0, fill);
        let icon_x = if compact {
            rect.center().x
        } else {
            rect.left() + 17.0
        };
        icons::paint(
            &painter,
            Rect::from_center_size(pos2(icon_x, rect.center().y), Vec2::splat(icons::SIZE)),
            icon,
            ink,
        );
        if !compact {
            let font = FontId::proportional(style::BODY_SIZE);
            painter.text(
                pos2(rect.left() + TEXT_LEFT, rect.center().y),
                Align2::LEFT_CENTER,
                elide(&painter, label, &font, rect.width() - TEXT_LEFT - 8.0),
                font,
                ink,
            );
        }
    }
    if compact {
        response.on_hover_text(label)
    } else {
        response
    }
}

/// Titre de section, discret (un simple trait dans la barre réduite).
fn heading(ui: &mut egui::Ui, label: &str) {
    if compact(ui) {
        ui.add_space(6.0);
        ui.separator();
        return;
    }
    ui.add_space(14.0);
    ui.label(egui::RichText::new(label).small().weak());
    ui.add_space(2.0);
}

/// Lecteur : icône, point de montage et nom, jauge d'occupation, « 389 Gio sur 476 Gio »,
/// puis « Santé : bonne » une fois la santé du disque lue.
fn drive(
    ui: &mut egui::Ui,
    volume: &Volume,
    units: UnitSystem,
    selected: bool,
    enabled: bool,
    health: Option<&Health>,
) -> egui::Response {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    if compact(ui) {
        return compact_drive(ui, volume, selected, sense, health);
    }
    let height = DRIVE_HEIGHT + if health.is_some() { HEALTH_LINE } else { 0.0 };
    let (rect, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), sense);
    if ui.is_rect_visible(rect) {
        let (fill, ink) = colors(ui, &response, selected, enabled);
        let visuals = ui.visuals().clone();
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 6.0, fill);
        let top = rect.top() + 14.0;
        let (icon, _) = home::kind_label(volume.kind);
        icons::paint(
            &painter,
            Rect::from_center_size(pos2(rect.left() + 17.0, top), Vec2::splat(icons::SIZE)),
            icon,
            ink,
        );
        let mut name = home::volume_name(volume);
        // Sous Linux, le « nom » est le périphérique (/dev/…) : rien d'utile à montrer.
        if !volume.label.is_empty() && !volume.label.starts_with("/dev/") {
            name = format!("{name} · {}", volume.label);
        }
        let font = FontId::proportional(style::BODY_SIZE);
        painter.text(
            pos2(rect.left() + TEXT_LEFT, top),
            Align2::LEFT_CENTER,
            elide(&painter, &name, &font, rect.width() - TEXT_LEFT - 8.0),
            font,
            ink,
        );
        if let Some(space) = volume.space.filter(|s| s.total > 0) {
            let used = space.total.saturating_sub(space.free);
            let fraction = used as f32 / space.total as f32;
            let bar = Rect::from_min_max(
                pos2(rect.left() + TEXT_LEFT, top + 10.0),
                pos2(rect.right() - 10.0, top + 14.0),
            );
            painter.rect_filled(bar, 2.0, visuals.extreme_bg_color);
            let mut filled = bar;
            filled.set_width(bar.width() * fraction.clamp(0.0, 1.0));
            painter.rect_filled(filled, 2.0, style::usage_color(fraction));
            painter.text(
                pos2(rect.left() + TEXT_LEFT, top + 24.0),
                Align2::LEFT_CENTER,
                format!(
                    "{} {} {}",
                    format_size(used, units),
                    text::GUI_SIDE_OF.get(),
                    format_size(space.total, units)
                ),
                FontId::proportional(style::SMALL_SIZE),
                visuals.weak_text_color(),
            );
        }
        if let Some(health) = health {
            let (label, color) = match health {
                Ok(h) => (h.verdict.label(), health_color(h.verdict)),
                Err(_) => (text::HEALTH_UNAVAILABLE.get(), visuals.weak_text_color()),
            };
            let y = top + 38.0;
            let dot = pos2(rect.left() + TEXT_LEFT + 3.5, y);
            if health.is_ok() {
                painter.circle_filled(dot, 3.5, color);
            } else {
                painter.circle_stroke(dot, 3.0, egui::Stroke::new(1.0, color));
            }
            painter.text(
                pos2(rect.left() + TEXT_LEFT + 12.0, y),
                Align2::LEFT_CENTER,
                format!("{}{COLON}{label}", text::GUI_SIDE_HEALTH.get()),
                FontId::proportional(style::SMALL_SIZE),
                if health.is_ok() { ink } else { color },
            );
        }
    }
    response
}

fn health_color(verdict: Verdict) -> Color32 {
    match verdict {
        Verdict::Good => style::ACCENT,
        Verdict::Watch => style::WARNING,
        Verdict::Failing => style::DANGER,
    }
}

/// Infobulle d'un lecteur : point de montage, puis le détail de la santé du disque.
fn drive_tooltip(volume: &Volume, health: Option<&Health>) -> String {
    let mut tip = volume.mount_point.to_string_lossy().into_owned();
    if let Some(hint) = crate::home::volume_hint(volume) {
        tip.push_str(&format!("\n{hint}"));
    }
    match health {
        Some(Ok(h)) => {
            tip.push_str(&format!(
                "\n{}{COLON}{}",
                text::HEALTH_TITLE.get(),
                h.summary()
            ));
            if !h.model.is_empty() {
                tip.push_str(&format!("\n{}", h.model));
            }
            match h.verdict {
                Verdict::Good => {}
                Verdict::Watch => tip.push_str(&format!("\n{}", text::HEALTH_WATCH_HINT.get())),
                Verdict::Failing => tip.push_str(&format!("\n{}", text::HEALTH_FAILING_HINT.get())),
            }
        }
        Some(Err(unavailable)) => tip.push_str(&format!(
            "\n{}{COLON}{} ({})",
            text::HEALTH_TITLE.get(),
            text::HEALTH_UNAVAILABLE.get(),
            unavailable.reason()
        )),
        None => {}
    }
    tip
}

/// Lecteur dans la barre réduite : icône et jauge d'occupation dessous, et une pastille
/// orange ou rouge sur l'icône si le disque est à surveiller ou en mauvais état.
fn compact_drive(
    ui: &mut egui::Ui,
    volume: &Volume,
    selected: bool,
    sense: Sense,
    health: Option<&Health>,
) -> egui::Response {
    let enabled = sense == Sense::click();
    let (rect, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 34.0), sense);
    if ui.is_rect_visible(rect) {
        let (fill, ink) = colors(ui, &response, selected, enabled);
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 6.0, fill);
        let (icon, _) = home::kind_label(volume.kind);
        icons::paint(
            &painter,
            Rect::from_center_size(
                pos2(rect.center().x, rect.top() + 13.0),
                Vec2::splat(icons::SIZE),
            ),
            icon,
            ink,
        );
        if let Some(space) = volume.space.filter(|s| s.total > 0) {
            let fraction = space.total.saturating_sub(space.free) as f32 / space.total as f32;
            let bar = Rect::from_min_max(
                pos2(rect.left() + 10.0, rect.bottom() - 7.0),
                pos2(rect.right() - 10.0, rect.bottom() - 4.0),
            );
            painter.rect_filled(bar, 1.5, ui.visuals().extreme_bg_color);
            let mut filled = bar;
            filled.set_width(bar.width() * fraction.clamp(0.0, 1.0));
            painter.rect_filled(filled, 1.5, style::usage_color(fraction));
        }
        if let Some(Ok(h)) = health
            && h.verdict != Verdict::Good
        {
            painter.circle_filled(
                pos2(rect.center().x + 9.0, rect.top() + 7.0),
                3.5,
                health_color(h.verdict),
            );
        }
    }
    response
}

impl ScanDiskApp {
    /// Dessine la barre latérale et exécute l'action choisie.
    pub(super) fn sidebar(&mut self, ui: &mut egui::Ui) {
        let busy = self.busy();
        ui.add_space(8.0);
        let compact = compact(ui);
        let mut toggled = false;
        if compact {
            toggled = item(ui, false, true, Icon::Sidebar, text::GUI_SIDE_EXPAND.get()).clicked();
            ui.add_space(6.0);
            if item(
                ui,
                false,
                !busy,
                Icon::FolderOpen,
                text::GUI_PICK_FOLDER.get(),
            )
            .clicked()
            {
                self.pick_folder();
            }
        } else {
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::hover());
                ui.painter().rect_filled(rect, 4.0, style::ACCENT);
                ui.label(
                    egui::RichText::new(text::GUI_APP_TITLE.get())
                        .strong()
                        .size(15.0),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.visuals_mut().widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
                    toggled = icons::icon_button(ui, Icon::Sidebar, text::GUI_SIDE_COLLAPSE.get())
                        .clicked();
                });
            });
            ui.add_space(6.0);
            if icons::button_enabled(ui, !busy, Icon::FolderOpen, text::GUI_PICK_FOLDER.get())
                .clicked()
            {
                self.pick_folder();
            }
        }
        if toggled {
            self.prefs.sidebar_names = Some(compact);
            self.prefs_dirty_since
                .get_or_insert_with(std::time::Instant::now);
        }
        ui.add_space(6.0);
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                self.screens(ui);
                self.drives(ui, busy);
                self.saved(ui, busy);
                ui.add_space(8.0);
            });
    }

    /// Écrans de l'analyse affichée (grisés sans analyse ; « Évolution » après une
    /// comparaison seulement), puis « Programmes », qui n'en dépend pas.
    fn screens(&mut self, ui: &mut egui::Ui) {
        let programs = self.programs.open;
        // Sans analyse, l'accueil n'a pas d'autre entrée d'où y revenir.
        if self.programs_available
            && self.session.is_none()
            && item(ui, !programs, true, Icon::Drive, text::GUI_NAV_HOME.get()).clicked()
        {
            self.programs.open = false;
        }
        let current = self.session.as_ref().map(|s| s.tab);
        let has_changes = self
            .session
            .as_ref()
            .is_some_and(|s| s.changes.comparison.is_some());
        self.screen_rects.clear();
        for (tab, icon, label) in SCREENS {
            if tab == Tab::Changes && !has_changes {
                continue;
            }
            let selected = current == Some(tab) && !programs;
            let response = item(ui, selected, current.is_some(), icon, label);
            self.screen_rects.push((tab, response.rect));
            if response.clicked() {
                if let Some(session) = self.session.as_mut() {
                    session.tab = tab;
                }
                self.programs.open = false;
            }
        }
        if self.programs_available
            && item(
                ui,
                programs,
                true,
                Icon::Blocks,
                text::GUI_NAV_PROGRAMS.get(),
            )
            .clicked()
        {
            self.programs.open = true;
        }
    }

    /// Lecteurs : un clic lance l'analyse du lecteur entier.
    fn drives(&mut self, ui: &mut egui::Ui, busy: bool) {
        if compact(ui) {
            heading(ui, text::GUI_SIDE_DRIVES.get());
        } else {
            ui.horizontal(|ui| {
                heading(ui, text::GUI_SIDE_DRIVES.get());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Max), |ui| {
                    if icons::icon_button(ui, Icon::Refresh, text::GUI_SIDE_DRIVES_REFRESH.get())
                        .clicked()
                    {
                        self.refresh_volumes();
                    }
                });
            });
        }
        let analysed = self
            .session
            .as_ref()
            .map(|s| s.lock().root_path().to_path_buf());
        let mut chosen: Option<PathBuf> = None;
        if let Some(folder) = &self.personal
            && item(
                ui,
                analysed.as_ref() == Some(folder),
                !busy,
                Icon::Home,
                text::GUI_HOME_PERSONAL.get(),
            )
            .on_hover_text(folder.to_string_lossy())
            .clicked()
        {
            chosen = Some(folder.clone());
        }
        if let Some(volumes) = self.volumes.as_deref() {
            for g in home::group(volumes) {
                let volume = g.primary;
                let selected = analysed.as_deref() == Some(volume.mount_point.as_path());
                let health = self.health.get(&volume.mount_point);
                let response = drive(ui, volume, self.display.units, selected, !busy, health)
                    .on_hover_text(drive_tooltip(volume, health));
                if response.clicked() {
                    chosen = Some(volume.mount_point.clone());
                }
            }
        } else {
            ui.horizontal(|ui| {
                ui.spinner();
                if !compact(ui) {
                    ui.label(egui::RichText::new(text::GUI_HOME_LOADING.get()).weak());
                }
            });
        }
        if let Some(path) = chosen {
            self.start_scan(&path);
        }
    }

    /// Analyses enregistrées récemment, puis ouvrir, enregistrer et comparer.
    fn saved(&mut self, ui: &mut egui::Ui, busy: bool) {
        heading(ui, text::GUI_SIDE_SAVED.get());
        let mut chosen = None;
        for path in &self.prefs.recent_scans {
            let name = path
                .file_stem()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| path.to_string_lossy().into_owned());
            if item(ui, false, !busy, Icon::Clock, &name)
                .on_hover_text(path.to_string_lossy())
                .clicked()
            {
                chosen = Some(path.clone());
            }
        }
        if let Some(path) = chosen {
            self.open_snapshot_file(path);
        }
        let has_session = self.session.is_some();
        if item(
            ui,
            false,
            !busy,
            Icon::FolderOpen,
            text::GUI_SIDE_OPEN.get(),
        )
        .on_hover_text(text::GUI_SIDE_OPEN_HINT.get())
        .clicked()
        {
            self.open_snapshot();
        }
        let can_save = has_session && !busy;
        if item(ui, false, can_save, Icon::Save, text::GUI_SIDE_SAVE.get())
            .on_hover_text(text::GUI_SIDE_SAVE_HINT.get())
            .clicked()
        {
            self.export(ExportKind::Snapshot, None);
        }
        if item(
            ui,
            false,
            can_save,
            Icon::Compare,
            text::GUI_SIDE_COMPARE.get(),
        )
        .on_hover_text(text::GUI_SIDE_COMPARE_HINT.get())
        .clicked()
        {
            self.compare_snapshot();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use scandisk_core::health::{DiskHealth, Unavailable};
    use scandisk_core::platform::VolumeKind;

    /// « Tout le système » dit que les autres disques restent à part.
    #[test]
    fn the_whole_system_tells_what_it_leaves_out() {
        let volume = Volume {
            mount_point: PathBuf::from("/"),
            label: "/dev/nvme0n1p2".into(),
            fs_type: "btrfs".into(),
            kind: VolumeKind::Fixed,
            space: None,
        };
        assert_eq!(
            drive_tooltip(&volume, None),
            format!("/\n{}", text::GUI_WHOLE_SYSTEM_HINT.get())
        );
    }

    #[test]
    fn drive_tooltip_details_the_disk_health() {
        let volume = Volume {
            mount_point: PathBuf::from("C:\\"),
            label: "Windows".into(),
            fs_type: "NTFS".into(),
            kind: VolumeKind::Fixed,
            space: None,
        };
        assert_eq!(drive_tooltip(&volume, None), "C:\\");
        let worn = DiskHealth {
            model: "Samsung SSD 860 EVO".into(),
            verdict: Verdict::Watch,
            hours: None,
            wear: Some(93),
            bad_sectors: None,
            temperature: None,
        };
        assert_eq!(
            drive_tooltip(&volume, Some(&Ok(worn))),
            format!(
                "C:\\\nSanté du disque : à surveiller · usure 93 %\nSamsung SSD 860 EVO\n{}",
                text::HEALTH_WATCH_HINT.get()
            )
        );
        assert_eq!(
            drive_tooltip(&volume, Some(&Err(Unavailable::ToolMissing))),
            format!(
                "C:\\\nSanté du disque : non disponible ({})",
                text::HEALTH_TOOL_MISSING.get()
            )
        );
    }
}
