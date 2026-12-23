//! Écran d'accueil : liste des lecteurs / volumes avec leur occupation.

use std::path::{Path, PathBuf};

use eframe::egui::{self, Align2, FontId, Pos2, Rect, Sense, Vec2};
use scandisk_core::platform::{Volume, VolumeKind};
use scandisk_core::units::format_percent;
use scandisk_core::{UnitSystem, format_size, text};

use crate::fonts::{Weight, Weighted};
use crate::icons::{self, Icon};
use crate::palette::Palette;
use crate::style;
use crate::widgets::{GAP, badge, elide, follow_focus, gauge, paint_card};

const CARD_HEIGHT: f32 = 90.0;
/// Hauteur ajoutée à une carte qui liste d'autres points de montage du même disque.
const CHIPS_HEIGHT: f32 = 34.0;
/// Début du texte d'une carte, après son icône.
const CARD_TEXT: f32 = 76.0;
/// Taille du nom d'une carte.
const CARD_TITLE: f32 = 15.5;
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

/// Ce que « Tout le système » ne comprend pas ; `cross` : l'analyse traverse les points de montage.
pub(crate) fn volume_hint(volume: &Volume, cross: bool) -> Option<&'static str> {
    let hint = if cross {
        &text::GUI_WHOLE_SYSTEM_CROSS_HINT
    } else {
        &text::GUI_WHOLE_SYSTEM_HINT
    };
    (volume.mount_point == Path::new("/")).then(|| hint.get())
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
/// personnel, proposé en premier ; `focus` : son bouton prend le clavier ; `cross` : l'analyse
/// traverse les points de montage.
pub fn show(
    ui: &mut egui::Ui,
    volumes: Option<&[Volume]>,
    units: UnitSystem,
    personal: Option<&Path>,
    focus: bool,
    cross: bool,
) -> Option<HomeAction> {
    let mut action = None;
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            // L'ombre des cartes n'est pas coupée.
            let inside = egui::Margin::symmetric(0, 2);
            egui::Frame::new().inner_margin(inside).show(ui, |ui| {
                ui.set_width(ui.available_width());
                page(ui, volumes, units, personal, focus, cross, &mut action);
            });
            follow_focus(ui);
        });
    action
}

fn page(
    ui: &mut egui::Ui,
    volumes: Option<&[Volume]>,
    units: UnitSystem,
    personal: Option<&Path>,
    focus: bool,
    cross: bool,
    action: &mut Option<HomeAction>,
) {
    if let Some(folder) = personal {
        if personal_card(ui, folder, focus) {
            *action = Some(HomeAction::Scan(folder.to_path_buf()));
        }
        ui.add_space(GAP - ui.spacing().item_spacing.y);
    }
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        let choose = text::GUI_HOME_CHOOSE.get();
        let choose = if personal.is_some() {
            icons::large(ui, Icon::FolderOpen, choose)
        } else {
            icons::primary(ui, Some(Icon::FolderOpen), choose)
        };
        if choose.clicked() {
            *action = Some(HomeAction::PickFolder);
        }
        if icons::large(ui, Icon::History, text::GUI_OPEN_SCAN.get()).clicked() {
            *action = Some(HomeAction::OpenScan);
        }
    });
    ui.add_space(18.0);
    ui.horizontal(|ui| {
        let drives = egui::RichText::new(text::GUI_SIDE_DRIVES.get());
        ui.label(drives.size(style::SECTION_SIZE).semibold());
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
    let gap = GAP;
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
                if let Some(path) = card(ui, g, units, width, cross) {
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
    let size = Vec2::new(ui.available_width(), 91.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::CLICK);
    let palette = Palette::of(ui);
    let painter = ui.painter().clone();
    let fill = if response.hovered() {
        palette.hover
    } else {
        palette.card
    };
    paint_card(&painter, rect, palette, fill, true);
    let at = Pos2::new(rect.left() + 43.0, rect.center().y);
    badge(&painter, at, Icon::Home, palette);
    let button = ui
        .scope_builder(
            egui::UiBuilder::new()
                .max_rect(rect.shrink2(Vec2::new(22.0, 0.0)))
                .layout(egui::Layout::right_to_left(egui::Align::Center)),
            |ui| icons::primary(ui, None, text::GUI_HOME_SCAN.get()),
        )
        .inner;
    if focus {
        button.request_focus();
    }
    let left = rect.left() + 81.0;
    let width = button.rect.left() - 12.0 - left;
    painter.text(
        Pos2::new(left, rect.top() + 36.0),
        Align2::LEFT_CENTER,
        text::GUI_HOME_PERSONAL.get(),
        Weight::SemiBold.font(CARD_TITLE),
        palette.ink,
    );
    let font = FontId::proportional(style::BODY_SIZE);
    let detail = format!(
        "{} · {}",
        folder.display(),
        text::GUI_HOME_PERSONAL_DETAIL.get()
    );
    painter.text(
        Pos2::new(left, rect.top() + 57.0),
        Align2::LEFT_CENTER,
        elide(&painter, &detail, &font, width),
        font,
        palette.muted,
    );
    let clicked = response.clicked() || button.clicked();
    response.on_hover_cursor(egui::CursorIcon::PointingHand);
    clicked
}

/// Une carte cliquable : icône, nom, barre et chiffres d'occupation, chemin et type, puis les
/// autres points de montage du disque en pastilles. Renvoie le chemin à analyser si
/// l'utilisateur a cliqué.
fn card(
    ui: &mut egui::Ui,
    g: &Group<'_>,
    units: UnitSystem,
    width: f32,
    cross: bool,
) -> Option<PathBuf> {
    let volume = g.primary;
    let height = if g.others.is_empty() {
        CARD_HEIGHT
    } else {
        CARD_HEIGHT + CHIPS_HEIGHT
    };
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
    let mut chosen = response.clicked().then(|| volume.mount_point.clone());
    let palette = Palette::of(ui);
    let painter = ui.painter().clone();
    let hovered = response.hovered();
    let fill = if hovered { palette.hover } else { palette.card };
    paint_card(&painter, rect, palette, fill, hovered);
    let (icon, kind) = kind_label(volume.kind);
    let at = Pos2::new(rect.left() + 40.0, rect.top() + 37.0);
    badge(&painter, at, icon, palette);
    let left = rect.left() + CARD_TEXT;
    let right = rect.right() - 18.0;
    let small = FontId::proportional(style::SMALL_SIZE);
    let (name_y, detail_y) = (rect.top() + 26.0, rect.top() + 68.0);

    // Occupation : pourcentage, barre colorée selon le remplissage, espace libre.
    let (used, free) = match volume.space.filter(|space| space.total > 0) {
        Some(space) => {
            let used = space.total.saturating_sub(space.free);
            let fraction = used as f32 / space.total as f32;
            let bar = Rect::from_min_max(
                Pos2::new(left, rect.top() + 44.0),
                Pos2::new(right, rect.top() + 52.0),
            );
            let color = palette.usage(fraction);
            gauge(&painter, bar, fraction, color, palette.gauge_track);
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
        Weight::Medium.font(style::BODY_SIZE),
        palette.ink,
    );
    let free = painter.text(
        Pos2::new(right, detail_y),
        Align2::RIGHT_CENTER,
        free,
        small.clone(),
        palette.muted,
    );
    let name = volume_name(volume);
    let title = Weight::SemiBold.font(style::SECTION_SIZE);
    painter.text(
        Pos2::new(left, name_y),
        Align2::LEFT_CENTER,
        elide(&painter, &name, &title, used.left() - 12.0 - left),
        title,
        palette.ink,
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
        palette.muted,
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
    tip.extend(volume_hint(volume, cross).map(str::to_owned));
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
    let palette = Palette::of(ui);
    let line = egui::Stroke::new(1.0, palette.line);
    let inside = egui::StrokeKind::Inside;
    let font = FontId::proportional(style::SMALL_SIZE);
    let y = card.bottom() - CHIPS_HEIGHT / 2.0 - 10.0;
    let label = painter.text(
        Pos2::new(left, y),
        Align2::LEFT_CENTER,
        text::GUI_VOLUME_ALSO.get(),
        font.clone(),
        palette.muted,
    );
    let mut x = label.right() + 8.0;
    let mut chosen = None;
    for (index, volume) in others.iter().enumerate() {
        let path = volume.mount_point.to_string_lossy().into_owned();
        let galley = painter.layout_no_wrap(path.clone(), font.clone(), palette.muted);
        let chip = Rect::from_min_size(
            Pos2::new(x, y - 13.0),
            Vec2::new(galley.size().x + 18.0, 26.0),
        );
        if chip.right() > card.right() - 56.0 && index + 1 < others.len()
            || chip.right() > card.right() - 12.0
        {
            // Plus de place : une pastille « +N » liste les chemins restants au survol.
            let rest: Vec<String> = others[index..]
                .iter()
                .map(|v| v.mount_point.to_string_lossy().into_owned())
                .collect();
            let more = Rect::from_min_size(Pos2::new(x, y - 13.0), Vec2::new(40.0, 26.0));
            painter.rect(more, 7.0, palette.card, line, inside);
            painter.text(
                more.center(),
                Align2::CENTER_CENTER,
                format!("+{}", rest.len()),
                font.clone(),
                palette.muted,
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
            palette.accent_soft
        } else {
            palette.card
        };
        painter.rect(chip, 7.0, fill, line, inside);
        painter.galley(
            Pos2::new(chip.left() + 9.0, chip.center().y - galley.size().y / 2.0),
            galley,
            palette.muted,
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
