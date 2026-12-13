//! Écran d'accueil : liste des lecteurs / volumes avec leur occupation.

use std::path::PathBuf;

use eframe::egui::{self, Align2, FontId, Pos2, Rect, Sense, Vec2};
use scandisk_core::platform::{Volume, VolumeKind};
use scandisk_core::units::format_percent;
use scandisk_core::{UnitSystem, format_size, text};

use crate::icons::{self, Icon};
use crate::style;

const CARD_HEIGHT: f32 = 74.0;
/// Hauteur ajoutée à une carte qui liste d'autres points de montage du même disque.
const CHIPS_HEIGHT: f32 = 34.0;
/// Largeur à partir de laquelle les lecteurs s'affichent sur deux colonnes.
const TWO_COLUMNS_FROM: f32 = 1000.0;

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
    Refresh,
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

/// Dessine l'écran d'accueil. `volumes` vaut `None` pendant la recherche.
pub fn show(
    ui: &mut egui::Ui,
    volumes: Option<&[Volume]>,
    units: UnitSystem,
) -> Option<HomeAction> {
    let mut action = None;
    ui.add_space(14.0);
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(
                egui::RichText::new(text::GUI_APP_TITLE.get())
                    .size(26.0)
                    .strong(),
            );
            ui.label(egui::RichText::new(text::GUI_HOME_SUBTITLE.get()).weak());
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if icons::button(ui, Icon::Refresh, text::GUI_HOME_REFRESH.get()).clicked() {
                action = Some(HomeAction::Refresh);
            }
        });
    });
    ui.add_space(14.0);
    ui.label(egui::RichText::new(text::GUI_HOME_TITLE.get()).size(16.0));
    ui.add_space(8.0);
    let Some(volumes) = volumes else {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label(text::GUI_HOME_LOADING.get());
        });
        return action;
    };
    if volumes.is_empty() {
        crate::view::empty_state(ui, Icon::Drive, text::GUI_HOME_NONE.get(), None);
        return action;
    }
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let columns = if ui.available_width() >= TWO_COLUMNS_FROM {
                2
            } else {
                1
            };
            let gap = 10.0;
            let width = (ui.available_width() - gap * (columns as f32 - 1.0)) / columns as f32;
            let groups = group(volumes);
            for chunk in groups.chunks(columns) {
                let height = if chunk.iter().any(|g| !g.others.is_empty()) {
                    CARD_HEIGHT + CHIPS_HEIGHT
                } else {
                    CARD_HEIGHT
                };
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    for g in chunk {
                        if let Some(path) = card(ui, g, units, Vec2::new(width, height)) {
                            action = Some(HomeAction::Scan(path));
                        }
                    }
                });
                ui.add_space(gap);
            }
        });
    action
}

/// Une carte cliquable : icône, point de montage, nom/type, barre et chiffres
/// d'occupation, puis les autres points de montage du disque en pastilles. Renvoie le
/// chemin à analyser si l'utilisateur a cliqué.
fn card(ui: &mut egui::Ui, g: &Group<'_>, units: UnitSystem, size: Vec2) -> Option<PathBuf> {
    let volume = g.primary;
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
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
            Pos2::new(rect.left() + 32.0, rect.center().y),
            Vec2::splat(28.0),
        ),
        icon,
        visuals.text_color(),
    );
    let text_left = rect.left() + 62.0;
    let bar_width = (rect.width() * 0.38).clamp(140.0, 300.0);
    let text_clip = Rect::from_min_max(
        rect.min,
        Pos2::new(rect.right() - bar_width - 24.0, rect.bottom()),
    );
    let text_painter = painter.with_clip_rect(text_clip);
    text_painter.text(
        Pos2::new(text_left, rect.top() + 24.0),
        Align2::LEFT_CENTER,
        volume.mount_point.to_string_lossy(),
        FontId::proportional(17.0),
        visuals.strong_text_color(),
    );
    let mut detail = vec![kind.to_string()];
    if !volume.label.is_empty() {
        detail.push(volume.label.clone());
    }
    if !volume.fs_type.is_empty() {
        detail.push(volume.fs_type.clone());
    }
    text_painter.text(
        Pos2::new(text_left, rect.top() + 50.0),
        Align2::LEFT_CENTER,
        detail.join(" · "),
        FontId::proportional(12.5),
        visuals.weak_text_color(),
    );

    // Occupation : pourcentage, barre colorée selon le remplissage, espace libre.
    let bar = Rect::from_min_size(
        Pos2::new(rect.right() - bar_width - 16.0, rect.top() + 32.0),
        Vec2::new(bar_width, 10.0),
    );
    match volume.space {
        Some(space) if space.total > 0 => {
            let used = space.total.saturating_sub(space.free);
            let fraction = used as f32 / space.total as f32;
            painter.rect_filled(bar, 5.0, visuals.extreme_bg_color);
            painter.rect_filled(
                Rect::from_min_size(bar.min, Vec2::new(bar.width() * fraction, bar.height())),
                5.0,
                style::usage_color(fraction),
            );
            painter.text(
                Pos2::new(bar.right(), rect.top() + 18.0),
                Align2::RIGHT_CENTER,
                format!(
                    "{} {}",
                    format_percent(used, space.total),
                    text::GUI_VOLUME_USED.get()
                ),
                FontId::proportional(13.0),
                visuals.strong_text_color(),
            );
            painter.text(
                Pos2::new(bar.right(), rect.top() + 56.0),
                Align2::RIGHT_CENTER,
                format!(
                    "{} {} {}",
                    format_size(space.free, units),
                    text::GUI_VOLUME_FREE_OF.get(),
                    format_size(space.total, units)
                ),
                FontId::proportional(12.5),
                visuals.weak_text_color(),
            );
        }
        _ => {
            painter.text(
                Pos2::new(bar.right(), rect.center().y),
                Align2::RIGHT_CENTER,
                text::GUI_VOLUME_UNKNOWN.get(),
                FontId::proportional(12.5),
                visuals.weak_text_color(),
            );
        }
    }
    if !g.others.is_empty() {
        if let Some(path) = chips(ui, &painter, rect, text_left, &g.others) {
            chosen = Some(path);
        }
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand);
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
    let font = FontId::proportional(12.5);
    let y = card.bottom() - CHIPS_HEIGHT / 2.0 - 4.0;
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
