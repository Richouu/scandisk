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

use crate::format;
use crate::icons::{self, Icon};
use crate::style;
use crate::view::{
    DisplayOptions, MenuState, ViewAction, context_menu, nothing_detail, paint_empty,
};
use crate::widgets::{elide, elided_label};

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
const HOLE: f32 = 0.62;
/// Rayon extérieur de l'anneau : bornes, et écart avec la légende.
const MIN_RADIUS: f32 = 30.0;
const MAX_RADIUS: f32 = 150.0;
const LEGEND_GAP: f32 = 12.0;
/// Part minimale de la hauteur laissée à l'anneau quand la légende est longue.
const MIN_RING_SHARE: f32 = 0.45;
/// Part de la couleur de fond mêlée à l'accent pour la plus petite part d'un dossier.
const LIGHTEST: f32 = 0.7;
/// Agrandissement de la part survolée.
const HOVER_GROW: f32 = 6.0;
/// Largeur minimale du chemin dans l'en-tête avant de passer à deux lignes.
const PATH_MIN_WIDTH: f32 = 90.0;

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
        self.header(ui, tree, opts, folder, can_show_free, events);
        ui.add_space(4.0);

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

        let labels: Vec<[String; 2]> = self
            .placed
            .iter()
            .map(|p| label_lines(tree, p, total, opts))
            .collect();
        // Anneau en haut, légende cliquable dessous (une ligne par part).
        let font = FontId::proportional(style::BODY_SIZE);
        self.legend_row = ui.fonts_mut(|f| f.row_height(&font)) + 9.0;
        // L'anneau garde au moins MIN_RING_SHARE de la hauteur ; la légende prend le reste,
        // quitte à ne montrer que les plus grosses parts (les autres restent dans l'anneau).
        let legend_height = (labels.len() as f32 * self.legend_row)
            .min(area.height() * (1.0 - MIN_RING_SHARE) - LEGEND_GAP)
            .max(0.0);
        let margin = HOVER_GROW + 6.0;
        self.radius = (area.width() / 2.0 - margin)
            .min((area.height() - legend_height - LEGEND_GAP) / 2.0 - margin)
            .clamp(MIN_RADIUS, MAX_RADIUS);
        self.center = Pos2::new(area.center().x, area.top() + margin + self.radius);
        // Légende : seulement des lignes entières.
        let legend_top = self.center.y + self.radius + margin + LEGEND_GAP / 2.0;
        let rows = ((area.bottom() - legend_top) / self.legend_row)
            .floor()
            .max(0.0);
        self.legend = egui::Rect::from_min_max(
            Pos2::new(area.left() + 4.0, legend_top),
            Pos2::new(area.right() - 4.0, legend_top + rows * self.legend_row),
        );
        let radius = self.radius;

        let hovered = response
            .hover_pos()
            .and_then(|pos| self.item_at(pos))
            .map(|i| (i, self.placed[i]));
        let painter = ui.painter_at(area);
        let visuals = ui.visuals();
        let background = visuals.panel_fill;
        let colors = slice_colors(&self.placed, visuals.dark_mode);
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
                painter.line_segment([inner, outer], Stroke::new(1.5, background));
            }
        }
        painter.circle_stroke(self.center, radius, Stroke::new(1.0, background));
        painter.circle_stroke(self.center, radius * HOLE, Stroke::new(1.0, background));

        // Au centre : la taille totale et le dossier.
        if radius * HOLE > 36.0 {
            painter.text(
                self.center - Vec2::new(0.0, 8.0),
                Align2::CENTER_CENTER,
                format_size(total, opts.units),
                FontId::proportional(style::KEY_SIZE),
                visuals.strong_text_color(),
            );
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
        can_show_free: bool,
        events: &mut Vec<ChartEvent>,
    ) {
        let second_line = ui.horizontal(|ui| {
            if let Some(parent) = tree.get(folder).parent()
                && icons::icon_button(ui, Icon::Up, text::GUI_CHART_PARENT_HINT.get()).clicked()
            {
                events.push(ChartEvent::Select(parent));
            }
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
            ui.add_space(6.0);
            let basis = match opts.basis {
                SizeKind::Logical => text::GUI_CHART_LOGICAL.get(),
                SizeKind::Allocated => text::GUI_CHART_ALLOCATED.get(),
            };
            // Chemin coupé s'il est trop long : la taille de référence et la case de
            // l'espace libre restent visibles, et le panneau garde sa largeur.
            let width_of = |ui: &egui::Ui, label: &str| {
                ui.painter()
                    .layout_no_wrap(
                        label.to_string(),
                        egui::FontId::proportional(style::BODY_SIZE),
                        egui::Color32::WHITE,
                    )
                    .size()
                    .x
            };
            let spacing = ui.spacing().item_spacing.x;
            let mut reserved = width_of(ui, basis) + spacing;
            if can_show_free {
                reserved += width_of(ui, text::GUI_CHART_SHOW_FREE.get())
                    + ui.spacing().icon_width
                    + ui.spacing().icon_spacing
                    + spacing;
            }
            // Panneau étroit : le chemin, la taille de référence et la case passent sur une
            // seconde ligne plutôt que de déborder.
            if ui.available_width() - reserved < PATH_MIN_WIDTH {
                return Some((basis, reserved));
            }
            folder_path(ui, tree, folder, reserved);
            self.basis_and_free_toggle(ui, basis, can_show_free);
            None
        });
        let Some((basis, reserved)) = second_line.inner else {
            return;
        };
        if ui.available_width() - reserved < PATH_MIN_WIDTH {
            folder_path(ui, tree, folder, 0.0);
            ui.horizontal(|ui| self.basis_and_free_toggle(ui, basis, can_show_free));
        } else {
            ui.horizontal(|ui| {
                folder_path(ui, tree, folder, reserved);
                self.basis_and_free_toggle(ui, basis, can_show_free);
            });
        }
    }

    /// Taille de référence et case « Tout le lecteur » de l'en-tête.
    fn basis_and_free_toggle(&mut self, ui: &mut egui::Ui, basis: &str, can_show_free: bool) {
        ui.label(egui::RichText::new(basis).weak());
        self.free_toggle = can_show_free.then(|| {
            ui.checkbox(&mut self.show_free, text::GUI_CHART_SHOW_FREE.get())
                .rect
        });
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
                painter.rect_filled(row, 4.0, visuals.widgets.hovered.weak_bg_fill);
            }
            let y = row.center().y;
            let swatch =
                egui::Rect::from_center_size(Pos2::new(row.left() + 12.0, y), Vec2::splat(10.0));
            painter.rect_filled(swatch, 2.0, colors[i]);
            let value_rect = painter.text(
                Pos2::new(row.right() - 8.0, y),
                Align2::RIGHT_CENTER,
                value,
                font.clone(),
                visuals.weak_text_color(),
            );
            painter
                .with_clip_rect(egui::Rect::from_min_max(
                    row.min,
                    Pos2::new(value_rect.left() - 8.0, row.bottom()),
                ))
                .text(
                    Pos2::new(row.left() + 24.0, y),
                    Align2::LEFT_CENTER,
                    elide(
                        &painter,
                        name,
                        font,
                        value_rect.left() - 10.0 - row.left() - 24.0,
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
fn slice_colors(placed: &[Placed], dark: bool) -> Vec<Color32> {
    // Vers le blanc en thème clair ; vers un gris moyen en sombre, pour que les petites
    // parts ne se fondent pas dans le fond.
    let lightest = if dark {
        Color32::from_gray(0x5a)
    } else {
        Color32::WHITE
    };
    let shaded = placed
        .iter()
        .filter(|p| {
            matches!(
                p.item,
                Item::Folder(SliceKind::Node(_) | SliceKind::Files { .. })
            )
        })
        .count();
    let mut rank = 0;
    placed
        .iter()
        .map(|p| match p.item {
            Item::Folder(SliceKind::Node(_) | SliceKind::Files { .. }) => {
                let t = LIGHTEST * rank as f32 / shaded.saturating_sub(1).max(1) as f32;
                rank += 1;
                style::ACCENT.lerp_to_gamma(lightest, t)
            }
            Item::Folder(SliceKind::Free) if dark => Color32::from_gray(0x3a),
            Item::Folder(SliceKind::Free) => Color32::from_gray(0xe4),
            Item::Folder(SliceKind::Others { .. }) | Item::OtherTypes { .. } => {
                Color32::from_gray(0x9a)
            }
            Item::Folder(SliceKind::Unscanned) => Color32::from_rgb(0x6b, 0x70, 0x7a),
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

/// Chemin du dossier détaillé, coupé au milieu pour laisser `reserved` points à sa droite.
fn folder_path(ui: &mut egui::Ui, tree: &Tree, folder: NodeId, reserved: f32) {
    let path = tree.path(folder);
    let color = ui.visuals().strong_text_color();
    let width = ui.available_width() - reserved;
    elided_label(ui, &path.to_string_lossy(), color, width);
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
        let colors = slice_colors(&placed, false);
        assert_eq!(colors[0], style::ACCENT);
        let lightness = |c: Color32| u32::from(c.r()) + u32::from(c.g()) + u32::from(c.b());
        assert!(lightness(colors[0]) < lightness(colors[1]));
        assert!(lightness(colors[1]) < lightness(colors[2]));
        assert_eq!(colors[3], Color32::from_gray(0xe4));
    }
}
