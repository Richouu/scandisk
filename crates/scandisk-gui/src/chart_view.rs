//! Anneau « où est stocké quoi » pour le dossier choisi dans l'arborescence, avec la
//! taille totale au centre et une légende cliquable dessous, en deux modes :
//! - **Dossiers** : sous-dossiers, fichiers directs, autres et, pour un disque entier,
//!   l'espace non analysé et l'espace libre. Clic sur la part d'un dossier : il est
//!   sélectionné et détaillé à son tour ; clic droit : actions de l'arborescence.
//! - **Types de fichiers** : place de chaque catégorie (vidéos, images, archives…) dans
//!   tout le dossier. Clic : ouvre l'onglet Types sur ce dossier.
//!
//! Les dossiers sont en nuances de la couleur d'accent, du plus gros au plus petit ;
//! les types gardent leur couleur fixe. Une ligne de la légende se clique comme sa part.

use std::f32::consts::{FRAC_PI_2, TAU};
use std::time::{Duration, Instant};

use eframe::egui::{self, Align2, Color32, FontId, Mesh, Pos2, Sense, Stroke, Vec2};
use scandisk_core::analysis::SizeKind;
use scandisk_core::categories::{Category, type_stats};
use scandisk_core::chart::{DiskShare, MAX_SLICES, MIN_FRACTION, SliceKind, breakdown};
use scandisk_core::units::format_percent;
use scandisk_core::{NodeId, Tree, format_size, text};

use crate::fonts::Weight;
use crate::format;
use crate::icons::{self, Icon};
use crate::palette::Palette;
use crate::style;
use crate::view::{
    DisplayOptions, MenuState, ViewAction, context_menu, nothing_detail, paint_empty,
};
use crate::widgets::{checkbox, elide, elided_label};

/// Pendant un scan, délai minimal entre deux calculs de la répartition par type (elle
/// parcourt tout le dossier).
const LIVE_TYPES_REFRESH: Duration = Duration::from_secs(1);

/// Ce que détaille le diagramme.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ChartMode {
    #[default]
    Folders,
    Types,
}

/// Ce que représente une part.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Item {
    Folder(SliceKind),
    Type(Category),
    /// Petites catégories regroupées.
    OtherTypes {
        count: u64,
    },
}

/// Répartition par type mise en cache : (dossier, taille de référence, calcul, parts).
type TypesCache = (NodeId, SizeKind, Instant, Vec<(Category, u64)>);

/// Rayon du trou de l'anneau, en part du rayon extérieur.
const HOLE: f32 = 0.65;
/// Plus petite taille du total écrit au centre.
const WHOLE_LEAST: u8 = 12;
/// Rayon extérieur de l'anneau : bornes, et écart avec la légende.
const MIN_RADIUS: f32 = 20.0;
const MAX_RADIUS: f32 = 150.0;
const LEGEND_GAP: f32 = 12.0;
/// Part minimale de la hauteur laissée à l'anneau quand la légende est longue.
const MIN_RING_SHARE: f32 = 0.45;
/// Pâleur ajoutée à chaque part, de la plus grosse à la plus petite, et pâleur de la dernière.
const PALER: f32 = 0.14;
const PALEST: f32 = 0.9;
/// Hauteur de la ligne « Tout le lecteur », entre l'anneau et la légende.
const FREE_ROW: f32 = 28.0;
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
    pub item: Item,
    pub size: u64,
    pub start: f32,
    pub sweep: f32,
}

pub struct ChartView {
    pub mode: ChartMode,
    /// Ajoute l'espace non analysé et l'espace libre du disque quand le dossier affiché
    /// en est la racine.
    pub show_free: bool,
    menu_target: Option<NodeId>,
    /// Parts, centre et rayon au dernier affichage (tests).
    pub(crate) placed: Vec<Placed>,
    pub(crate) center: Pos2,
    pub(crate) radius: f32,
    /// Zone de la légende et hauteur d'une de ses lignes.
    pub(crate) legend: egui::Rect,
    /// Case « Tout le lecteur » au dernier affichage (tests).
    pub(crate) free_toggle: Option<egui::Rect>,
    legend_row: f32,
    types_cache: Option<TypesCache>,
    /// L'arbre a changé depuis le dernier calcul par type.
    types_stale: bool,
}

impl Default for ChartView {
    fn default() -> ChartView {
        ChartView {
            mode: ChartMode::Folders,
            types_cache: None,
            types_stale: true,
            show_free: true,
            menu_target: None,
            placed: Vec::new(),
            center: Pos2::ZERO,
            radius: 0.0,
            legend: egui::Rect::NOTHING,
            free_toggle: None,
            legend_row: 20.0,
        }
    }
}

impl ChartView {
    pub fn with_mode(mode: ChartMode) -> ChartView {
        ChartView {
            mode,
            ..ChartView::default()
        }
    }

    /// L'arbre ou la taille de référence ont changé : répartition par type à refaire.
    pub fn invalidate(&mut self) {
        self.types_stale = true;
    }

    /// Parts par type du dossier `folder` (cache, recalcul au plus toutes les secondes
    /// pendant un scan).
    fn type_items(
        &mut self,
        tree: &Tree,
        folder: NodeId,
        basis: SizeKind,
        live: bool,
    ) -> Vec<(Item, u64)> {
        let fresh = self.types_cache.as_ref().is_some_and(|(id, kind, at, _)| {
            *id == folder
                && *kind == basis
                && (!self.types_stale || (live && at.elapsed() < LIVE_TYPES_REFRESH))
        });
        if !fresh {
            let stats = type_stats(tree, folder, basis);
            let sizes = stats
                .categories
                .iter()
                .map(|c| (c.category, c.total.size(basis)))
                .filter(|&(_, size)| size > 0)
                .collect();
            self.types_cache = Some((folder, basis, Instant::now(), sizes));
            self.types_stale = false;
        }
        let sizes = self.types_cache.as_ref().map_or(&[][..], |(_, _, _, s)| s);
        let total: u64 = sizes.iter().map(|(_, s)| s).sum();
        let mut items = Vec::new();
        let (mut rest, mut rest_count) = (0u64, 0u64);
        for &(category, size) in sizes {
            let big = size as f64 / total.max(1) as f64 >= MIN_FRACTION;
            if big && items.len() < MAX_SLICES - 1 {
                items.push((Item::Type(category), size));
            } else {
                rest += size;
                rest_count += 1;
            }
        }
        if rest > 0 {
            items.push((Item::OtherTypes { count: rest_count }, rest));
        }
        items
    }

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
        menu: MenuState,
        actions: &mut Vec<ViewAction>,
        events: &mut Vec<ChartEvent>,
    ) {
        let can_show_free = disk.is_some() && self.mode == ChartMode::Folders;
        let disk = disk.filter(|_| self.show_free);
        // Tout le lecteur : tailles allouées, seules comparables à l'espace du disque (les
        // parts font alors exactement sa capacité).
        let disk = disk.filter(|_| self.mode == ChartMode::Folders);
        let opts = if disk.is_some() {
            DisplayOptions {
                basis: SizeKind::Allocated,
                ..opts
            }
        } else {
            opts
        };
        self.header(ui, tree, opts, folder, events);
        ui.add_space(4.0);
        self.free_toggle = None;

        // Répartition par type : elle parcourt tout le dossier en tenant l'arbre verrouillé,
        // ce qui ralentirait le scan ; elle attend donc la fin de l'analyse.
        if self.mode == ChartMode::Types && menu.busy() {
            self.placed.clear();
            let (area, _) = ui.allocate_exact_size(ui.available_size(), Sense::hover());
            paint_empty(
                ui.painter(),
                area,
                ui.visuals(),
                Icon::Clock,
                text::GUI_EMPTY_SCANNING.get(),
                Some(text::GUI_CHART_TYPES_WAIT.get()),
            );
            return;
        }
        let items: Vec<(Item, u64)> = match self.mode {
            ChartMode::Folders => breakdown(tree, folder, opts.basis, disk)
                .into_iter()
                .map(|s| (Item::Folder(s.kind), s.size))
                .collect(),
            ChartMode::Types => self.type_items(tree, folder, opts.basis, menu.busy()),
        };
        let total: u64 = items.iter().map(|(_, size)| size).sum();
        let (area, response) = ui.allocate_exact_size(ui.available_size(), Sense::click());
        self.placed.clear();
        if total == 0 {
            let (title, detail) = nothing_detail(tree, folder);
            paint_empty(
                ui.painter(),
                area,
                ui.visuals(),
                Icon::FolderOpen,
                title,
                Some(detail),
            );
            if can_show_free {
                self.free_row(ui, area, area.bottom() - FREE_ROW);
            }
            return;
        }
        let mut start = 0.0;
        for (item, size) in items {
            let sweep = (size as f64 / total as f64) as f32 * TAU;
            self.placed.push(Placed {
                item,
                size,
                start,
                sweep,
            });
            start += sweep;
        }

        // Très peu de hauteur (carte des tailles agrandie) : la case passe à gauche de l'anneau.
        let margin = |height: f32| HOVER_GROW + (height / 30.0 - 2.0).clamp(0.0, 6.0);
        let least = 2.0 * (MIN_RADIUS + margin(0.0)) + LEGEND_GAP / 2.0 + FREE_ROW;
        let beside = can_show_free && area.height() < least;
        let free_row = if can_show_free && !beside {
            FREE_ROW
        } else {
            0.0
        };

        let labels: Vec<[String; 2]> = self
            .placed
            .iter()
            .map(|p| label_lines(tree, p, total, opts))
            .collect();
        // Anneau en haut, légende cliquable dessous (une ligne par part).
        let font = FontId::proportional(style::BUTTON_SIZE);
        self.legend_row = (ui.fonts_mut(|f| f.row_height(&font)) + 7.0).max(24.0);
        // L'anneau garde au moins MIN_RING_SHARE de la hauteur ; la légende prend le reste,
        // quitte à ne montrer que les plus grosses parts (les autres restent dans l'anneau).
        let legend_height = (labels.len() as f32 * self.legend_row)
            .min((area.height() - free_row) * (1.0 - MIN_RING_SHARE) - LEGEND_GAP)
            .max(0.0);
        // Une seule ligne de légende ne vaut pas la place qu'elle prend à l'anneau.
        let legend_height = if legend_height < 2.0 * self.legend_row && labels.len() > 1 {
            0.0
        } else {
            legend_height
        };
        // Peu de hauteur : l'anneau garde seulement la place de sa part survolée.
        let margin = margin(area.height() - free_row);
        let gap = if legend_height < self.legend_row {
            0.0
        } else {
            LEGEND_GAP
        };
        self.radius = (area.width() / 2.0 - margin)
            .min((area.height() - free_row - legend_height - gap) / 2.0 - margin)
            .clamp(MIN_RADIUS, MAX_RADIUS);
        self.center = Pos2::new(area.center().x, area.top() + margin + self.radius);
        if beside {
            self.radius = (area.height() / 2.0 - margin).clamp(0.0, MIN_RADIUS);
            self.center.x = area.right() - margin - self.radius;
            self.center.y = area.center().y;
        }
        // Légende : seulement des lignes entières.
        let ring_bottom = self.center.y + self.radius + margin + LEGEND_GAP / 2.0;
        if beside {
            self.free_row(ui, area, area.center().y - FREE_ROW / 2.0);
        } else if can_show_free {
            self.free_row(ui, area, ring_bottom);
        }
        let legend_top = ring_bottom + free_row;
        let rows = ((area.bottom() - legend_top) / self.legend_row)
            .floor()
            .max(0.0);
        self.legend = egui::Rect::from_min_max(
            Pos2::new(area.left(), legend_top),
            Pos2::new(area.right(), legend_top + rows * self.legend_row),
        );
        let radius = self.radius;

        let hovered = response
            .hover_pos()
            .and_then(|pos| self.item_at(pos))
            .map(|i| (i, self.placed[i]));
        let painter = ui.painter_at(area);
        let visuals = ui.visuals();
        let palette = Palette::from(visuals);
        let background = palette.card;
        let colors = slice_colors(&self.placed, palette);
        for (i, placed) in self.placed.iter().enumerate() {
            let grow = if hovered.is_some_and(|(h, _)| h == i) {
                HOVER_GROW
            } else {
                0.0
            };
            draw_slice(
                &painter,
                self.center,
                radius * HOLE,
                radius + grow,
                placed,
                colors[i],
            );
        }
        // Séparateurs entre parts et bords adoucis (le maillage n'est pas anticrénelé).
        if self.placed.len() > 1 {
            for placed in &self.placed {
                let inner = point(self.center, radius * HOLE - 1.0, placed.start);
                let outer = point(self.center, radius + HOVER_GROW, placed.start);
                painter.line_segment([inner, outer], Stroke::new(2.0, background));
            }
        }
        painter.circle_stroke(self.center, radius, Stroke::new(1.0, background));
        painter.circle_stroke(self.center, radius * HOLE, Stroke::new(1.0, background));

        // Au centre : la taille totale, en plus petit si l'anneau est petit, et le dossier.
        let size = format_size(total, opts.units);
        let whole = (WHOLE_LEAST..=style::KEY_SIZE as u8)
            .rev()
            .find_map(|height| {
                let font = Weight::SemiBold.font(height.into());
                let whole = painter.layout_no_wrap(size.clone(), font, visuals.text_color());
                (whole.size().x < radius * HOLE * 1.7).then_some(whole)
            });
        if let Some(whole) = whole {
            let at = self.center - Vec2::new(whole.size().x / 2.0, 6.0 + whole.size().y / 2.0);
            painter.galley(at, whole, visuals.text_color());
            let root = tree.root_path();
            let name = if folder == NodeId::ROOT {
                root.file_name()
                    .unwrap_or(root.as_os_str())
                    .to_string_lossy()
            } else {
                tree.get(folder).name().to_string_lossy()
            };
            painter
                .with_clip_rect(egui::Rect::from_center_size(
                    self.center + Vec2::new(0.0, 14.0),
                    Vec2::new(radius * HOLE * 1.7, 20.0),
                ))
                .text(
                    self.center + Vec2::new(0.0, 14.0),
                    Align2::CENTER_CENTER,
                    elide(
                        &painter,
                        &name,
                        &FontId::proportional(style::SMALL_SIZE),
                        radius * HOLE * 1.7,
                    ),
                    FontId::proportional(style::SMALL_SIZE),
                    visuals.weak_text_color(),
                );
        }
        self.draw_legend(
            ui,
            &painter,
            &labels,
            &colors,
            &font,
            hovered.map(|(i, _)| i),
        );
        self.interactions(
            tree, folder, &response, hovered, total, opts, menu, actions, events,
        );
    }

    fn header(
        &mut self,
        ui: &mut egui::Ui,
        tree: &Tree,
        opts: DisplayOptions,
        folder: NodeId,
        events: &mut Vec<ChartEvent>,
    ) {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            for (mode, icon, label) in [
                (
                    ChartMode::Folders,
                    Icon::Folder,
                    text::GUI_CHART_MODE_FOLDERS.get(),
                ),
                (
                    ChartMode::Types,
                    Icon::Grid,
                    text::GUI_CHART_MODE_TYPES.get(),
                ),
            ] {
                if icons::selectable(ui, self.mode == mode, icon, label).clicked() {
                    self.mode = mode;
                }
            }
        });
        ui.add_space(2.0);
        let line = Vec2::new(ui.available_width(), 24.0);
        let layout = egui::Layout::right_to_left(egui::Align::Center);
        ui.allocate_ui_with_layout(line, layout, |ui| {
            let basis = match opts.basis {
                SizeKind::Logical => text::GUI_CHART_LOGICAL.get(),
                SizeKind::Allocated => text::GUI_CHART_ALLOCATED.get(),
            };
            ui.label(egui::RichText::new(basis).weak());
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                if let Some(parent) = tree.get(folder).parent()
                    && icons::quiet(ui, Icon::Up, text::GUI_CHART_PARENT_HINT.get()).clicked()
                {
                    events.push(ChartEvent::Select(parent));
                }
                let path = tree.path(folder);
                let color = ui.visuals().weak_text_color();
                let width = ui.available_width();
                elided_label(ui, &path.to_string_lossy(), color, width);
            });
        });
    }

    /// Case « Tout le lecteur », sous l'anneau.
    fn free_row(&mut self, ui: &mut egui::Ui, area: egui::Rect, top: f32) {
        let min = Pos2::new(area.left(), top);
        let rect = egui::Rect::from_min_size(min, Vec2::new(area.width(), FREE_ROW));
        let layout = egui::Layout::left_to_right(egui::Align::Center);
        let mut line = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(layout));
        let label = text::GUI_CHART_SHOW_FREE.get();
        self.free_toggle = Some(checkbox(&mut line, &mut self.show_free, label).rect);
    }

    /// Indice de la part sous `pos`, dans l'anneau (part agrandie au survol comprise) ou
    /// dans la légende.
    pub(crate) fn item_at(&self, pos: Pos2) -> Option<usize> {
        if self.legend.contains(pos) {
            let i = ((pos.y - self.legend.top()) / self.legend_row).floor() as usize;
            return (i < self.placed.len()).then_some(i);
        }
        let d = pos - self.center;
        if d.length() > self.radius + HOVER_GROW || d.length() < self.radius * HOLE {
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
        point(
            self.center,
            self.radius * (1.0 + HOLE) / 2.0,
            p.start + p.sweep / 2.0,
        )
    }

    /// Point visé pour cliquer sur la ligne `i` de la légende (tests).
    #[cfg(test)]
    pub(crate) fn legend_point(&self, i: usize) -> Pos2 {
        Pos2::new(
            self.legend.center().x,
            self.legend.top() + (i as f32 + 0.5) * self.legend_row,
        )
    }

    /// Légende sous l'anneau : pastille, nom, et « taille · pourcentage » à droite. Une
    /// ligne se clique comme sa part.
    fn draw_legend(
        &self,
        ui: &egui::Ui,
        painter: &egui::Painter,
        labels: &[[String; 2]],
        colors: &[Color32],
        font: &FontId,
        hovered: Option<usize>,
    ) {
        let visuals = ui.visuals();
        let painter = painter.with_clip_rect(self.legend.intersect(painter.clip_rect()));
        for (i, [name, value]) in labels.iter().enumerate() {
            let row = egui::Rect::from_min_size(
                Pos2::new(
                    self.legend.left(),
                    self.legend.top() + i as f32 * self.legend_row,
                ),
                Vec2::new(self.legend.width(), self.legend_row),
            );
            if hovered == Some(i) {
                let lit = row.expand2(Vec2::new(6.0, 0.0));
                let lit = lit.intersect(ui.clip_rect());
                ui.painter()
                    .rect_filled(lit, 6.0, visuals.widgets.hovered.weak_bg_fill);
            }
            let y = row.center().y;
            let swatch =
                egui::Rect::from_center_size(Pos2::new(row.left() + 5.0, y), Vec2::splat(9.0));
            painter.rect_filled(swatch, 3.0, colors[i]);
            let value_rect = painter.text(
                Pos2::new(row.right(), y),
                Align2::RIGHT_CENTER,
                value,
                FontId::proportional(style::SMALL_SIZE),
                visuals.weak_text_color(),
            );
            painter
                .with_clip_rect(egui::Rect::from_min_max(
                    row.min,
                    Pos2::new(value_rect.left() - 8.0, row.bottom()),
                ))
                .text(
                    Pos2::new(row.left() + 17.0, y),
                    Align2::LEFT_CENTER,
                    elide(
                        &painter,
                        name,
                        font,
                        value_rect.left() - 10.0 - row.left() - 17.0,
                    ),
                    font.clone(),
                    visuals.text_color(),
                );
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn interactions(
        &mut self,
        tree: &Tree,
        folder: NodeId,
        response: &egui::Response,
        hovered: Option<(usize, Placed)>,
        total: u64,
        opts: DisplayOptions,
        menu: MenuState,
        actions: &mut Vec<ViewAction>,
        events: &mut Vec<ChartEvent>,
    ) {
        if let Some((_, placed)) = hovered {
            match placed.item {
                Item::Folder(SliceKind::Node(id)) => {
                    if response.clicked() {
                        events.push(ChartEvent::Select(id));
                    }
                    if response.secondary_clicked() {
                        self.menu_target = Some(id);
                    }
                }
                Item::Type(_) | Item::OtherTypes { .. } if response.clicked() && !menu.busy() => {
                    actions.push(ViewAction::TypesOf(folder));
                }
                _ if response.secondary_clicked() => self.menu_target = None,
                _ => {}
            }
            response.clone().on_hover_ui_at_pointer(|ui| {
                let [name, value] = label_lines(tree, &placed, total, opts);
                ui.label(egui::RichText::new(name).strong());
                match placed.item {
                    Item::Folder(SliceKind::Node(id)) => {
                        ui.label(egui::RichText::new(tree.path(id).to_string_lossy()).weak());
                        ui.label(
                            egui::RichText::new(text::GUI_CHART_HINT.get())
                                .small()
                                .weak(),
                        );
                    }
                    Item::Folder(SliceKind::Unscanned) => {
                        ui.label(egui::RichText::new(text::GUI_CHART_UNSCANNED_HINT.get()).weak());
                    }
                    Item::Type(_) | Item::OtherTypes { .. } => {
                        ui.label(
                            egui::RichText::new(text::GUI_CHART_TYPE_HINT.get())
                                .small()
                                .weak(),
                        );
                    }
                    _ => {}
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
            context_menu(ui, id, true, false, tree, menu, actions);
        });
    }
}

/// Nom et « taille · pourcentage » d'une part.
fn label_lines(tree: &Tree, placed: &Placed, total: u64, opts: DisplayOptions) -> [String; 2] {
    let name = match placed.item {
        Item::Folder(SliceKind::Node(id)) => tree.get(id).name().to_string_lossy().into_owned(),
        Item::Folder(SliceKind::Files { count }) => {
            format!(
                "[{} {}]",
                format::count(count),
                text::plural(count, &text::FILE_ONE, &text::GUI_CHART_FILES)
            )
        }
        Item::Folder(SliceKind::Others { count }) => format!(
            "{} ({} {})",
            text::GUI_CHART_OTHERS.get(),
            format::count(count),
            text::plural(count, &text::ITEM_ONE, &text::GUI_CHART_ITEMS)
        ),
        Item::Folder(SliceKind::Unscanned) => text::GUI_CHART_UNSCANNED.get().to_string(),
        Item::Folder(SliceKind::Free) => text::GUI_CHART_FREE.get().to_string(),
        Item::Type(category) => category.label().to_string(),
        Item::OtherTypes { count } => format!(
            "{} ({} {})",
            text::GUI_CHART_OTHER_TYPES.get(),
            format::count(count),
            text::plural(count, &text::TYPE_ONE, &text::GUI_CHART_TYPES_WORD)
        ),
    };
    let value = format!(
        "{} · {}",
        format_size(placed.size, opts.units),
        format_percent(placed.size, total)
    );
    [name, value]
}

/// Couleur de chaque part : nuances de l'accent pour les dossiers et les fichiers (de la
/// plus foncée pour la plus grosse à la plus claire), gris pour « Autres », l'espace non
/// analysé et l'espace libre, couleur fixe pour un type de fichiers.
fn slice_colors(placed: &[Placed], palette: &Palette) -> Vec<Color32> {
    let shaded = placed
        .iter()
        .filter(|p| {
            matches!(
                p.item,
                Item::Folder(SliceKind::Node(_) | SliceKind::Files { .. })
            )
        })
        .count();
    let step = PALER.min(PALEST / shaded.saturating_sub(1).max(1) as f32);
    let mut rank = 0;
    placed
        .iter()
        .map(|p| match p.item {
            Item::Folder(SliceKind::Node(_) | SliceKind::Files { .. }) => {
                let t = step * rank as f32;
                rank += 1;
                palette.chart.lerp_to_gamma(palette.accent_soft, t)
            }
            Item::Folder(SliceKind::Free) => palette.neutral_soft,
            Item::Folder(SliceKind::Others { .. }) | Item::OtherTypes { .. } => palette.others,
            Item::Folder(SliceKind::Unscanned) => palette.neutral,
            Item::Type(category) => style::category_color(category),
        })
        .collect()
}

/// Point du cercle de centre `center` et rayon `radius`, à `angle` radians depuis midi
/// dans le sens horaire (axe y vers le bas).
fn point(center: Pos2, radius: f32, angle: f32) -> Pos2 {
    let a = angle - FRAC_PI_2;
    center + Vec2::new(a.cos(), a.sin()) * radius
}

/// Part d'anneau entre les rayons `inner` et `outer`, en bande de triangles (une part
/// de plus d'un demi-cercle n'est pas convexe : pas de polygone convexe ici).
fn draw_slice(
    painter: &egui::Painter,
    center: Pos2,
    inner: f32,
    outer: f32,
    placed: &Placed,
    color: Color32,
) {
    if placed.sweep <= 0.0 {
        return;
    }
    let steps = ((placed.sweep / 0.03).ceil() as u32).max(2);
    let mut mesh = Mesh::default();
    for k in 0..=steps {
        let angle = placed.start + placed.sweep * k as f32 / steps as f32;
        mesh.colored_vertex(point(center, inner, angle), color);
        mesh.colored_vertex(point(center, outer, angle), color);
    }
    for k in 0..steps {
        let i = 2 * k;
        mesh.add_triangle(i, i + 1, i + 2);
        mesh.add_triangle(i + 1, i + 3, i + 2);
    }
    painter.add(egui::Shape::mesh(mesh));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn angles_start_at_noon_clockwise() {
        let c = Pos2::new(100.0, 100.0);
        let top = point(c, 10.0, 0.0);
        let right = point(c, 10.0, FRAC_PI_2);
        assert!((top - Pos2::new(100.0, 90.0)).length() < 1e-4);
        assert!((right - Pos2::new(110.0, 100.0)).length() < 1e-4);
    }

    /// Dossiers en nuances de l'accent, de la plus foncée (la plus grosse part) à la plus
    /// claire ; l'espace libre reste gris.
    #[test]
    fn folder_slices_are_shades_of_the_accent() {
        let part = |kind| Placed {
            item: Item::Folder(kind),
            size: 1,
            start: 0.0,
            sweep: 0.0,
        };
        let placed = [
            part(SliceKind::Node(NodeId::ROOT)),
            part(SliceKind::Node(NodeId::ROOT)),
            part(SliceKind::Files { count: 2 }),
            part(SliceKind::Free),
        ];
        let palette = &crate::palette::LIGHT;
        let colors = slice_colors(&placed, palette);
        assert_eq!(colors[0], palette.accent);
        let lightness = |c: Color32| u32::from(c.r()) + u32::from(c.g()) + u32::from(c.b());
        assert!(lightness(colors[0]) < lightness(colors[1]));
        assert!(lightness(colors[1]) < lightness(colors[2]));
        assert_eq!(colors[3], palette.neutral_soft);
    }
}
