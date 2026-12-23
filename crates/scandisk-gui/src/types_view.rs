//! Onglet « Types de fichiers » : répartition par catégorie (dépliable en extensions)
//! et liste des plus gros fichiers du type sélectionné.

use std::collections::HashSet;

use eframe::egui::{self, Align2, FontId, Pos2, Rect, Sense, Vec2};
use scandisk_core::categories::{
    Category, TypeFilter, TypeStats, TypeTotal, largest_files_of_type, type_stats,
};
use scandisk_core::units::format_percent;
use scandisk_core::{NodeId, SizeKind, Tree, format_size, text};

use crate::file_list::{FileList, header, row_background};
use crate::fonts::Weighted;
use crate::format;
use crate::icons::{self, Icon};
use crate::palette::Palette;
use crate::style;
use crate::view::{
    DisplayOptions, INDENT, MenuState, ROW_HEIGHT, ViewAction, empty_state, percent_bar, triangle,
};
use crate::widgets::{FIELD, elide_label, elided_label, field, follow_focus, row, whole_on_hover};

/// Nombre de fichiers listés pour le type sélectionné.
const FILES_SHOWN: usize = 200;
/// Largeurs des colonnes numériques du tableau des types : taille (ou taille allouée,
/// selon le réglage), part, fichiers.
const TYPE_COLUMNS: [f32; 3] = [86.0, 130.0, 84.0];
/// Les mêmes, resserrées, quand la liste des fichiers manque de place.
const NARROW_COLUMNS: [f32; 3] = [72.0, 98.0, 58.0];
/// Côté de la pastille de couleur qui porte l'icône d'une catégorie.
pub(crate) const CHIP: f32 = 20.0;
/// Largeur du champ de recherche d'un type.
const SEARCH_WIDTH: f32 = 300.0;
/// Largeur de la colonne « Type » qui montre les libellés de catégorie complets, et
/// largeur en dessous de laquelle elle ne descend pas (libellés coupés) quand la liste des
/// fichiers manque de place (petit écran, à côté de la barre latérale).
const TYPE_NAME_MIN: f32 = 300.0;
const TYPE_NAME_SHORT: f32 = 160.0;
/// Largeur minimale laissée à la liste des fichiers.
const FILES_MIN_WIDTH: f32 = 380.0;

/// Pastille arrondie, teintée de la couleur de la catégorie, avec son icône dessus.
pub(crate) fn category_chip(painter: &egui::Painter, center: Pos2, category: Category) {
    let color = style::category_color(category);
    let rect = Rect::from_center_size(center, Vec2::splat(CHIP));
    painter.rect_filled(rect, 5.0, style::translucent(color, 48));
    icons::paint(painter, rect.shrink(3.0), icons::category(category), color);
}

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
    /// Liste des plus gros fichiers du type sélectionné.
    pub list: FileList,
    /// Rectangles du dernier affichage (tests) : lignes de types, lignes de fichiers.
    pub(crate) type_rects: Vec<(TypeFilter, Rect)>,
    /// Texte cherché dans les catégories et les extensions.
    pub search: String,
}

impl Default for TypesView {
    fn default() -> TypesView {
        TypesView {
            scope: NodeId::ROOT,
            stats: None,
            expanded: HashSet::new(),
            selected: None,
            files: None,
            list: FileList::default(),
            type_rects: Vec::new(),
            search: String::new(),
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
        self.list.selected = None;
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

    /// Ligne du type choisi, même si la recherche ou une catégorie repliée la cache.
    fn selected_row(&self) -> Option<TypeRow> {
        let selected = self.selected.as_ref()?;
        let stats = self.stats.as_ref()?;
        stats.categories.iter().find_map(|cat| {
            if *selected == TypeFilter::Category(cat.category) {
                return Some(TypeRow {
                    filter: selected.clone(),
                    category: cat.category,
                    label: cat.category.label().to_string(),
                    total: cat.total,
                    category_row: true,
                    expanded: false,
                });
            }
            cat.extensions
                .iter()
                .find(|ext| *selected == TypeFilter::Extension(ext.extension.clone()))
                .map(|ext| TypeRow {
                    filter: selected.clone(),
                    category: cat.category,
                    label: ext
                        .extension
                        .as_deref()
                        .map_or_else(|| text::NO_EXTENSION.get().to_string(), |e| format!(".{e}")),
                    total: ext.total,
                    category_row: false,
                    expanded: false,
                })
        })
    }

    /// Lignes affichées. Avec une recherche : les catégories dont le nom correspond (avec
    /// leurs extensions si elles sont dépliées), et les extensions qui correspondent, sous
    /// leur catégorie dépliée d'office.
    fn rows(&self) -> Vec<TypeRow> {
        let Some(stats) = &self.stats else {
            return Vec::new();
        };
        let query = self.search.trim().to_lowercase();
        let mut rows = Vec::new();
        for cat in &stats.categories {
            let label = cat.category.label();
            let category_match = query.is_empty() || label.to_lowercase().contains(&query);
            let extensions: Vec<TypeRow> = cat
                .extensions
                .iter()
                .map(|ext| TypeRow {
                    filter: TypeFilter::Extension(ext.extension.clone()),
                    category: cat.category,
                    label: ext
                        .extension
                        .as_deref()
                        .map_or_else(|| text::NO_EXTENSION.get().to_string(), |e| format!(".{e}")),
                    total: ext.total,
                    category_row: false,
                    expanded: false,
                })
                .filter(|row| category_match || row.label.to_lowercase().contains(&query))
                .collect();
            if extensions.is_empty() && !category_match {
                continue;
            }
            let expanded = self.expanded.contains(&cat.category) || !category_match;
            rows.push(TypeRow {
                filter: TypeFilter::Category(cat.category),
                category: cat.category,
                label: label.to_string(),
                total: cat.total,
                category_row: true,
                expanded,
            });
            if expanded {
                rows.extend(extensions);
            }
        }
        rows
    }

    /// Dessine l'onglet. Pendant un scan (`menu.busy()`), les statistiques ne sont pas calculées.
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        tree: &Tree,
        opts: DisplayOptions,
        menu: MenuState,
        actions: &mut Vec<ViewAction>,
    ) {
        self.type_rects.clear();
        if menu.busy() {
            empty_state(
                ui,
                Icon::Clock,
                text::GUI_EMPTY_SCANNING.get(),
                Some(text::GUI_TYPES_WAIT.get()),
            );
            return;
        }
        self.check_scope(tree);
        if self.stats.is_none() {
            self.stats = Some(type_stats(tree, self.scope, opts.basis));
        }
        // Pas de panneau vide : la plus grosse catégorie est choisie d'office.
        if self.selected.is_none() {
            self.selected = self
                .stats
                .as_ref()
                .and_then(|s| s.categories.first())
                .map(|c| TypeFilter::Category(c.category));
            self.files = None;
        }
        if self.files.is_none() {
            self.files = self.selected.as_ref().map(|filter| {
                largest_files_of_type(tree, self.scope, filter, FILES_SHOWN, opts.basis)
            });
        }

        row(ui, FIELD, |ui| {
            let search = egui::TextEdit::singleline(&mut self.search)
                .hint_text(text::GUI_TYPES_SEARCH.get())
                .desired_width(SEARCH_WIDTH);
            ui.add(field(search));
            if let Some(stats) = &self.stats {
                ui.label(
                    egui::RichText::new(format!(
                        "{} {} {} {}",
                        format_size(stats.total.size(opts.basis), opts.units),
                        text::GUI_TYPES_SPREAD.get(),
                        stats.categories.len(),
                        text::plural(
                            stats.categories.len() as u64,
                            &text::TYPE_ONE,
                            &text::GUI_TYPES_COUNT
                        )
                    ))
                    .weak(),
                );
            }
            // Le chemin de l'analyse est dans la ligne de résumé : seul un sous-dossier
            // est rappelé ici.
            if self.scope != NodeId::ROOT {
                ui.label(text::GUI_TYPES_SCOPE.get());
                let path = tree.path(self.scope);
                let color = ui.visuals().strong_text_color();
                let button = egui::WidgetText::from(text::GUI_TYPES_WHOLE.get()).into_galley(
                    ui,
                    Some(egui::TextWrapMode::Extend),
                    f32::INFINITY,
                    egui::TextStyle::Button,
                );
                let room = ui.available_width() - button.size().x - 32.0;
                elided_label(ui, &path.to_string_lossy(), color, room);
                if icons::plain(ui, text::GUI_TYPES_WHOLE.get()).clicked() {
                    self.set_scope(NodeId::ROOT);
                }
            }
        });
        if self.stats.as_ref().is_some_and(|s| s.categories.is_empty()) {
            empty_state(ui, Icon::Grid, text::GUI_TYPES_NONE.get(), None);
            return;
        }
        ui.add_space(8.0);
        self.distribution_bar(ui, opts);
        ui.add_space(8.0);

        let total_width = ui.available_width();
        let roomy = TYPE_NAME_MIN + TYPE_COLUMNS.iter().sum::<f32>() + FILES_MIN_WIDTH;
        let columns = if total_width >= roomy {
            TYPE_COLUMNS
        } else {
            NARROW_COLUMNS
        };
        let numbers: f32 = columns.iter().sum();
        let left_width = (total_width * 0.55)
            .max(TYPE_NAME_MIN + numbers)
            .min((total_width - FILES_MIN_WIDTH).max(TYPE_NAME_SHORT + numbers));
        let height = ui.available_height();
        ui.horizontal_top(|ui| {
            // Disposition verticale explicite : sinon la zone hérite de la disposition
            // horizontale du parent et la liste se place à côté de l'en-tête (largeur nulle).
            ui.allocate_ui_with_layout(
                Vec2::new(left_width, height),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_width(left_width);
                    self.types_table(ui, &columns, opts);
                },
            );
            ui.separator();
            ui.vertical(|ui| self.files_list(ui, tree, opts, menu, actions));
        });
    }

    /// Barre empilée : une portion colorée par catégorie, proportionnelle à sa taille.
    /// Survol : nom et taille ; clic : sélectionne la catégorie.
    fn distribution_bar(&mut self, ui: &mut egui::Ui, opts: DisplayOptions) {
        let Some(stats) = &self.stats else { return };
        let whole = stats.total.size(opts.basis);
        let (rect, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 10.0), Sense::hover());
        let track = Palette::of(ui).neutral_soft;
        ui.painter().rect_filled(rect, 5.0, track);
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
                segment.shrink2(Vec2::new(1.0, 0.0)),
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
                self.list.selected = None;
                self.files = None;
            }
            response.on_hover_text(format!(
                "{}\n{} · {} {}",
                category.label(),
                format_size(total.size(opts.basis), opts.units),
                format_percent(total.size(opts.basis), whole),
                text::GUI_TYPES_SHARE_TOOLTIP.get()
            ));
        }
    }

    fn types_table(&mut self, ui: &mut egui::Ui, columns: &[f32; 3], opts: DisplayOptions) {
        let rows = self.rows();
        let whole = self.stats.as_ref().map_or(0, |s| s.total.size(opts.basis));
        let numbers: f32 = columns.iter().sum();
        let name_width = (ui.available_width() - numbers).max(TYPE_NAME_SHORT);
        let size_label = match opts.basis {
            SizeKind::Logical => text::GUI_COL_SIZE.get(),
            SizeKind::Allocated => text::GUI_COL_ALLOCATED.get(),
        };
        header(
            ui,
            name_width,
            &[
                size_label,
                text::GUI_COL_SHARE.get(),
                text::GUI_COL_FILES.get(),
            ],
            columns,
            text::GUI_COL_TYPE.get(),
        );
        egui::ScrollArea::vertical()
            .id_salt("types-table")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for row in &rows {
                    self.type_row(ui, row, name_width, columns, whole, opts);
                }
                follow_focus(ui);
            });
    }

    fn type_row(
        &mut self,
        ui: &mut egui::Ui,
        row: &TypeRow,
        name_width: f32,
        columns: &[f32; 3],
        whole: u64,
        opts: DisplayOptions,
    ) {
        let (rect, response) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW_HEIGHT), Sense::click());
        self.type_rects.push((row.filter.clone(), rect));
        let visuals = ui.visuals().clone();
        let painter = ui.painter_at(rect);
        let selected = self.selected.as_ref() == Some(&row.filter);
        row_background(&painter, rect, selected, response.hovered(), &visuals);
        let color = visuals.text_color();
        let font = FontId::proportional(style::BODY_SIZE);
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
            category_chip(
                &name_painter,
                Pos2::new(text_x + CHIP / 2.0, rect.center().y),
                row.category,
            );
            text_x += CHIP + 8.0;
        }
        let room = name_cell.right() - text_x - 4.0;
        let shown = elide_label(&painter, &row.label, &font, room);
        whole_on_hover(&response, &shown, &row.label);
        name_painter.text(
            Pos2::new(text_x, rect.center().y),
            Align2::LEFT_CENTER,
            shown,
            font.clone(),
            color,
        );
        let size = row.total.size(opts.basis);
        let values = [
            format_size(size, opts.units),
            format_percent(size, whole),
            format::count(row.total.files),
        ];
        let mut x = name_cell.right();
        for (i, value) in values.iter().enumerate() {
            let cell = Rect::from_min_size(
                Pos2::new(x, rect.top()),
                Vec2::new(columns[i], rect.height()),
            );
            x += columns[i];
            let (pos, align) = if i == 1 {
                let alpha = if row.category_row { 255 } else { 140 };
                percent_bar(
                    &painter,
                    cell,
                    size,
                    whole,
                    Palette::of(ui),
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
            self.list.selected = None;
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
        menu: MenuState,
        actions: &mut Vec<ViewAction>,
    ) {
        let Some(files) = self.files.clone() else {
            ui.add_space(12.0);
            ui.label(text::GUI_TYPES_PICK.get());
            return;
        };
        // En-tête : pastille, nom et taille du type choisi, puis le titre de la liste.
        let title = self.selected_row();
        ui.horizontal(|ui| {
            ui.set_min_height(28.0);
            if let Some(row) = &title {
                let (chip, _) = ui.allocate_exact_size(Vec2::splat(CHIP), Sense::hover());
                category_chip(ui.painter(), chip.center(), row.category);
                ui.label(egui::RichText::new(&row.label).semibold());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(format_size(row.total.size(opts.basis), opts.units));
                });
            }
        });
        ui.label(
            egui::RichText::new(format!(
                "{} ({})",
                text::GUI_TYPES_FILES_TITLE.get(),
                format::count(files.len() as u64)
            ))
            .small()
            .weak(),
        );
        if files.is_empty() {
            empty_state(ui, Icon::File, text::GUI_TYPES_EMPTY.get(), None);
            return;
        }
        self.list
            .show(ui, "types-files", tree, &files, opts, menu, actions);
    }
}
