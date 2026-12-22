//! Écran d'accueil : liste des lecteurs / volumes avec leur occupation.

use std::path::{Path, PathBuf};

use eframe::egui::{self, Align2, FontId, Pos2, Rect, Sense, Vec2};
use scandisk_core::platform::{Volume, VolumeKind};
use scandisk_core::units::format_percent;
use scandisk_core::{UnitSystem, format_size, text};

use crate::icons::{self, Icon};
use crate::style;
use crate::widgets::elide;

const CARD_HEIGHT: f32 = 84.0;
/// Hauteur ajoutée à une carte qui liste d'autres points de montage du même disque.
const CHIPS_HEIGHT: f32 = 28.0;
/// Largeur à partir de laquelle les lecteurs s'affichent sur deux colonnes.
const TWO_COLUMNS_FROM: f32 = 640.0;
/// Largeur d'une carte en dessous de laquelle la capacité du lecteur n'est plus rappelée.
const NARROW_CARD: f32 = 400.0;

pub(crate) fn kind_label(kind: VolumeKind) -> (Icon, &'static str) {
    match kind {
        VolumeKind::Fixed => (Icon::Drive, text::GUI_KIND_FIXED.get()),
        VolumeKind::Removable => (Icon::Usb, text::GUI_KIND_REMOVABLE.get()),
        VolumeKind::Network => (Icon::Network, text::GUI_KIND_NETWORK.get()),
        VolumeKind::Optical => (Icon::Optical, text::GUI_KIND_OPTICAL.get()),
        VolumeKind::Other => (Icon::Drive, text::GUI_KIND_OTHER.get()),
    }
}

/// Résultat de l'interaction avec l'écran d'accueil.
pub enum HomeAction {
    Scan(PathBuf),
    PickFolder,
    OpenScan,
    Refresh,
}

/// Dossier personnel, proposé en premier sous Linux.
pub(crate) fn partage() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").filter(|_| cfg!(unix))?;
    let home = PathBuf::from(home);
    (home.is_absolute() && home.parent().is_some() && home.is_dir()).then_some(home)
}

/// Nom d'un lecteur : son point de montage, sauf « / », qui contient tout le système.
pub(crate) fn volume_name(volume: &Volume) -> String {
    if volume.mount_point == Path::new("/") {
        text::GUI_WHOLE_SYSTEM.get().to_owned()
    } else {
        volume.mount_point.to_string_lossy().into_owned()
    }
}

/// Ce que « Tout le système » ne comprend pas.
pub(crate) fn volume_hint(volume: &Volume) -> Option<&'static str> {
    (volume.mount_point == Path::new("/")).then(|| text::GUI_WHOLE_SYSTEM_HINT.get())
}

/// Points de montage d'un même périphérique (sous-volumes btrfs, montages liés…) :
/// une seule carte, les autres chemins en pastilles cliquables.
pub(crate) struct Group<'a> {
    pub primary: &'a Volume,
    pub others: Vec<&'a Volume>,
}

pub(crate) fn group(volumes: &[Volume]) -> Vec<Group<'_>> {
    let mut groups: Vec<Group<'_>> = Vec::new();
    for volume in volumes {
        let shared_device = volume.label.starts_with("/dev/") && volume.kind != VolumeKind::Network;
        let existing = groups.iter_mut().find(|g| {
            shared_device && g.primary.label == volume.label && g.primary.space == volume.space
        });
        match existing {
            Some(g) => g.others.push(volume),
            None => groups.push(Group {
                primary: volume,
                others: Vec::new(),
            }),
        }
    }
    groups
}

/// Dessine l'écran d'accueil. `volumes` vaut `None` pendant la recherche ; `personal` : dossier
/// personnel, proposé en premier ; `focus` : son bouton prend le clavier.
pub fn show(
    ui: &mut egui::Ui,
    volumes: Option<&[Volume]>,
    units: UnitSystem,
    personal: Option<&Path>,
    focus: bool,
) -> Option<HomeAction> {
    let mut action = None;
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            egui::Frame::new()
                .inner_margin(egui::Margin::symmetric(16, 14))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    page(ui, volumes, units, personal, focus, &mut action);
                });
        });
    action
}

fn page(
    ui: &mut egui::Ui,
    volumes: Option<&[Volume]>,
    units: UnitSystem,
    personal: Option<&Path>,
    focus: bool,
    action: &mut Option<HomeAction>,
) {
    ui.label(egui::RichText::new(text::GUI_HOME_TITLE.get()).size(style::KEY_SIZE));
    ui.label(egui::RichText::new(text::GUI_HOME_HINT.get()).weak());
    ui.add_space(12.0);
    if let Some(folder) = personal {
        if personal_card(ui, folder, focus) {
            *action = Some(HomeAction::Scan(folder.to_path_buf()));
        }
        ui.add_space(8.0);
    }
    ui.scope(|ui| {
        ui.spacing_mut().button_padding = Vec2::new(14.0, 8.0);
        ui.horizontal_wrapped(|ui| {
            let choose = text::GUI_HOME_CHOOSE.get();
            let choose = if personal.is_some() {
                icons::button(ui, Icon::FolderOpen, choose)
            } else {
                icons::primary(ui, Some(Icon::FolderOpen), choose)
            };
            if choose.clicked() {
                *action = Some(HomeAction::PickFolder);
            }
            if icons::button(ui, Icon::History, text::GUI_OPEN_SCAN.get()).clicked() {
                *action = Some(HomeAction::OpenScan);
            }
        });
    });
    ui.add_space(14.0);
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(text::GUI_SIDE_DRIVES.get()).weak());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if icons::button(ui, Icon::Refresh, text::GUI_HOME_REFRESH.get()).clicked() {
                *action = Some(HomeAction::Refresh);
            }
        });
    });
    ui.add_space(4.0);
    let Some(volumes) = volumes else {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label(text::GUI_HOME_LOADING.get());
        });
        return;
    };
    if volumes.is_empty() {
        crate::view::empty_state(ui, Icon::Drive, text::GUI_HOME_NONE.get(), None);
        return;
    }
    let groups = group(volumes);
    let gap = 12.0;
    let columns = if ui.available_width() >= TWO_COLUMNS_FROM {
        groups.len().min(2)
    } else {
        1
    };
    let width = (ui.available_width() - gap * (columns as f32 - 1.0)) / columns as f32;
    for chunk in groups.chunks(columns) {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for g in chunk {
                if let Some(path) = card(ui, g, units, width) {
                    *action = Some(HomeAction::Scan(path));
                }
            }
        });
        ui.add_space(gap - ui.spacing().item_spacing.y);
    }
}

/// Carte du dossier personnel : nom, chemin et bouton « Analyser ». Vrai si l'utilisateur l'a
/// choisie.
fn personal_card(ui: &mut egui::Ui, folder: &Path, focus: bool) -> bool {
    let size = Vec2::new(ui.available_width(), 70.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::CLICK);
    let visuals = ui.visuals().clone();
    let painter = ui.painter_at(rect);
    let fill = if response.hovered() {
        visuals.widgets.hovered.weak_bg_fill
    } else {
        visuals.faint_bg_color
    };
    painter.rect(
        rect,
        10.0,
        fill,
        egui::Stroke::new(1.0, style::ACCENT),
        egui::StrokeKind::Inside,
    );
    icons::paint(
        &painter,
        Rect::from_center_size(
            Pos2::new(rect.left() + 30.0, rect.center().y),
            Vec2::splat(24.0),
        ),
        Icon::Home,
        visuals.hyperlink_color,
    );
    let button = ui
        .scope_builder(
            egui::UiBuilder::new()
                .max_rect(rect.shrink2(Vec2::new(16.0, 0.0)))
                .layout(egui::Layout::right_to_left(egui::Align::Center)),
            |ui| {
                ui.spacing_mut().button_padding = Vec2::new(12.0, 8.0);
                icons::primary(ui, None, text::GUI_HOME_SCAN.get())
            },
        )
        .inner;
    if focus {
        button.request_focus();
    }
    let left = rect.left() + 57.0;
    let width = button.rect.left() - 12.0 - left;
    painter.text(
        Pos2::new(left, rect.top() + 26.0),
        Align2::LEFT_CENTER,
        text::GUI_HOME_PERSONAL.get(),
        FontId::proportional(16.0),
        visuals.strong_text_color(),
    );
    let font = FontId::proportional(style::SMALL_SIZE);
    let detail = format!(
        "{} · {}",
        folder.display(),
        text::GUI_HOME_PERSONAL_DETAIL.get()
    );
    painter.text(
        Pos2::new(left, rect.top() + 46.0),
        Align2::LEFT_CENTER,
        elide(&painter, &detail, &font, width),
        font,
        visuals.weak_text_color(),
    );
    let clicked = response.clicked() || button.clicked();
    response.on_hover_cursor(egui::CursorIcon::PointingHand);
    clicked
}

/// Une carte cliquable : icône, nom, barre et chiffres d'occupation, chemin et type, puis les
/// autres points de montage du disque en pastilles. Renvoie le chemin à analyser si
/// l'utilisateur a cliqué.
fn card(ui: &mut egui::Ui, g: &Group<'_>, units: UnitSystem, width: f32) -> Option<PathBuf> {
    let volume = g.primary;
    let height = if g.others.is_empty() {
        CARD_HEIGHT
    } else {
        CARD_HEIGHT + CHIPS_HEIGHT
    };
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
    let mut chosen = response.clicked().then(|| volume.mount_point.clone());
    let visuals = ui.visuals().clone();
    let painter = ui.painter_at(rect);
    let hovered = response.hovered();
    let fill = if hovered {
        visuals.widgets.hovered.weak_bg_fill
    } else {
        visuals.faint_bg_color
    };
    painter.rect_filled(rect, 10.0, fill);
    if hovered {
        painter.rect_stroke(
            rect,
            10.0,
            egui::Stroke::new(1.5, style::ACCENT),
            egui::StrokeKind::Inside,
        );
    }
    let (icon, kind) = kind_label(volume.kind);
    icons::paint(
        &painter,
        Rect::from_center_size(
            Pos2::new(rect.left() + 28.0, rect.top() + 34.0),
            Vec2::splat(24.0),
        ),
        icon,
        visuals.text_color(),
    );
    let left = rect.left() + 54.0;
    let right = rect.right() - 16.0;
    let small = FontId::proportional(style::SMALL_SIZE);
    let (name_y, detail_y) = (rect.top() + 23.0, rect.top() + 63.0);

    // Occupation : pourcentage, barre colorée selon le remplissage, espace libre.
    let (used, free) = match volume.space.filter(|space| space.total > 0) {
        Some(space) => {
            let used = space.total.saturating_sub(space.free);
            let fraction = used as f32 / space.total as f32;
            let bar = Rect::from_min_max(
                Pos2::new(left, rect.top() + 39.0),
                Pos2::new(right, rect.top() + 46.0),
            );
            painter.rect_filled(bar, 3.5, visuals.extreme_bg_color);
            painter.rect_filled(
                Rect::from_min_size(bar.min, Vec2::new(bar.width() * fraction, bar.height())),
                3.5,
                style::usage_color(fraction),
            );
            let percent = format_percent(used, space.total);
            let free = format_size(space.free, units);
            (
                format!("{percent} {}", text::GUI_VOLUME_USED.get()),
                if width < NARROW_CARD {
                    format!("{free} {}", text::GUI_VOLUME_FREE.get())
                } else {
                    format!(
                        "{free} {} {}",
                        text::GUI_VOLUME_FREE_OF.get(),
                        format_size(space.total, units)
                    )
                },
            )
        }
        None => (String::new(), text::GUI_VOLUME_UNKNOWN.get().to_owned()),
    };
    let used = painter.text(
        Pos2::new(right, name_y),
        Align2::RIGHT_CENTER,
        used,
        FontId::proportional(style::BODY_SIZE),
        visuals.strong_text_color(),
    );
    let free = painter.text(
        Pos2::new(right, detail_y),
        Align2::RIGHT_CENTER,
        free,
        small.clone(),
        visuals.weak_text_color(),
    );
    let name = volume_name(volume);
    let title = FontId::proportional(16.0);
    painter.text(
        Pos2::new(left, name_y),
        Align2::LEFT_CENTER,
        elide(&painter, &name, &title, used.left() - 12.0 - left),
        title,
        visuals.strong_text_color(),
    );
    let mut detail = vec![kind.to_string()];
    let mount = volume.mount_point.to_string_lossy();
    if mount != name {
        detail.insert(0, mount.into_owned());
    }
    if !volume.label.is_empty() {
        detail.push(volume.label.clone());
    }
    if !volume.fs_type.is_empty() {
        detail.push(volume.fs_type.clone());
    }
    let detail = detail.join(" · ");
    let shown = elide(&painter, &detail, &small, free.left() - 12.0 - left);
    let cut = shown != detail;
    painter.text(
        Pos2::new(left, detail_y),
        Align2::LEFT_CENTER,
        shown,
        small,
        visuals.weak_text_color(),
    );
    if !g.others.is_empty() {
        if let Some(path) = chips(ui, &painter, rect, left, &g.others) {
            chosen = Some(path);
        }
    }
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    let mut tip = Vec::new();
    if cut {
        tip.push(format!("{name}\n{detail}"));
    }
    tip.extend(volume_hint(volume).map(str::to_owned));
    if !tip.is_empty() {
        response.on_hover_text(tip.join("\n"));
    }
    chosen
}

/// Pastilles des autres points de montage, en bas de la carte.
fn chips(
    ui: &egui::Ui,
    painter: &egui::Painter,
    card: Rect,
    left: f32,
    others: &[&Volume],
) -> Option<PathBuf> {
    let visuals = ui.visuals().clone();
    let font = FontId::proportional(style::SMALL_SIZE);
    let y = card.bottom() - CHIPS_HEIGHT / 2.0 - 6.0;
    let label = painter.text(
        Pos2::new(left, y),
        Align2::LEFT_CENTER,
        text::GUI_VOLUME_ALSO.get(),
        font.clone(),
        visuals.weak_text_color(),
    );
    let mut x = label.right() + 8.0;
    let mut chosen = None;
    for (index, volume) in others.iter().enumerate() {
        let path = volume.mount_point.to_string_lossy().into_owned();
        let galley = painter.layout_no_wrap(path.clone(), font.clone(), visuals.text_color());
        let chip = Rect::from_min_size(
            Pos2::new(x, y - 11.0),
            Vec2::new(galley.size().x + 16.0, 22.0),
        );
        if chip.right() > card.right() - 56.0 && index + 1 < others.len()
            || chip.right() > card.right() - 12.0
        {
            // Plus de place : une pastille « +N » liste les chemins restants au survol.
            let rest: Vec<String> = others[index..]
                .iter()
                .map(|v| v.mount_point.to_string_lossy().into_owned())
                .collect();
            let more = Rect::from_min_size(Pos2::new(x, y - 11.0), Vec2::new(40.0, 22.0));
            painter.rect_filled(more, 11.0, visuals.extreme_bg_color);
            painter.text(
                more.center(),
                Align2::CENTER_CENTER,
                format!("+{}", rest.len()),
                font.clone(),
                visuals.text_color(),
            );
            ui.interact(
                more,
                ui.scope_id().with(("more", left as i32)),
                Sense::hover(),
            )
            .on_hover_text(rest.join("\n"));
            break;
        }
        x = chip.right() + 6.0;
        let response = ui.interact(chip, ui.scope_id().with(("chip", &path)), Sense::click());
        let fill = if response.hovered() {
            style::translucent(style::ACCENT, 90)
        } else {
            visuals.extreme_bg_color
        };
        painter.rect_filled(chip, 11.0, fill);
        painter.galley(
            Pos2::new(chip.left() + 8.0, chip.center().y - galley.size().y / 2.0),
            galley,
            visuals.text_color(),
        );
        if response.clicked() {
            chosen = Some(volume.mount_point.clone());
        }
        response.on_hover_cursor(egui::CursorIcon::PointingHand);
    }
    chosen
}

#[cfg(test)]
mod tests {
    use super::*;
    use scandisk_core::platform::Space;

    fn volume(path: &str, label: &str, total: u64) -> Volume {
        Volume {
            mount_point: PathBuf::from(path),
            label: label.to_string(),
            fs_type: "btrfs".to_string(),
            kind: VolumeKind::Fixed,
            space: Some(Space { total, free: 1 }),
        }
    }

    #[test]
    fn mounts_of_one_device_are_grouped() {
        let volumes = [
            volume("/", "/dev/nvme0n1p2", 100),
            volume("/boot", "/dev/nvme0n1p1", 10),
            volume("/home", "/dev/nvme0n1p2", 100),
            volume("/srv", "/dev/nvme0n1p2", 100),
            volume("C:\\", "Windows", 50),
            volume("D:\\", "Windows", 50),
        ];
        let groups = group(&volumes);
        let shape: Vec<(String, usize)> = groups
            .iter()
            .map(|g| {
                (
                    g.primary.mount_point.to_string_lossy().into_owned(),
                    g.others.len(),
                )
            })
            .collect();
        assert_eq!(
            shape,
            [
                ("/".to_string(), 2),
                ("/boot".to_string(), 0),
                ("C:\\".to_string(), 0),
                ("D:\\".to_string(), 0),
            ],
            "même nom de volume Windows : pas de regroupement"
        );
    }
}
