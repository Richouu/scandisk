//! Carte des tailles (treemap) : chaque fichier est un rectangle d'aire proportionnelle
//! à sa taille, coloré selon son type ; les dossiers sont des cadres titrés qui
//! contiennent leurs enfants.
//!
//! La disposition est mise en cache tant que la zone, la racine affichée et l'arbre ne
//! changent pas ; les rectangles de moins de 2 px ne sont ni calculés ni dessinés.
//! Pendant un redimensionnement (fenêtre, séparateur), la disposition précédente est
//! étirée à la nouvelle zone et recalculée seulement quand la zone ne bouge plus.
//! Pendant un scan, la carte attend la fin de l'analyse (voir `show`).
//!
//! Les rectangles de 40 points de côté ou moins, de loin les plus nombreux, sont dessinés
//! sans arrondi ni lissage, ensemble dans un seul maillage (deux à quatre triangles
//! chacun) ; les textes viennent après tous les rectangles. Avec un rendu logiciel
//! (session Bureau à distance, machine virtuelle, pas de carte graphique), le coût de
//! chaque image suit le nombre de triangles.

use std::collections::VecDeque;

use eframe::egui::emath::GuiRounding;
use eframe::egui::{
    self, Align2, Color32, FontId, Mesh, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Vec2,
};
use scandisk_core::analysis::SizeKind;
use scandisk_core::categories::{Category, Classifier};
use scandisk_core::treemap::{TileRect, squarify};
use scandisk_core::units::format_percent;
use scandisk_core::{NodeId, Tree, format_size, text};

use crate::fonts::{Weight, Weighted};
use crate::icons::{self, Icon};
use crate::palette::Palette;
use crate::style;
use crate::view::{
    DisplayOptions, MenuState, ViewAction, context_menu, nothing_detail, paint_empty,
};
use crate::widgets::{elide, elide_or_nothing, whole_on_hover};

/// Place gardée par un nom du fil d'Ariane, même coupé.
const CRUMB_MIN: f32 = 24.0;
/// Côté minimal d'un rectangle dessiné, en points.
const MIN_TILE: f32 = 2.0;
/// Nombre maximal de rectangles : borne le coût d'un affichage, même sur des millions
/// de fichiers.
const MAX_TILES: usize = 60_000;
/// Hauteur du bandeau de titre d'un dossier, dimensions à partir desquelles on
/// l'affiche, et profondeur maximale titrée (au-delà, les titres mangeraient la place
/// des fichiers sans aider à lire).
const HEADER: f32 = 16.0;
const HEADER_MIN: Vec2 = Vec2::new(80.0, 48.0);
const HEADER_MAX_DEPTH: u16 = 2;
/// Marge intérieure d'un dossier (réduite dans les niveaux profonds).
const PAD: f32 = 2.0;
const DEEP_PAD: f32 = 1.0;
/// Types repris dans la légende au-dessus de la carte.
const LEGEND_TYPES: usize = 7;
/// Arrondi des rectangles assez grands pour qu'il se voie.
const ROUND: f32 = 3.0;
/// Côté jusqu'auquel un rectangle est petit : sans arrondi ni lissage (son texte éventuel
/// reste dessiné normalement).
const SMALL_TILE: f32 = 40.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TileKind {
    Dir,
    File(Category),
}

#[derive(Debug, Clone, Copy)]
struct Tile {
    id: NodeId,
    rect: Rect,
    depth: u16,
    kind: TileKind,
    /// Bandeau de titre affiché (dossiers assez grands).
    header: bool,
}

/// Demande issue de la carte, traitée par l'application.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TreemapEvent {
    /// Sélectionner l'élément (et le montrer dans l'arborescence).
    Select(NodeId),
    /// Afficher ce dossier en plein dans la carte.
    Zoom(NodeId),
}

/// Clé de validité du cache de disposition.
type LayoutKey = (NodeId, [i32; 4], SizeKind);

/// Temps sans changement de taille de la zone avant de recalculer la disposition, en
/// secondes : pendant un redimensionnement, la carte suit la souris sans recalcul.
const SETTLE: f64 = 0.15;

/// État de la carte.
pub struct TreemapView {
    /// Dossier affiché en plein dans la carte.
    pub root: NodeId,
    tiles: Vec<Tile>,
    key: Option<LayoutKey>,
    /// Zone où sont placés les rectangles : celle de la disposition, ou la zone étirée
    /// pendant un redimensionnement.
    shown_area: Rect,
    /// Dernier changement de taille de la zone (temps d'egui, en secondes).
    resized_at: f64,
    /// Dispositions calculées depuis la création (tests).
    pub(crate) layouts: usize,
    /// Élément visé par le dernier clic droit (cible du menu contextuel).
    menu_target: Option<NodeId>,
    /// Rectangles du fil d'Ariane au dernier affichage (tests).
    pub(crate) crumb_rects: Vec<(NodeId, Rect)>,
    /// Type mis en évidence (clic dans la légende) : les autres fichiers sont estompés.
    pub highlight: Option<Category>,
    /// Rectangles de la légende au dernier affichage (tests).
    pub(crate) legend_rects: Vec<(Category, Rect)>,
}

impl Default for TreemapView {
    fn default() -> TreemapView {
        TreemapView {
            root: NodeId::ROOT,
            tiles: Vec::new(),
            key: None,
            shown_area: Rect::NOTHING,
            resized_at: 0.0,
            layouts: 0,
            menu_target: None,
            crumb_rects: Vec::new(),
            highlight: None,
            legend_rects: Vec::new(),
        }
    }
}

impl TreemapView {
    /// L'arbre a changé : la disposition sera recalculée.
    pub fn invalidate(&mut self) {
        self.key = None;
    }

    pub fn set_root(&mut self, root: NodeId) {
        self.root = root;
        self.invalidate();
    }

    /// Rectangle d'un élément dans la dernière disposition (tests, surlignage).
    pub(crate) fn tile_rect(&self, id: NodeId) -> Option<Rect> {
        self.tiles.iter().find(|t| t.id == id).map(|t| t.rect)
    }

    /// Nombre de rectangles de la dernière disposition.
    #[cfg(test)]
    pub(crate) fn tile_count(&self) -> usize {
        self.tiles.len()
    }

    /// La racine affichée a pu être retirée de l'arbre (corbeille) : revient au début.
    fn check_root(&mut self, tree: &Tree) {
        let mut current = self.root;
        while let Some(parent) = tree.get(current).parent() {
            current = parent;
        }
        if current != NodeId::ROOT || !tree.get(self.root).is_dir() {
            self.set_root(NodeId::ROOT);
        }
    }

    /// Dessine le fil d'Ariane et la carte. `selected` : élément sélectionné dans
    /// l'arborescence (encadré dans la carte).
    #[allow(clippy::too_many_arguments)]
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        tree: &Tree,
        opts: DisplayOptions,
        selected: Option<NodeId>,
        menu: MenuState,
        actions: &mut Vec<ViewAction>,
        events: &mut Vec<TreemapEvent>,
    ) {
        self.check_root(tree);
        self.breadcrumb(ui, tree, events);
        ui.add_space(4.0);

        let (area, response) = ui.allocate_exact_size(ui.available_size(), Sense::click());
        if menu.busy() {
            // Pendant un scan, la carte n'est ni calculée ni dessinée : construire des
            // milliers de rectangles en tenant le verrou de l'arbre ralentissait nettement
            // le scan (mesuré dans la VM Windows). Elle apparaît à la fin de l'analyse.
            let painter = ui.painter_at(area);
            painter.rect_filled(area, 4.0, ui.visuals().extreme_bg_color);
            paint_empty(
                &painter,
                area,
                ui.visuals(),
                Icon::Clock,
                text::GUI_EMPTY_SCANNING.get(),
                Some(text::GUI_TREEMAP_WAIT.get()),
            );
            self.invalidate();
            return;
        }
        let key = (
            self.root,
            [
                area.left().round() as i32,
                area.top().round() as i32,
                area.width().round() as i32,
                area.height().round() as i32,
            ],
            opts.basis,
        );
        // Zone revenue à la taille du dernier calcul avant SETTLE : la clé concorde, mais
        // les rectangles sont encore étirés ailleurs.
        let back = self.key == Some(key) && self.shown_area != area;
        if self.key != Some(key) || back {
            let resized = self
                .key
                .is_some_and(|(root, _, basis)| root == self.root && basis == opts.basis)
                && !self.tiles.is_empty();
            let now = ui.input(|i| i.time);
            if resized && area != self.shown_area {
                stretch(&mut self.tiles, self.shown_area, area);
                self.shown_area = area;
                self.resized_at = now;
            }
            let waited = now - self.resized_at;
            if !resized || back || waited >= SETTLE {
                self.tiles = layout(tree, self.root, area, opts.basis);
                self.key = Some(key);
                self.shown_area = area;
                self.layouts += 1;
            } else {
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_secs_f64(SETTLE - waited));
            }
        }

        let visuals = ui.visuals().clone();
        let painter = ui.painter_at(area);
        painter.rect_filled(area, 4.0, visuals.window_fill);
        if self.tiles.is_empty() {
            let (title, detail) = nothing_detail(tree, self.root);
            paint_empty(
                &painter,
                area,
                &visuals,
                Icon::FolderOpen,
                title,
                Some(detail),
            );
            return;
        }
        let mut small = Mesh::default();
        for tile in &self.tiles {
            if is_small(tile) {
                add_small_tile(
                    &mut small,
                    tile,
                    &visuals,
                    self.highlight,
                    painter.pixels_per_point(),
                );
            } else {
                if !small.is_empty() {
                    painter.add(Shape::mesh(std::mem::take(&mut small)));
                }
                paint_tile(&painter, tile, &visuals, self.highlight);
            }
        }
        if !small.is_empty() {
            painter.add(Shape::mesh(small));
        }
        // Textes ensuite : aucun rectangle ne recouvre un bandeau de dossier ni un fichier.
        for tile in &self.tiles {
            paint_label(&painter, tree, tile, &visuals, opts, self.highlight);
        }

        // Élément sélectionné : double cadre (contraste garanti sur toutes les couleurs).
        if let Some(rect) = selected.and_then(|id| self.tile_rect(id)) {
            painter.rect_stroke(
                rect,
                0.0,
                Stroke::new(3.0, Color32::BLACK),
                StrokeKind::Inside,
            );
            painter.rect_stroke(
                rect,
                0.0,
                Stroke::new(1.5, Color32::WHITE),
                StrokeKind::Inside,
            );
        }

        let hovered = response.hover_pos().and_then(|p| self.hit(p));
        if let Some(tile) = hovered {
            painter.rect_stroke(
                tile.rect,
                0.0,
                Stroke::new(1.5, Palette::from(&visuals).accent),
                StrokeKind::Inside,
            );
        }
        self.interactions(ui, tree, &response, hovered, opts, menu, actions, events);
    }

    /// Types de fichiers qui occupent le plus de place dans la carte affichée.
    fn legend(&self) -> Vec<Category> {
        let mut areas: Vec<(Category, f32)> = Vec::new();
        for tile in &self.tiles {
            if let TileKind::File(category) = tile.kind {
                let area = tile.rect.area();
                match areas.iter_mut().find(|(c, _)| *c == category) {
                    Some((_, total)) => *total += area,
                    None => areas.push((category, area)),
                }
            }
        }
        areas.sort_by(|a, b| b.1.total_cmp(&a.1));
        areas
            .into_iter()
            .take(LEGEND_TYPES)
            .map(|(c, _)| c)
            .collect()
    }

    /// Rectangle le plus profond sous le pointeur (les enfants sont rangés après leur
    /// dossier : on cherche depuis la fin).
    fn hit(&self, pos: Pos2) -> Option<Tile> {
        self.tiles
            .iter()
            .rev()
            .find(|t| t.rect.contains(pos))
            .copied()
    }

    #[allow(clippy::too_many_arguments)]
    fn interactions(
        &mut self,
        ui: &egui::Ui,
        tree: &Tree,
        response: &egui::Response,
        hovered: Option<Tile>,
        opts: DisplayOptions,
        menu: MenuState,
        actions: &mut Vec<ViewAction>,
        events: &mut Vec<TreemapEvent>,
    ) {
        if let Some(tile) = hovered {
            if response.clicked() || response.secondary_clicked() {
                events.push(TreemapEvent::Select(tile.id));
            }
            if response.secondary_clicked() {
                self.menu_target = Some(tile.id);
            }
            if response.double_clicked() {
                // Dossier : on y entre ; fichier : on entre dans son dossier.
                let target = match tile.kind {
                    TileKind::Dir => Some(tile.id),
                    TileKind::File(_) => tree.get(tile.id).parent(),
                };
                if let Some(target) = target.filter(|&t| t != self.root) {
                    events.push(TreemapEvent::Zoom(target));
                }
            }
            let whole = opts.basis.of(tree.get(self.root));
            let node = tree.get(tile.id);
            let size = opts.basis.of(node);
            response.clone().on_hover_ui_at_pointer(|ui| {
                ui.label(egui::RichText::new(node.name().to_string_lossy()).strong());
                ui.label(egui::RichText::new(tree.path(tile.id).to_string_lossy()).weak());
                ui.label(format!(
                    "{} · {} {}",
                    format_size(size, opts.units),
                    format_percent(size, whole),
                    text::GUI_TREEMAP_OF_VIEW.get()
                ));
            });
        }
        let target = self.menu_target;
        response.context_menu(|ui| {
            let Some(id) = target else {
                ui.close();
                return;
            };
            let is_dir = tree.get(id).is_dir();
            if is_dir
                && id != self.root
                && icons::button(ui, Icon::ZoomIn, text::GUI_TREEMAP_ZOOM.get()).clicked()
            {
                events.push(TreemapEvent::Zoom(id));
                ui.close();
            }
            context_menu(ui, id, is_dir, false, tree, menu, actions);
        });
        let _ = ui;
    }

    /// Fil d'Ariane : de la racine de l'analyse au dossier affiché, chaque étape cliquable.
    fn breadcrumb(&mut self, ui: &mut egui::Ui, tree: &Tree, events: &mut Vec<TreemapEvent>) {
        self.crumb_rects.clear();
        self.legend_rects.clear();
        let mut chain = vec![self.root];
        while let Some(parent) = tree.get(*chain.last().unwrap_or(&NodeId::ROOT)).parent() {
            chain.push(parent);
        }
        chain.reverse();
        ui.horizontal(|ui| {
            let title = egui::RichText::new(text::GUI_TREEMAP_TOGGLE.get());
            ui.label(title.size(style::SECTION_SIZE).semibold())
                .on_hover_text(text::GUI_TREEMAP_HINT.get());
            ui.spacing_mut().item_spacing.x = 4.0;
            let names: Vec<String> = chain
                .iter()
                .map(|&id| {
                    if id == NodeId::ROOT {
                        tree.root_path().to_string_lossy().into_owned()
                    } else {
                        tree.get(id).name().to_string_lossy().into_owned()
                    }
                })
                .collect();
            let crumb_font = Weight::Medium.font(style::BODY_SIZE);
            let most = crumb_width(ui, &names, &crumb_font);
            for (i, (&id, name)) in chain.iter().zip(&names).enumerate() {
                if i > 0 {
                    ui.label(egui::RichText::new("›").weak());
                }
                let label = elide(ui.painter(), name, &crumb_font, most);
                let current = id == self.root;
                let shown = if current {
                    egui::RichText::new(&label).medium()
                } else {
                    egui::RichText::new(&label)
                };
                let button = egui::Button::new(shown)
                    .wrap_mode(egui::TextWrapMode::Extend)
                    .frame(!current)
                    .small();
                let response = ui.add(button);
                whole_on_hover(&response, &label, name);
                self.crumb_rects.push((id, response.rect));
                if response.clicked() && !current {
                    events.push(TreemapEvent::Zoom(id));
                }
            }
            // Légende des types présents dans la carte : à droite du fil d'Ariane si elle y
            // tient (dessinée de droite à gauche), sinon dessous, sur autant de lignes qu'il faut.
            let font = egui::TextStyle::Small.resolve(ui.style());
            let width = |text: &str| {
                ui.painter()
                    .layout_no_wrap(text.to_owned(), font.clone(), Color32::WHITE)
                    .size()
                    .x
            };
            let legend = self.legend();
            let labels: f32 = legend.iter().map(|c| width(c.label()) + 24.0).sum();
            if labels + width(text::GUI_TREEMAP_LEGEND.get()) + 24.0 > ui.available_width() {
                return Some(legend);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                for &category in legend.iter().rev() {
                    self.legend_item(ui, category);
                }
                legend_title(ui);
            });
            None
        })
        .inner
        .into_iter()
        .for_each(|legend| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                legend_title(ui);
                for category in legend {
                    self.legend_item(ui, category);
                }
            });
        });
    }

    /// Un type de la légende : sa couleur et son nom ; un clic le met en évidence.
    fn legend_item(&mut self, ui: &mut egui::Ui, category: Category) {
        let lit = self.highlight == Some(category);
        let color = if lit {
            ui.visuals().strong_text_color()
        } else {
            ui.visuals().text_color()
        };
        let font = egui::TextStyle::Small.resolve(ui.style());
        let label = category.label().to_owned();
        let label = ui.painter().layout_no_wrap(label, font, color);
        let size = Vec2::new(14.0 + label.size().x, label.size().y.max(16.0));
        let (rect, response) = ui.allocate_exact_size(size, Sense::click());
        let swatch = Rect::from_center_size(
            Pos2::new(rect.left() + 5.0, rect.center().y),
            Vec2::splat(10.0),
        );
        ui.painter()
            .rect_filled(swatch, 2.0, style::category_color(category));
        let at = Pos2::new(rect.left() + 14.0, rect.center().y - label.size().y / 2.0);
        ui.painter().galley(at, label, color);
        self.legend_rects.push((category, rect));
        if response
            .on_hover_text(text::GUI_TREEMAP_HIGHLIGHT_HINT.get())
            .clicked()
        {
            self.highlight = (!lit).then_some(category);
        }
    }
}

/// Largeur au-delà de laquelle un nom du fil d'Ariane est coupé, pour qu'ils tiennent tous dans la
/// place restante : les plus longs cèdent d'abord.
fn crumb_width(ui: &egui::Ui, names: &[String], font: &FontId) -> f32 {
    let width = |text: &str| {
        let galley = ui
            .painter()
            .layout_no_wrap(text.to_owned(), font.clone(), Color32::WHITE);
        galley.size().x
    };
    let spacing = ui.spacing();
    let between = width("›") + 2.0 * spacing.item_spacing.x;
    let around = names.len() as f32 * (2.0 * spacing.button_padding.x + between);
    let mut room = ui.available_width() - around;
    let mut widths: Vec<f32> = names.iter().map(|name| width(name)).collect();
    widths.sort_by(f32::total_cmp);
    for (index, width) in widths.iter().enumerate() {
        let share = room / (widths.len() - index) as f32;
        if *width > share {
            return share.max(CRUMB_MIN);
        }
        room -= width;
    }
    f32::INFINITY
}

fn legend_title(ui: &mut egui::Ui) {
    let title = egui::RichText::new(text::GUI_TREEMAP_LEGEND.get());
    ui.label(title.small().weak())
        .on_hover_text(text::GUI_TREEMAP_HINT.get());
}

/// Étire les rectangles placés dans `from` pour qu'ils remplissent `to`.
fn stretch(tiles: &mut [Tile], from: Rect, to: Rect) {
    if from.width() <= 0.0 || from.height() <= 0.0 {
        return;
    }
    let scale = Vec2::new(to.width() / from.width(), to.height() / from.height());
    let map = |p: Pos2| to.min + (p - from.min) * scale;
    for tile in tiles {
        tile.rect = Rect::from_min_max(map(tile.rect.min), map(tile.rect.max));
    }
}

/// Calcule la disposition imbriquée de `root` dans `area` (parcours en largeur : si la
/// limite de rectangles est atteinte, ce sont les niveaux les plus profonds qui manquent).
fn layout(tree: &Tree, root: NodeId, area: Rect, basis: SizeKind) -> Vec<Tile> {
    let mut tiles = Vec::new();
    let mut classifier = Classifier::new(root);
    let mut queue = VecDeque::from([(root, area.shrink(PAD), 0u16)]);
    while let Some((id, rect, depth)) = queue.pop_front() {
        let mut children: Vec<(NodeId, u64)> = tree
            .children(id)
            .map(|c| (c, basis.of(tree.get(c))))
            .filter(|&(_, size)| size > 0)
            .collect();
        if children.is_empty() {
            continue;
        }
        children.sort_by_key(|&(_, size)| std::cmp::Reverse(size));
        let weights: Vec<f64> = children.iter().map(|&(_, s)| s as f64).collect();
        let rects = squarify(
            &weights,
            TileRect::new(rect.left(), rect.top(), rect.width(), rect.height()),
        );
        for (&(child, _), r) in children.iter().zip(rects) {
            if r.w < MIN_TILE || r.h < MIN_TILE {
                continue;
            }
            if tiles.len() >= MAX_TILES {
                return tiles;
            }
            let rect = Rect::from_min_size(Pos2::new(r.x, r.y), Vec2::new(r.w, r.h));
            let node = tree.get(child);
            if node.is_dir() {
                let header =
                    depth <= HEADER_MAX_DEPTH && r.w >= HEADER_MIN.x && r.h >= HEADER_MIN.y;
                tiles.push(Tile {
                    id: child,
                    rect,
                    depth,
                    kind: TileKind::Dir,
                    header,
                });
                let pad = if depth <= HEADER_MAX_DEPTH {
                    PAD
                } else {
                    DEEP_PAD
                };
                let top = if header { HEADER } else { pad };
                let inner = Rect::from_min_max(
                    Pos2::new(rect.left() + pad, rect.top() + top),
                    Pos2::new(rect.right() - pad, rect.bottom() - pad),
                );
                if inner.width() >= MIN_TILE * 2.0 && inner.height() >= MIN_TILE * 2.0 {
                    queue.push_back((child, inner, depth.saturating_add(1)));
                }
            } else {
                let category = classifier.category(tree, child);
                tiles.push(Tile {
                    id: child,
                    rect,
                    depth,
                    kind: TileKind::File(category),
                    header: false,
                });
            }
        }
    }
    tiles
}

fn is_small(tile: &Tile) -> bool {
    tile.rect.width() <= SMALL_TILE || tile.rect.height() <= SMALL_TILE
}

/// Petit rectangle ajouté au maillage commun, aligné sur les pixels : fond, et liseré
/// de séparation comme `paint_tile` (dossiers, fichiers de plus de 4 points de côté).
/// Un fichier plus petit laisse un pixel libre à droite et en bas, pour que les zones
/// pleines de minuscules fichiers ne forment pas un aplat.
fn add_small_tile(
    mesh: &mut Mesh,
    tile: &Tile,
    visuals: &egui::Visuals,
    highlight: Option<Category>,
    pixels_per_point: f32,
) {
    let (fill, framed) = match tile.kind {
        TileKind::Dir => (dir_fill(tile.depth, visuals), true),
        TileKind::File(category) => (
            file_color(category, tile.depth, highlight, visuals),
            tile.rect.width() > 4.0 && tile.rect.height() > 4.0,
        ),
    };
    let rect = tile.rect.round_to_pixels(pixels_per_point);
    if !framed {
        let pixel = Vec2::splat(1.0 / pixels_per_point);
        let spaced = Rect::from_min_max(rect.min, rect.max - pixel);
        mesh.add_colored_rect(if spaced.is_positive() { spaced } else { rect }, fill);
        return;
    }
    mesh.add_colored_rect(rect, visuals.extreme_bg_color);
    let inner = rect.shrink(1.0);
    if inner.is_positive() {
        mesh.add_colored_rect(inner, fill);
    }
}

/// Fond d'un dossier, alterné selon la profondeur pour distinguer les dossiers imbriqués.
fn dir_fill(depth: u16, visuals: &egui::Visuals) -> Color32 {
    if depth % 2 == 0 {
        visuals.faint_bg_color
    } else {
        visuals.panel_fill
    }
}

/// Grand rectangle : fond arrondi et liseré de séparation.
fn paint_tile(
    painter: &egui::Painter,
    tile: &Tile,
    visuals: &egui::Visuals,
    highlight: Option<Category>,
) {
    let fill = match tile.kind {
        TileKind::Dir => dir_fill(tile.depth, visuals),
        TileKind::File(category) => file_color(category, tile.depth, highlight, visuals),
    };
    painter.rect_filled(tile.rect, ROUND, fill);
    painter.rect_stroke(
        tile.rect,
        ROUND,
        Stroke::new(1.0, visuals.extreme_bg_color),
        StrokeKind::Inside,
    );
}

/// Titre d'un dossier, ou nom (et taille) d'un fichier, quand la place le permet.
fn paint_label(
    painter: &egui::Painter,
    tree: &Tree,
    tile: &Tile,
    visuals: &egui::Visuals,
    opts: DisplayOptions,
    highlight: Option<Category>,
) {
    match tile.kind {
        TileKind::Dir => {
            if tile.header {
                let strip =
                    Rect::from_min_size(tile.rect.min, Vec2::new(tile.rect.width(), HEADER));
                let name = tree.get(tile.id).name().to_string_lossy();
                let font = FontId::proportional(11.5);
                painter
                    .with_clip_rect(strip.shrink2(Vec2::new(4.0, 0.0)))
                    .text(
                        Pos2::new(strip.left() + 5.0, strip.center().y),
                        Align2::LEFT_CENTER,
                        elide_or_nothing(painter, &name, &font, strip.width() - 9.0),
                        font,
                        visuals.text_color(),
                    );
            }
        }
        TileKind::File(category) => {
            let color = file_color(category, tile.depth, highlight, visuals);
            // Nom dans les cases assez grandes, et sa taille dessous si la place le permet.
            if tile.rect.width() > 60.0 && tile.rect.height() > 18.0 {
                let text_painter = painter.with_clip_rect(tile.rect.shrink(3.0));
                let ink = readable_on(color);
                let name = tree.get(tile.id).name().to_string_lossy();
                let font = FontId::proportional(style::SMALL_SIZE);
                let name = elide_or_nothing(painter, &name, &font, tile.rect.width() - 8.0);
                let named = !name.is_empty();
                text_painter.text(
                    Pos2::new(tile.rect.left() + 5.0, tile.rect.top() + 4.0),
                    Align2::LEFT_TOP,
                    name,
                    font,
                    ink,
                );
                if named && tile.rect.height() > 36.0 {
                    text_painter.text(
                        Pos2::new(tile.rect.left() + 5.0, tile.rect.top() + 19.0),
                        Align2::LEFT_TOP,
                        format_size(opts.basis.of(tree.get(tile.id)), opts.units),
                        FontId::proportional(style::SMALL_SIZE - 1.0),
                        ink.gamma_multiply(0.85),
                    );
                }
            }
        }
    }
}

/// Couleur d'un fichier : celle de son type, légèrement variée avec la profondeur pour que
/// les blocs restent distincts ; presque fondue dans le fond quand un autre type est mis
/// en évidence.
fn file_color(
    category: Category,
    depth: u16,
    highlight: Option<Category>,
    visuals: &egui::Visuals,
) -> Color32 {
    let color = shade(style::category_color(category), depth);
    if highlight.is_none_or(|lit| lit == category) {
        return color;
    }
    color.lerp_to_gamma(visuals.extreme_bg_color, 0.8)
}

/// Assombrit légèrement une couleur selon la profondeur (cycle de 4 niveaux).
fn shade(color: Color32, depth: u16) -> Color32 {
    let factor = 1.0 - f32::from(depth % 4) * 0.08;
    let scale = |c: u8| (f32::from(c) * factor) as u8;
    Color32::from_rgb(scale(color.r()), scale(color.g()), scale(color.b()))
}

/// Texte noir ou blanc selon la luminosité du fond.
fn readable_on(color: Color32) -> Color32 {
    let luma =
        0.299 * f32::from(color.r()) + 0.587 * f32::from(color.g()) + 0.114 * f32::from(color.b());
    if luma > 150.0 {
        Color32::BLACK
    } else {
        Color32::WHITE
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use scandisk_core::{CancelToken, Progress, ScanOptions, scan};
    use std::fs;

    #[test]
    fn layout_nests_children_inside_their_folder() {
        let dir = std::env::temp_dir().join(format!("scandisk-treemap-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("a/b")).expect("création");
        fs::write(dir.join("a/b/x.bin"), vec![1u8; 30_000]).expect("écriture");
        fs::write(dir.join("a/y.mkv"), vec![1u8; 20_000]).expect("écriture");
        fs::write(dir.join("z.zip"), vec![1u8; 50_000]).expect("écriture");
        let tree = scan(
            &dir,
            &ScanOptions::default(),
            &CancelToken::new(),
            &Progress::new(),
        )
        .expect("scan")
        .tree;
        let area = Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 500.0));
        let tiles = layout(&tree, NodeId::ROOT, area, SizeKind::Logical);
        let find = |name: &str| {
            *tiles
                .iter()
                .find(|t| tree.get(t.id).name() == name)
                .expect("rectangle absent")
        };
        let (a, b, x, z) = (find("a"), find("b"), find("x.bin"), find("z.zip"));
        assert_eq!(z.kind, TileKind::File(Category::Archive));
        assert_eq!(a.kind, TileKind::Dir);
        assert!(a.rect.contains_rect(b.rect) && b.rect.contains_rect(x.rect));
        // z.zip pèse la moitié de l'ensemble : environ la moitié de l'aire utile.
        let ratio = z.rect.area() / area.shrink(PAD).area();
        assert!((ratio - 0.5).abs() < 0.02, "part de z.zip : {ratio}");
        // Les dossiers précèdent leurs enfants (ordre de dessin et de recherche).
        let pos = |id| tiles.iter().position(|t| t.id == id).expect("position");
        assert!(pos(a.id) < pos(b.id) && pos(b.id) < pos(x.id));
        fs::remove_dir_all(&dir).expect("nettoyage");
    }

    /// Mesure du calcul de la disposition sur un vrai dossier :
    /// `DIAG_DIR=~ cargo test --release -p scandisk-gui treemap_layout_speed -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn treemap_layout_speed() {
        let dir = std::env::var("DIAG_DIR").expect("DIAG_DIR");
        let tree = scan(
            std::path::Path::new(&dir),
            &ScanOptions::default(),
            &CancelToken::new(),
            &Progress::new(),
        )
        .expect("scan")
        .tree;
        let area = Rect::from_min_size(Pos2::ZERO, Vec2::new(1600.0, 600.0));
        let start = std::time::Instant::now();
        let tiles = layout(&tree, NodeId::ROOT, area, SizeKind::Logical);
        eprintln!(
            "MESURE {} entrées, {} rectangles, disposition en {:?}",
            tree.len(),
            tiles.len(),
            start.elapsed()
        );
    }

    #[test]
    fn small_tiles_cost_a_few_triangles_each() {
        let dir =
            std::env::temp_dir().join(format!("scandisk-treemap-mesh-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        for d in 0..4 {
            let sub = dir.join(format!("d{d}"));
            fs::create_dir_all(&sub).expect("création");
            for i in 0..1500 {
                fs::write(sub.join(format!("f{i}.txt")), [b'x'; 100]).expect("écriture");
            }
        }
        let tree = scan(
            &dir,
            &ScanOptions::default(),
            &CancelToken::new(),
            &Progress::new(),
        )
        .expect("scan")
        .tree;
        let ctx = egui::Context::default();
        let mut view = TreemapView::default();
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 500.0))),
            ..Default::default()
        };
        let opts = DisplayOptions {
            units: scandisk_core::UnitSystem::Binary,
            basis: SizeKind::Logical,
        };
        let mut output = ctx.run_ui(raw, |ui| {
            view.show(
                ui,
                &tree,
                opts,
                None,
                MenuState::Local,
                &mut Vec::new(),
                &mut Vec::new(),
            );
        });
        output.textures_delta.clear();
        let small = view.tiles.iter().filter(|t| is_small(t)).count();
        assert!(
            small > 5000,
            "{small} petits rectangles sur {}",
            view.tiles.len()
        );
        let triangles: usize = ctx
            .tessellate(output.shapes, output.pixels_per_point)
            .iter()
            .map(|p| match &p.primitive {
                egui::epaint::Primitive::Mesh(mesh) => mesh.indices.len() / 3,
                egui::epaint::Primitive::Callback(_) => 0,
            })
            .sum();
        assert!(
            triangles < 6 * view.tiles.len(),
            "{triangles} triangles pour {} rectangles",
            view.tiles.len()
        );
        fs::remove_dir_all(&dir).expect("nettoyage");
    }

    #[test]
    fn highlighted_type_keeps_its_color_and_the_others_fade() {
        let visuals = egui::Visuals::dark();
        let video = shade(style::category_color(Category::Video), 1);
        assert_eq!(file_color(Category::Video, 1, None, &visuals), video);
        assert_eq!(
            file_color(Category::Video, 1, Some(Category::Video), &visuals),
            video
        );
        let faded = file_color(Category::Image, 1, Some(Category::Video), &visuals);
        let image = shade(style::category_color(Category::Image), 1);
        let distance = |a: Color32, b: Color32| {
            (i32::from(a.r()) - i32::from(b.r())).abs()
                + (i32::from(a.g()) - i32::from(b.g())).abs()
                + (i32::from(a.b()) - i32::from(b.b())).abs()
        };
        assert!(
            distance(faded, visuals.extreme_bg_color) * 3
                < distance(image, visuals.extreme_bg_color),
            "{faded:?} trop vif"
        );
    }

    #[test]
    fn readable_text_color() {
        assert_eq!(
            readable_on(Color32::from_rgb(0xf2, 0xa9, 0x1c)),
            Color32::BLACK
        );
        assert_eq!(
            readable_on(Color32::from_rgb(0x2f, 0x46, 0x90)),
            Color32::WHITE
        );
    }
}
