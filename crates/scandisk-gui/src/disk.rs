//! Disque qui contient le dossier analysé : capacité, espace utilisé et libre, affichés
//! en bandeau au-dessus de l'arborescence (et espace libre du diagramme circulaire).

use std::path::{Path, PathBuf};

use eframe::egui::{self, Sense, Vec2};
use scandisk_core::platform::{self, Space, Volume};
use scandisk_core::{UnitSystem, format_size, text};

use crate::icons::{self, Icon};
use crate::style;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiskInfo {
    /// Point de montage (Linux) ou lecteur (Windows), par exemple `C:\`.
    pub mount: PathBuf,
    pub space: Space,
    /// L'analyse porte sur le disque entier (et pas sur un de ses dossiers).
    pub whole: bool,
}

impl DiskInfo {
    /// Disque contenant `root` : le volume dont le point de montage est le plus long
    /// préfixe de `root`. `None` si l'espace du disque n'a pas pu être lu.
    pub fn of(root: &Path) -> Option<DiskInfo> {
        let space = platform::space_of_path(root)?;
        let volumes = platform::list_volumes();
        let mount = containing_mount(&volumes, root)
            .unwrap_or_else(|| root.ancestors().last().unwrap_or(root).to_path_buf());
        Some(DiskInfo {
            whole: mount == root,
            mount,
            space,
        })
    }

    pub fn used(&self) -> u64 {
        self.space.total.saturating_sub(self.space.free)
    }
}

/// Point de montage le plus long qui contient `root`.
fn containing_mount(volumes: &[Volume], root: &Path) -> Option<PathBuf> {
    volumes
        .iter()
        .map(|v| &v.mount_point)
        .filter(|m| root.starts_with(m))
        .max_by_key(|m| m.components().count())
        .cloned()
}

/// Bandeau « C:\ [barre] 262 Gio utilisés · 690 Gio libres · 952 Gio au total ».
pub fn bar(ui: &mut egui::Ui, disk: &DiskInfo, units: UnitSystem) {
    let used = disk.used();
    let fraction = if disk.space.total == 0 {
        0.0
    } else {
        used as f32 / disk.space.total as f32
    };
    ui.horizontal(|ui| {
        icons::label(
            ui,
            Icon::Drive,
            egui::RichText::new(disk.mount.to_string_lossy()).strong(),
        );
        let (rect, response) = ui.allocate_exact_size(Vec2::new(240.0, 14.0), Sense::hover());
        let painter = ui.painter();
        painter.rect_filled(rect, 4.0, ui.visuals().extreme_bg_color);
        let mut filled = rect;
        filled.set_width(rect.width() * fraction.clamp(0.0, 1.0));
        painter.rect_filled(filled, 4.0, style::usage_color(fraction));
        response.on_hover_text(format!(
            "{} {}",
            scandisk_core::units::format_percent(used, disk.space.total),
            text::GUI_DISK_USED
        ));
        ui.label(format!(
            "{} {} · {} {} · {} {}",
            format_size(used, units),
            text::GUI_DISK_USED,
            format_size(disk.space.free, units),
            text::GUI_DISK_FREE,
            format_size(disk.space.total, units),
            text::GUI_DISK_TOTAL,
        ));
        if !disk.whole {
            ui.label(egui::RichText::new(text::GUI_DISK_CONTAINING).weak());
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use scandisk_core::platform::VolumeKind;

    fn volume(mount: &str) -> Volume {
        Volume {
            mount_point: PathBuf::from(mount),
            label: String::new(),
            fs_type: String::new(),
            kind: VolumeKind::Fixed,
            space: None,
        }
    }

    #[test]
    fn longest_mount_point_wins() {
        let volumes = [volume("/"), volume("/home"), volume("/mnt/data")];
        let mount = |p: &str| containing_mount(&volumes, Path::new(p));
        assert_eq!(mount("/home/moi/Documents"), Some(PathBuf::from("/home")));
        assert_eq!(mount("/home"), Some(PathBuf::from("/home")));
        assert_eq!(mount("/usr"), Some(PathBuf::from("/")));
        // « /homes » n'est pas sous « /home » : comparaison par composants.
        assert_eq!(mount("/homes"), Some(PathBuf::from("/")));
    }
}
