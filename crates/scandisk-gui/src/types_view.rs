//! Onglet « Types de fichiers » : répartition par catégorie (dépliable en extensions)
//! et liste des plus gros fichiers du type sélectionné.

use std::collections::HashSet;

use eframe::egui::{self, Align2, FontId, Pos2, Rect, Sense, Vec2};
use scandisk_core::categories::{
    Category, TypeFilter, TypeStats, TypeTotal, largest_files_of_type, type_stats,
};
use scandisk_core::units::format_percent;
use scandisk_core::{NodeId, Tree, format_size, text};

use crate::format;
use crate::style;
use crate::view::{
    DisplayOptions, INDENT, ROW_HEIGHT, ViewAction, context_menu, percent_bar, triangle,
};

/// Nombre de fichiers listés pour le type sélectionné.
const FILES_SHOWN: usize = 200;
/// Largeurs des colonnes numériques du tableau des types : taille, allouée, %, fichiers.
const TYPE_COLUMNS: [f32; 4] = [86.0, 86.0, 130.0, 84.0];
/// Largeur minimale de la colonne « Type » (libellés de catégorie complets).
const TYPE_NAME_MIN: f32 = 300.0;
/// Largeur minimale laissée à la liste des fichiers.
const FILES_MIN_WIDTH: f32 = 360.0;
/// Largeurs des colonnes de la liste des fichiers : taille, allouée, date.
const FILE_COLUMNS: [f32; 3] = [92.0, 92.0, 128.0];

/// Une ligne du tableau des types.
#[derive(Debug, Clone, PartialEq, Eq)]
struct TypeRow {
    filter: TypeFilter,
    category: Category,
    label: String,
    total: TypeTotal,
    /// Catégorie (dépliable) ou extension (niveau 1).
    category_row: bool,
    expanded: bool,
}

/// État de l'onglet.
pub struct TypesView {
    /// Dossier dont on affiche la répartition.
    pub scope: NodeId,
    stats: Option<TypeStats>,
    expanded: HashSet<Category>,
    pub selected: Option<TypeFilter>,
    files: Option<Vec<NodeId>>,
    pub selected_file: Option<NodeId>,
    /// Rectangles du dernier affichage (tests) : lignes de types, lignes de fichiers.
    pub(crate) type_rects: Vec<(TypeFilter, Rect)>,
    pub(crate) file_rects: Vec<(NodeId, Rect)>,
}

impl Default for TypesView {
    fn default() -> TypesView {
        TypesView {
            scope: NodeId::ROOT,
            stats: None,
            expanded: HashSet::new(),
            selected: None,
            files: None,
            selected_file: None,
            type_rects: Vec::new(),
            file_rects: Vec::new(),
        }
    }
}

impl TypesView {
    /// À appeler quand l'arbre ou la taille de référence change : tout est recalculé
    /// au prochain affichage.
    pub fn invalidate(&mut self) {
        self.stats = None;
        self.files = None;
    }

    /// Change le dossier analysé.
    pub fn set_scope(&mut self, scope: NodeId) {
        self.scope = scope;
        self.selected = None;
        self.selected_file = None;
        self.invalidate();
    }

    /// Le dossier analysé a pu être retiré de l'arbre (corbeille) : revient à la racine.
    fn check_scope(&mut self, tree: &Tree) {
        let mut current = self.scope;
        while let Some(parent) = tree.get(current).parent() {
            current = parent;
        }
        if current != NodeId::ROOT {
            self.set_scope(NodeId::ROOT);
        }
    }

    fn rows(&self) -> Vec<TypeRow> {
        let Some(stats) = &self.stats else {
            return Vec::new();
        };
        let mut rows = Vec::new();
        for cat in &stats.categories {
            let expanded = self.expanded.contains(&cat.category);
            rows.push(TypeRow {
                filter: TypeFilter::Category(cat.category),
                category: cat.category,
                label: cat.category.label().to_string(),
                total: cat.total,
                category_row: true,
                expanded,
            });
            if expanded {
                rows.extend(cat.extensions.iter().map(|ext| {
                    TypeRow {
                        filter: TypeFilter::Extension(ext.extension.clone()),
                        category: cat.category,
                        label: ext
                            .extension
                            .as_deref()
                            .map_or_else(|| text::NO_EXTENSION.to_string(), |e| format!(".{e}")),
                        total: ext.total,
                        category_row: false,
                        expanded: false,
                    }
                }));
            }
        }
        rows
    }

    /// Dessine l'onglet. Pendant un scan (`busy`), les statistiques ne sont pas calculées.
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        tree: &Tree,
        opts: DisplayOptions,
        busy: bool,
        actions: &mut Vec<ViewAction>,
    ) {
        self.type_rects.clear();
        self.file_rects.clear();
        if busy {
            ui.add_space(12.0);
            ui.label(text::GUI_TYPES_WAIT);
            return;
        }
        self.check_scope(tree);
        if self.stats.is_none() {
            self.stats = Some(type_stats(tree, self.scope, opts.basis));
        }
        if self.files.is_none() {
            self.files = self.selected.as_ref().map(|filter| {
                largest_files_of_type(tree, self.scope, filter, FILES_SHOWN, opts.basis)
            });
        }

        ui.horizontal(|ui| {
            ui.label(text::GUI_TYPES_SCOPE);
            ui.label(egui::RichText::new(tree.path(self.scope).to_string_lossy()).strong());
            if self.scope != NodeId::ROOT && ui.button(text::GUI_TYPES_WHOLE).clicked() {
                self.set_scope(NodeId::ROOT);
            }
        });
        ui.add_space(4.0);
        self.distribution_bar(ui, opts);
        ui.add_space(8.0);

        let total_width = ui.available_width();
        let table_min = TYPE_NAME_MIN + TYPE_COLUMNS.iter().sum::<f32>();
        let left_width = (total_width * 0.55)
            .max(table_min)
            .min((total_width - FILES_MIN_WIDTH).max(table_min));
        let height = ui.available_height();
        ui.horizontal_top(|ui| {
            // Disposition verticale explicite : sinon la zone hérite de la disposition
            // horizontale du parent et la liste se place à côté de l'en-tête (largeur nulle).
            ui.allocate_ui_with_layout(
                Vec2::new(left_width, height),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_width(left_width);
                    self.types_table(ui, opts);
                },
            );
            ui.separator();
            ui.vertical(|ui| self.files_list(ui, tree, opts, busy, actions));
        });
    }

    /// Barre empilée : une portion colorée par catégorie, proportionnelle à sa taille.
    /// Survol : nom et taille ; clic : sélectionne la catégorie.
    fn distribution_bar(&mut self, ui: &mut egui::Ui, opts: DisplayOptions) {
        let Some(stats) = &self.stats else { return };
        let whole = stats.total.size(opts.basis);
        let (rect, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 18.0), Sense::hover());
        ui.painter()
            .rect_filled(rect, 5.0, ui.visuals().extreme_bg_color);
        if whole == 0 {
            return;
        }
        let segments: Vec<(Category, TypeTotal)> = stats
            .categories
            .iter()
            .map(|c| (c.category, c.total))
            .collect();
        let mut x = rect.left();
        for (index, (category, total)) in segments.into_iter().enumerate() {
            let width = rect.width() * total.size(opts.basis) as f32 / whole as f32;
            if width < 1.0 {
                continue;
            }
            let segment =
                Rect::from_min_size(Pos2::new(x, rect.top()), Vec2::new(width, rect.height()));
            x += width;
            ui.painter().rect_filled(
                segment.shrink2(Vec2::new(0.5, 0.0)),
                3.0,
                style::category_color(category),
            );
            let response = ui.interact(
                segment,
                ui.scope_id().with(("segment", index)),
                Sense::click(),
            );
            if response.clicked() {
                self.selected = Some(TypeFilter::Category(category));
                self.selected_file = None;
                self.files = None;
            }
            response.on_hover_text(format!(
                "{} {}\n{} · {} {}",
                style::category_icon(category),
                category.label(),
                format_size(total.size(opts.basis), opts.units),
                format_percent(total.size(opts.basis), whole),
                text::GUI_TYPES_SHARE_TOOLTIP
            ));
        }
    }

    fn types_table(&mut self, ui: &mut egui::Ui, opts: DisplayOptions) {
        let rows = self.rows();
        let whole = self.stats.as_ref().map_or(0, |s| s.total.size(opts.basis));
        let name_width =
            (ui.available_width() - TYPE_COLUMNS.iter().sum::<f32>()).max(TYPE_NAME_MIN);
        header(
            ui,
            name_width,
            &[
                text::GUI_COL_SIZE,
                text::GUI_COL_ALLOCATED,
                text::GUI_COL_SHARE,
                text::GUI_COL_FILES,
            ],
            &TYPE_COLUMNS,
            text::GUI_COL_TYPE,
        );
        egui::ScrollArea::vertical()
            .id_salt("types-table")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for (index, row) in rows.iter().enumerate() {
                    self.type_row(ui, index, row, name_width, whole, opts);
                }
            });
    }

    fn type_row(
        &mut self,
        ui: &mut egui::Ui,
        index: usize,
        row: &TypeRow,
        name_width: f32,
        whole: u64,
        opts: DisplayOptions,
    ) {
        let (rect, response) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW_HEIGHT), Sense::click());
        self.type_rects.push((row.filter.clone(), rect));
        let visuals = ui.visuals().clone();
        let painter = ui.painter_at(rect);
        let selected = self.selected.as_ref() == Some(&row.filter);
        row_background(
            &painter,
            rect,
            index,
            selected,
            response.hovered(),
            &visuals,
        );
        let color = if selected {
            visuals.selection.stroke.color
        } else {
            visuals.text_color()
        };
        let font = FontId::proportional(13.5);
        let depth = if row.category_row { 0.0 } else { 1.0 };
        let arrow_x = rect.left() + 6.0 + depth * INDENT;
        if row.category_row {
            painter.add(triangle(
                Pos2::new(arrow_x + 5.0, rect.center().y),
                row.expanded,
                color,
            ));
        }
        let name_cell = Rect::from_min_size(rect.min, Vec2::new(name_width, rect.height()));
        let name_painter = painter.with_clip_rect(name_cell);
        let category_color = style::category_color(row.category);
        let mut text_x = arrow_x + INDENT;
        if row.category_row {
            // Pastille de couleur et icône de la catégorie.
            let swatch =
                Rect::from_center_size(Pos2::new(text_x + 5.0, rect.center().y), Vec2::splat(10.0));
            name_painter.rect_filled(swatch, 3.0, category_color);
            name_painter.text(
                Pos2::new(text_x + 16.0, rect.center().y),
                Align2::LEFT_CENTER,
                style::category_icon(row.category),
                font.clone(),
                color,
            );
            text_x += 40.0;
        }
        name_painter.text(
            Pos2::new(text_x, rect.center().y),
            Align2::LEFT_CENTER,
            &row.label,
            font.clone(),
            color,
        );
        let size = row.total.size(opts.basis);
        let values = [
            format_size(row.total.logical, opts.units),
            format_size(row.total.allocated, opts.units),
            format_percent(size, whole),
            format::count(row.total.files),
        ];
        let mut x = name_cell.right();
        for (i, value) in values.iter().enumerate() {
            let cell = Rect::from_min_size(
                Pos2::new(x, rect.top()),
                Vec2::new(TYPE_COLUMNS[i], rect.height()),
            );
            x += TYPE_COLUMNS[i];
            let (pos, align) = if i == 2 {
                let alpha = if row.category_row { 255 } else { 140 };
                percent_bar(
                    &painter,
                    cell,
                    size,
                    whole,
                    &visuals,
                    style::translucent(category_color, alpha),
                );
                (
                    Pos2::new(cell.right() - 6.0, cell.center().y),
                    Align2::RIGHT_CENTER,
                )
            } else {
                (
                    Pos2::new(cell.right() - 6.0, cell.center().y),
                    Align2::RIGHT_CENTER,
                )
            };
            painter
                .with_clip_rect(cell)
                .text(pos, align, value, font.clone(), color);
        }

        let on_arrow = response
            .interact_pointer_pos()
            .is_some_and(|p| p.x >= arrow_x - 2.0 && p.x < arrow_x + INDENT);
        if response.clicked() && !selected {
            self.selected = Some(row.filter.clone());
            self.selected_file = None;
            self.files = None;
        }
        if let TypeFilter::Category(category) = row.filter {
            let toggle =
                (response.clicked() && on_arrow) || (response.double_clicked() && !on_arrow);
            if toggle && !self.expanded.remove(&category) {
                self.expanded.insert(category);
            }
        }
    }

    fn files_list(
        &mut self,
        ui: &mut egui::Ui,
        tree: &Tree,
        opts: DisplayOptions,
        busy: bool,
        actions: &mut Vec<ViewAction>,
    ) {
        let Some(files) = self.files.clone() else {
            ui.add_space(12.0);
            ui.label(text::GUI_TYPES_PICK);
            return;
        };
        let title = self
            .rows()
            .into_iter()
            .find(|r| Some(&r.filter) == self.selected.as_ref());
        ui.label(
            egui::RichText::new(format!(
                "{} : {} ({})",
                text::GUI_TYPES_FILES_TITLE,
                title.map(|r| r.label).unwrap_or_default(),
                format::count(files.len() as u64)
            ))
            .strong(),
        );
        if files.is_empty() {
            ui.label(text::GUI_TYPES_EMPTY);
            return;
        }
        let path_width = (ui.available_width() - FILE_COLUMNS.iter().sum::<f32>()).max(160.0);
        let mut widths = FILE_COLUMNS.to_vec();
        widths.push(path_width);
        header(
            ui,
            0.0,
            &[
                text::GUI_COL_SIZE,
                text::GUI_COL_ALLOCATED,
                text::GUI_COL_MODIFIED,
                text::GUI_COL_PATH,
            ],
            &widths,
            "",
        );
        ui.spacing_mut().item_spacing.y = 0.0;
        egui::ScrollArea::vertical()
            .id_salt("types-files")
            .auto_shrink([false, false])
            .show_rows(ui, ROW_HEIGHT, files.len(), |ui, range| {
                for index in range {
                    if let Some(&id) = files.get(index) {
                        self.file_row(ui, tree, index, id, &widths, opts, busy, actions);
                    }
                }
            });
    }

    #[allow(clippy::too_many_arguments)]
    fn file_row(
        &mut self,
        ui: &mut egui::Ui,
        tree: &Tree,
        index: usize,
        id: NodeId,
        widths: &[f32],
        opts: DisplayOptions,
        busy: bool,
        actions: &mut Vec<ViewAction>,
    ) {
        let (rect, response) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW_HEIGHT), Sense::click());
        self.file_rects.push((id, rect));
        let node = tree.get(id);
        let visuals = ui.visuals().clone();
        let painter = ui.painter_at(rect);
        let selected = self.selected_file == Some(id);
        row_background(
            &painter,
            rect,
            index,
            selected,
            response.hovered(),
            &visuals,
        );
        let color = if selected {
            visuals.selection.stroke.color
        } else {
            visuals.text_color()
        };
        let font = FontId::proportional(13.5);
        let values = [
            format_size(node.logical, opts.units),
            format_size(node.allocated, opts.units),
            format::date(node.modified_secs()),
            tree.path(id).to_string_lossy().into_owned(),
        ];
        let mut x = rect.left();
        for (i, value) in values.iter().enumerate() {
            let cell = Rect::from_min_size(
                Pos2::new(x, rect.top()),
                Vec2::new(widths[i], rect.height()),
            );
            x += widths[i];
            let (pos, align) = if i == 3 {
                (
                    Pos2::new(cell.left() + 8.0, cell.center().y),
                    Align2::LEFT_CENTER,
                )
            } else {
                (
                    Pos2::new(cell.right() - 6.0, cell.center().y),
                    Align2::RIGHT_CENTER,
                )
            };
            painter
                .with_clip_rect(cell)
                .text(pos, align, value, font.clone(), color);
        }
        if response.clicked() || response.secondary_clicked() {
            self.selected_file = Some(id);
        }
        if response.double_clicked() {
            actions.push(ViewAction::ShowInTree(id));
        }
        response.context_menu(|ui| {
            self.selected_file = Some(id);
            context_menu(ui, id, false, false, busy, actions);
        });
    }
}

/// En-tête simple (non triable) : une colonne de libellé optionnelle puis des colonnes
/// alignées à droite, sauf la dernière quand `first_width` vaut 0 (liste des fichiers).
fn header(ui: &mut egui::Ui, first_width: f32, labels: &[&str], widths: &[f32], first: &str) {
    let (rect, _) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), ROW_HEIGHT + 2.0),
        Sense::hover(),
    );
    let visuals = ui.visuals().clone();
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, visuals.faint_bg_color);
    let font = FontId::proportional(13.0);
    let color = visuals.strong_text_color();
    if first_width > 0.0 {
        painter.text(
            Pos2::new(rect.left() + 8.0, rect.center().y),
            Align2::LEFT_CENTER,
            first,
            font.clone(),
            color,
        );
    }
    let mut x = rect.left() + first_width;
    for (i, label) in labels.iter().enumerate() {
        let cell = Rect::from_min_size(
            Pos2::new(x, rect.top()),
            Vec2::new(widths[i], rect.height()),
        );
        x += widths[i];
        let last_text_column = first_width == 0.0 && i == labels.len() - 1;
        let (pos, align) = if last_text_column {
            (
                Pos2::new(cell.left() + 8.0, cell.center().y),
                Align2::LEFT_CENTER,
            )
        } else {
            (
                Pos2::new(cell.right() - 6.0, cell.center().y),
                Align2::RIGHT_CENTER,
            )
        };
        painter
            .with_clip_rect(cell)
            .text(pos, align, *label, font.clone(), color);
    }
}

fn row_background(
    painter: &egui::Painter,
    rect: Rect,
    index: usize,
    selected: bool,
    hovered: bool,
    visuals: &egui::Visuals,
) {
    if selected {
        painter.rect_filled(rect, 0.0, visuals.selection.bg_fill);
    } else if hovered {
        painter.rect_filled(rect, 0.0, visuals.widgets.hovered.weak_bg_fill);
    } else if index % 2 == 1 {
        painter.rect_filled(rect, 0.0, visuals.faint_bg_color);
    }
}
