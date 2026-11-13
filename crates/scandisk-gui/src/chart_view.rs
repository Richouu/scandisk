//! Diagramme circulaire « où est stocké quoi » : les parts du dossier choisi dans
//! l'arborescence (sous-dossiers, fichiers directs, autres) et, pour un disque entier,
//! l'espace libre. Étiquettes à l'extérieur, reliées à leur part par un trait.
//!
//! Clic sur la part d'un dossier : ce dossier est sélectionné dans l'arborescence, et le
//! diagramme le détaille à son tour. Clic droit : mêmes actions que dans l'arborescence.

use std::f32::consts::{FRAC_PI_2, TAU};

use eframe::egui::{self, Align2, Color32, FontId, Mesh, Pos2, Sense, Stroke, Vec2};
use scandisk_core::analysis::SizeKind;
use scandisk_core::chart::{DiskShare, Slice, SliceKind, breakdown};
use scandisk_core::units::format_percent;
use scandisk_core::{NodeId, Tree, format_size, text};

use crate::format;
use crate::view::{DisplayOptions, ViewAction, context_menu};

/// Couleurs des parts (sous-dossiers et fichiers), dans l'ordre des tailles.
const PALETTE: [Color32; 9] = [
    Color32::from_rgb(0x2b, 0x7b, 0xb9),
    Color32::from_rgb(0x1b, 0xb6, 0xa8),
    Color32::from_rgb(0xf4, 0xa2, 0x3c),
    Color32::from_rgb(0x8e, 0x5c, 0xc8),
    Color32::from_rgb(0xe0, 0x5a, 0x5a),
    Color32::from_rgb(0x5a, 0xb0, 0x4e),
    Color32::from_rgb(0xd9, 0x6c, 0xb5),
    Color32::from_rgb(0x9a, 0x7b, 0x4f),
    Color32::from_rgb(0x4f, 0xa3, 0xd9),
];
/// Rayon en dessous duquel les étiquettes extérieures ne tiennent plus : on n'affiche
/// alors que le disque, et les infobulles.
const MIN_LABELLED_RADIUS: f32 = 70.0;
/// Écart entre le cercle et les étiquettes.
const LABEL_GAP: f32 = 26.0;
/// Agrandissement de la part survolée.
const HOVER_GROW: f32 = 6.0;

/// Demande issue du diagramme, traitée par l'application.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChartEvent {
    /// Sélectionner ce dossier dans l'arborescence (le diagramme le détaille ensuite).
    Select(NodeId),
}

/// Une part placée : angle de départ et ouverture, en radians depuis midi, sens horaire.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Placed {
    pub slice: Slice,
    pub start: f32,
    pub sweep: f32,
}

pub struct ChartView {
    /// Ajoute l'espace non analysé et l'espace libre du disque quand le dossier affiché
    /// en est la racine.
    pub show_free: bool,
    menu_target: Option<NodeId>,
    /// Parts, centre et rayon au dernier affichage (tests).
    pub(crate) placed: Vec<Placed>,
    pub(crate) center: Pos2,
    pub(crate) radius: f32,
}

impl Default for ChartView {
    fn default() -> ChartView {
        ChartView {
            show_free: true,
            menu_target: None,
            placed: Vec::new(),
            center: Pos2::ZERO,
            radius: 0.0,
        }
    }
}

impl ChartView {
    /// Affiche le diagramme de `folder`. `disk` : espace du disque si `folder` est la
    /// racine d'un disque entier (sinon `None`).
    #[allow(clippy::too_many_arguments)]
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        tree: &Tree,
        opts: DisplayOptions,
        folder: NodeId,
        disk: Option<DiskShare>,
        busy: bool,
        actions: &mut Vec<ViewAction>,
        events: &mut Vec<ChartEvent>,
    ) {
        let can_show_free = disk.is_some();
        let disk = disk.filter(|_| self.show_free);
        // Tout le disque : tailles allouées, seules comparables à l'espace du disque (les
        // parts font alors exactement sa capacité).
        let opts = if disk.is_some() {
            DisplayOptions {
                basis: SizeKind::Allocated,
                ..opts
            }
        } else {
            opts
        };
        self.header(ui, tree, opts, folder, can_show_free, events);
        ui.add_space(4.0);

        let slices = breakdown(tree, folder, opts.basis, disk);
        let total: u64 = slices.iter().map(|s| s.size).sum();
        let (area, response) = ui.allocate_exact_size(ui.available_size(), Sense::click());
        self.placed.clear();
        if total == 0 {
            ui.painter().text(
                area.center(),
                Align2::CENTER_CENTER,
                text::GUI_CHART_EMPTY,
                FontId::proportional(14.0),
                ui.visuals().weak_text_color(),
            );
            return;
        }
        let mut start = 0.0;
        for slice in slices {
            let sweep = (slice.size as f64 / total as f64) as f32 * TAU;
            self.placed.push(Placed {
                slice,
                start,
                sweep,
            });
            start += sweep;
        }

        let labels: Vec<[String; 2]> = self
            .placed
            .iter()
            .map(|p| label_lines(tree, p.slice, total, opts))
            .collect();
        let font = FontId::proportional(13.0);
        let label_width = labels
            .iter()
            .flatten()
            .map(|line| {
                ui.painter()
                    .layout_no_wrap(line.clone(), font.clone(), Color32::WHITE)
                    .size()
                    .x
            })
            .fold(0.0, f32::max);
        let side_room = label_width + LABEL_GAP + 12.0;
        let labelled_radius = ((area.width() - 2.0 * side_room) / 2.0)
            .min(area.height() / 2.0 - 30.0)
            .min(260.0);
        let with_labels = labelled_radius >= MIN_LABELLED_RADIUS;
        let row = ui.fonts_mut(|f| f.row_height(&font)) + 5.0;
        let legend_height = labels.len() as f32 * row + 12.0;
        if with_labels {
            self.radius = labelled_radius;
            self.center = area.center();
        } else {
            // Trop étroit pour les étiquettes extérieures : cercle en haut, légende dessous.
            let margin = HOVER_GROW + 4.0;
            self.radius = (area.width() / 2.0 - margin)
                .min((area.height() - legend_height) / 2.0 - margin)
                .clamp(10.0, 220.0);
            self.center = Pos2::new(area.center().x, area.top() + margin + self.radius);
        }
        let radius = self.radius;

        let hovered = response
            .hover_pos()
            .and_then(|pos| self.slice_at(pos))
            .map(|i| (i, self.placed[i]));
        let painter = ui.painter_at(area);
        let background = ui.visuals().panel_fill;
        let dark = ui.visuals().dark_mode;
        for (i, placed) in self.placed.iter().enumerate() {
            let grow = if hovered.is_some_and(|(h, _)| h == i) {
                HOVER_GROW
            } else {
                0.0
            };
            let color = slice_color(placed.slice.kind, i, dark);
            draw_slice(&painter, self.center, radius + grow, placed, color);
        }
        // Séparateurs entre parts et bord adouci (le maillage n'est pas anticrénelé).
        if self.placed.len() > 1 {
            for placed in &self.placed {
                let edge = point(self.center, radius + HOVER_GROW, placed.start);
                painter.line_segment([self.center, edge], Stroke::new(1.5, background));
            }
        }
        painter.circle_stroke(self.center, radius, Stroke::new(1.0, background));

        if with_labels {
            self.draw_labels(ui, &painter, &labels, &font);
        } else {
            let top = self.center.y + radius + HOVER_GROW + 12.0;
            self.draw_legend(ui, &painter, &labels, &font, area.left() + 8.0, top, row);
        }
        self.interactions(tree, &response, hovered, total, opts, busy, actions, events);
    }

    fn header(
        &mut self,
        ui: &mut egui::Ui,
        tree: &Tree,
        opts: DisplayOptions,
        folder: NodeId,
        can_show_free: bool,
        events: &mut Vec<ChartEvent>,
    ) {
        ui.horizontal(|ui| {
            if let Some(parent) = tree.get(folder).parent()
                && ui
                    .small_button(text::GUI_CHART_PARENT)
                    .on_hover_text(text::GUI_CHART_PARENT_HINT)
                    .clicked()
            {
                events.push(ChartEvent::Select(parent));
            }
            ui.label(egui::RichText::new(tree.path(folder).to_string_lossy()).strong());
            let basis = match opts.basis {
                SizeKind::Logical => text::GUI_CHART_LOGICAL,
                SizeKind::Allocated => text::GUI_CHART_ALLOCATED,
            };
            ui.label(egui::RichText::new(basis).weak());
            if can_show_free {
                ui.checkbox(&mut self.show_free, text::GUI_CHART_SHOW_FREE);
            }
        });
    }

    /// Indice de la part sous `pos` (part agrandie au survol comprise).
    pub(crate) fn slice_at(&self, pos: Pos2) -> Option<usize> {
        let d = pos - self.center;
        if d.length() > self.radius + HOVER_GROW {
            return None;
        }
        let angle = (d.y.atan2(d.x) + FRAC_PI_2).rem_euclid(TAU);
        self.placed
            .iter()
            .position(|p| angle >= p.start && angle < p.start + p.sweep)
    }

    /// Point visé pour cliquer au milieu de la part `i` (tests).
    #[cfg(test)]
    pub(crate) fn slice_point(&self, i: usize) -> Pos2 {
        let p = self.placed[i];
        point(self.center, self.radius * 0.6, p.start + p.sweep / 2.0)
    }

    /// Étiquettes de part et d'autre du cercle, reliées par un trait coudé ; les
    /// étiquettes d'un même côté sont espacées pour ne pas se chevaucher.
    fn draw_labels(
        &self,
        ui: &egui::Ui,
        painter: &egui::Painter,
        labels: &[[String; 2]],
        font: &FontId,
    ) {
        let line_height = ui.fonts_mut(|f| f.row_height(font));
        let block = 2.0 * line_height + 4.0;
        let top = self.center.y - self.radius - 24.0;
        let bottom = self.center.y + self.radius + 24.0;
        let text_color = ui.visuals().text_color();
        let weak = ui.visuals().weak_text_color();
        let line_color = ui.visuals().widgets.noninteractive.fg_stroke.color;

        for right in [true, false] {
            // (indice, angle du milieu, ordonnée voulue)
            let mut side: Vec<(usize, f32, f32)> = self
                .placed
                .iter()
                .enumerate()
                .map(|(i, p)| (i, p.start + p.sweep / 2.0))
                .filter(|&(_, mid)| (mid < std::f32::consts::PI) == right)
                .map(|(i, mid)| {
                    let anchor = point(self.center, self.radius + LABEL_GAP / 2.0, mid);
                    (i, mid, anchor.y)
                })
                .collect();
            side.sort_by(|a, b| a.2.total_cmp(&b.2));
            spread(&mut side, block, top + block / 2.0, bottom - block / 2.0);

            let x = if right {
                self.center.x + self.radius + LABEL_GAP
            } else {
                self.center.x - self.radius - LABEL_GAP
            };
            let align = if right {
                Align2::LEFT_CENTER
            } else {
                Align2::RIGHT_CENTER
            };
            for (i, mid, y) in side {
                let edge = point(self.center, self.radius, mid);
                let elbow = point(self.center, self.radius + 10.0, mid);
                let end = Pos2::new(if right { x - 4.0 } else { x + 4.0 }, y);
                painter.line_segment([edge, elbow], Stroke::new(1.0, line_color));
                painter.line_segment([elbow, end], Stroke::new(1.0, line_color));
                let [name, value] = &labels[i];
                let name_pos = Pos2::new(x, y - line_height / 2.0);
                let value_pos = Pos2::new(x, y + line_height / 2.0);
                painter.text(name_pos, align, name, font.clone(), text_color);
                painter.text(value_pos, align, value, font.clone(), weak);
            }
        }
    }

    /// Légende sous le cercle : pastille de couleur, nom, taille et pourcentage.
    #[allow(clippy::too_many_arguments)]
    fn draw_legend(
        &self,
        ui: &egui::Ui,
        painter: &egui::Painter,
        labels: &[[String; 2]],
        font: &FontId,
        left: f32,
        top: f32,
        row: f32,
    ) {
        let dark = ui.visuals().dark_mode;
        let text_color = ui.visuals().text_color();
        let weak = ui.visuals().weak_text_color();
        for (i, (placed, [name, value])) in self.placed.iter().zip(labels).enumerate() {
            let y = top + i as f32 * row + row / 2.0;
            let swatch = egui::Rect::from_center_size(Pos2::new(left + 6.0, y), Vec2::splat(11.0));
            painter.rect_filled(swatch, 2.0, slice_color(placed.slice.kind, i, dark));
            let name_rect = painter.text(
                Pos2::new(left + 18.0, y),
                Align2::LEFT_CENTER,
                name,
                font.clone(),
                text_color,
            );
            painter.text(
                Pos2::new(name_rect.right() + 8.0, y),
                Align2::LEFT_CENTER,
                value,
                font.clone(),
                weak,
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn interactions(
        &mut self,
        tree: &Tree,
        response: &egui::Response,
        hovered: Option<(usize, Placed)>,
        total: u64,
        opts: DisplayOptions,
        busy: bool,
        actions: &mut Vec<ViewAction>,
        events: &mut Vec<ChartEvent>,
    ) {
        if let Some((_, placed)) = hovered {
            let slice = placed.slice;
            if let SliceKind::Node(id) = slice.kind {
                if response.clicked() {
                    events.push(ChartEvent::Select(id));
                }
                if response.secondary_clicked() {
                    self.menu_target = Some(id);
                }
            } else if response.secondary_clicked() {
                self.menu_target = None;
            }
            response.clone().on_hover_ui_at_pointer(|ui| {
                let [name, value] = label_lines(tree, slice, total, opts);
                ui.label(egui::RichText::new(name).strong());
                if let SliceKind::Node(id) = slice.kind {
                    ui.label(egui::RichText::new(tree.path(id).to_string_lossy()).weak());
                    ui.label(egui::RichText::new(text::GUI_CHART_HINT).small().weak());
                }
                if slice.kind == SliceKind::Unscanned {
                    ui.label(egui::RichText::new(text::GUI_CHART_UNSCANNED_HINT).weak());
                }
                ui.label(value);
            });
        }
        let target = self.menu_target;
        response.context_menu(|ui| {
            let Some(id) = target else {
                ui.close();
                return;
            };
            context_menu(ui, id, true, false, busy, actions);
        });
    }
}

/// Répartit les ordonnées voulues (triées) pour garder un écart `gap` entre étiquettes,
/// dans `[min, max]` autant que possible.
fn spread(items: &mut [(usize, f32, f32)], gap: f32, min: f32, max: f32) {
    let mut previous = f32::NEG_INFINITY;
    for item in items.iter_mut() {
        item.2 = item.2.max(min).max(previous + gap);
        previous = item.2;
    }
    let mut next = f32::INFINITY;
    for item in items.iter_mut().rev() {
        item.2 = item.2.min(max).min(next - gap);
        next = item.2;
    }
}

/// Nom et « taille · pourcentage » d'une part.
fn label_lines(tree: &Tree, slice: Slice, total: u64, opts: DisplayOptions) -> [String; 2] {
    let name = match slice.kind {
        SliceKind::Node(id) => tree.get(id).name().to_string_lossy().into_owned(),
        SliceKind::Files { count } => {
            format!("[{} {}]", format::count(count), text::GUI_CHART_FILES)
        }
        SliceKind::Others { count } => {
            format!(
                "{} ({} {})",
                text::GUI_CHART_OTHERS,
                format::count(count),
                text::GUI_CHART_ITEMS
            )
        }
        SliceKind::Unscanned => text::GUI_CHART_UNSCANNED.to_string(),
        SliceKind::Free => text::GUI_CHART_FREE.to_string(),
    };
    let value = format!(
        "{} · {}",
        format_size(slice.size, opts.units),
        format_percent(slice.size, total)
    );
    [name, value]
}

fn slice_color(kind: SliceKind, index: usize, dark: bool) -> Color32 {
    match kind {
        SliceKind::Free if dark => Color32::from_gray(0x4a),
        SliceKind::Free => Color32::from_gray(0xd6),
        SliceKind::Others { .. } => Color32::from_gray(0x8c),
        SliceKind::Unscanned => Color32::from_rgb(0x6b, 0x72, 0x8e),
        SliceKind::Files { .. } => Color32::from_rgb(0xe8, 0xc9, 0x7a),
        SliceKind::Node(_) => PALETTE[index % PALETTE.len()],
    }
}

/// Point du cercle de centre `center` et rayon `radius`, à `angle` radians depuis midi
/// dans le sens horaire (axe y vers le bas).
fn point(center: Pos2, radius: f32, angle: f32) -> Pos2 {
    let a = angle - FRAC_PI_2;
    center + Vec2::new(a.cos(), a.sin()) * radius
}

/// Part pleine en éventail de triangles (une part de plus d'un demi-cercle n'est pas
/// convexe : pas de polygone convexe ici).
fn draw_slice(painter: &egui::Painter, center: Pos2, radius: f32, placed: &Placed, color: Color32) {
    if placed.sweep <= 0.0 {
        return;
    }
    let steps = ((placed.sweep / 0.03).ceil() as u32).max(2);
    let mut mesh = Mesh::default();
    mesh.colored_vertex(center, color);
    for k in 0..=steps {
        let angle = placed.start + placed.sweep * k as f32 / steps as f32;
        mesh.colored_vertex(point(center, radius, angle), color);
    }
    for k in 1..=steps {
        mesh.add_triangle(0, k, k + 1);
    }
    painter.add(egui::Shape::mesh(mesh));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_are_spread_apart_within_bounds() {
        let mut items = vec![(0, 0.0, 100.0), (1, 0.0, 101.0), (2, 0.0, 102.0)];
        spread(&mut items, 30.0, 0.0, 1000.0);
        let ys: Vec<f32> = items.iter().map(|i| i.2).collect();
        assert_eq!(ys, vec![100.0, 130.0, 160.0]);

        // Trop près du bas : tout remonte.
        let mut items = vec![(0, 0.0, 190.0), (1, 0.0, 195.0)];
        spread(&mut items, 30.0, 0.0, 200.0);
        let ys: Vec<f32> = items.iter().map(|i| i.2).collect();
        assert_eq!(ys, vec![170.0, 200.0]);
    }

    #[test]
    fn angles_start_at_noon_clockwise() {
        let c = Pos2::new(100.0, 100.0);
        let top = point(c, 10.0, 0.0);
        let right = point(c, 10.0, FRAC_PI_2);
        assert!((top - Pos2::new(100.0, 90.0)).length() < 1e-4);
        assert!((right - Pos2::new(110.0, 100.0)).length() < 1e-4);
    }
}
