//! Vue arborescente paresseuse : seules les lignes des dossiers dépliés sont construites
//! (et triées), et seules les lignes visibles à l'écran sont dessinées.

use std::collections::HashSet;
use std::time::{Duration, Instant};

use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Sense, Shape, Stroke, Vec2};
use scandisk_core::analysis::{self, SizeKind};
use scandisk_core::cleanup::{self, Shortcut};
use scandisk_core::export::flag_labels;
use scandisk_core::filter::now_secs;
use scandisk_core::programs::ProgramList;
use scandisk_core::system_items;
use scandisk_core::units::format_percent;
use scandisk_core::{NodeFlags, NodeId, Tree, UnitSystem, format_size, text};

use crate::file_list::row_background;
use crate::fonts::Weight;
use crate::format;
use crate::icons::{self, Icon};
use crate::palette::Palette;
use crate::style;
use crate::widgets::{elide, gauge, item_menu};
use scandisk_core::categories::category_of;

/// Hauteur d'une ligne, en points.
pub(crate) const ROW_HEIGHT: f32 = 27.0;
/// Hauteur de l'en-tête d'un tableau.
pub(crate) const HEADER_HEIGHT: f32 = 35.0;
/// Décalage par niveau de profondeur.
pub(crate) const INDENT: f32 = 16.0;
/// Pendant un scan, fréquence de reconstruction des lignes (les tailles changent).
const LIVE_REBUILD: Duration = Duration::from_millis(400);
/// Largeur minimale de la colonne « Nom ».
const NAME_MIN_WIDTH: f32 = 160.0;
/// Largeur du nom en dessous de laquelle la barre du pourcentage raccourcit : « Téléchargements »
/// reste entier.
const NAME_WHOLE: f32 = 180.0;
/// Colonne du pourcentage quand la place manque : sa barre est plus courte.
const PERCENT_NARROW: f32 = 112.0;
/// La même sans sa barre : la valeur et le tri restent là dans la plus petite fenêtre.
const PERCENT_LEAST: f32 = 64.0;
/// Largeur du tableau réduit à un nom court, à la taille et au pourcentage.
pub(crate) const TABLE_MIN: f32 = 120.0 + 92.0 + PERCENT_LEAST;
/// Largeur du nom quand même `TABLE_MIN` ne tient pas.
const NAME_LEAST: f32 = 38.0;

/// Colonnes du tableau, dans l'ordre d'affichage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Column {
    Name,
    Size,
    Allocated,
    Online,
    Percent,
    Files,
    Dirs,
    Modified,
}

const COLUMNS: [(Column, &text::Tr, f32); 8] = [
    (Column::Name, &text::GUI_COL_NAME, 0.0),
    (Column::Size, &text::GUI_COL_SIZE, 92.0),
    (Column::Allocated, &text::GUI_COL_ALLOCATED, 92.0),
    (Column::Online, &text::GUI_COL_ONLINE, 92.0),
    (Column::Percent, &text::GUI_COL_PERCENT, 136.0),
    (Column::Files, &text::GUI_COL_FILES, 82.0),
    (Column::Dirs, &text::GUI_COL_DIRS, 76.0),
    (Column::Modified, &text::GUI_COL_MODIFIED, 112.0),
];
/// Colonnes secondaires, ajoutées dans cet ordre tant que le nom garde `NAME_COMFORT` :
/// rien n'est coupé sur un écran de 1366 px, et tout est visible sur un grand écran.
/// La date n'est masquée que si le nom n'a plus `NAME_MIN_WIDTH`. « En ligne » n'existe que
/// si l'analyse contient des fichiers en ligne uniquement.
const OPTIONAL: [Column; 3] = [Column::Files, Column::Allocated, Column::Dirs];
const NAME_COMFORT: f32 = 320.0;
/// Place gardée au nom d'un dossier profond, avant de réduire son décalage.
const NAME_KEPT: f32 = 50.0;
/// Place qu'un nom garde à côté de ses pastilles.
const NAME_BESIDE_BADGES: f32 = 80.0;

/// Largeur où le tableau a ses colonnes obligatoires et un nom de `NAME_COMFORT`.
pub(crate) fn comfortable_width() -> f32 {
    NAME_COMFORT
        + COLUMNS
            .iter()
            .filter(|(column, _, _)| {
                ![Column::Name, Column::Online].contains(column) && !OPTIONAL.contains(column)
            })
            .map(|(_, _, width)| width)
            .sum::<f32>()
}

/// Réglages d'affichage partagés avec le reste de l'application.
#[derive(Debug, Clone, Copy)]
pub struct DisplayOptions {
    pub units: UnitSystem,
    /// Taille de référence pour les pourcentages.
    pub basis: SizeKind,
}

#[derive(Clone, Copy)]
pub(crate) enum MenuState<'a> {
    Scanning,
    Snapshot,
    Local,
    /// Comme `Local`, avec les programmes installés sur ce poste.
    LocalWithPrograms(&'a ProgramList),
}

impl MenuState<'_> {
    pub(crate) fn busy(self) -> bool {
        matches!(self, Self::Scanning)
    }

    /// Mise à la corbeille proposée : analyse en direct, ni la racine, ni un élément vu à
    /// travers un lien suivi (il est ailleurs sur le disque), ni un élément système
    /// protégé (voir [`protected`]), ni un élément dont le chemin réel est inconnu.
    pub(crate) fn can_trash(self, tree: &Tree, id: NodeId) -> bool {
        self.live()
            && id != NodeId::ROOT
            && !tree.under_link(id)
            && tree.real_path(id).is_some()
            && !protected(tree, id)
    }

    /// Analyse en direct (ni rouverte, ni en cours) : on peut agir sur le disque.
    pub(crate) fn live(self) -> bool {
        matches!(self, Self::Local | Self::LocalWithPrograms(_))
    }

    /// Programmes installés dans le dossier `id` ou au-dessus, le plus précis d'abord, avec leur
    /// rang dans la liste.
    fn programs_at(self, tree: &Tree, id: NodeId) -> Vec<(usize, String)> {
        let (Self::LocalWithPrograms(list), Some(real)) = (self, tree.real_path(id)) else {
            return Vec::new();
        };
        let found = list.at(&real).into_iter();
        found
            .filter_map(|program| {
                let index = list.programs.iter().position(|p| p.id == program.id)?;
                Some((index, program.name.clone()))
            })
            .collect()
    }

    /// Raccourcis vers les outils de Windows (D9) : seulement sous Windows, et pas sur
    /// une analyse rouverte, qui peut venir d'un autre poste.
    pub(crate) fn shortcuts(self) -> bool {
        cfg!(windows) && !matches!(self, Self::Snapshot)
    }
}

/// Format d'export proposé dans le menu contextuel et l'écran « Rapports ».
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReportFormat {
    Pdf,
    Html,
    Csv,
    Json,
}

impl ReportFormat {
    pub const ALL: [(ReportFormat, &'static text::Tr); 4] = [
        (ReportFormat::Pdf, &text::GUI_EXPORT_FORMAT_PDF),
        (ReportFormat::Html, &text::GUI_EXPORT_FORMAT_HTML),
        (ReportFormat::Csv, &text::GUI_EXPORT_FORMAT_CSV),
        (ReportFormat::Json, &text::GUI_EXPORT_FORMAT_JSON),
    ];
}

/// Action demandée depuis le menu contextuel, traitée par l'application.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewAction {
    Reveal(NodeId),
    CopyPath(NodeId),
    /// Copie la liste des éléments inaccessibles.
    CopyUnread,
    Rescan(NodeId),
    Trash(NodeId),
    /// Ouvre l'arborescence sur cet élément (depuis l'onglet des types).
    ShowInTree(NodeId),
    /// Affiche la répartition par type de ce dossier.
    TypesOf(NodeId),
    /// Exporte cette arborescence seule (le dossier et tout son contenu).
    Export(NodeId, ReportFormat),
    /// Raccourci vers un outil de Windows pour cet élément.
    Shortcut(NodeId, Shortcut),
    /// Désinstaller ce programme (rang dans la liste des programmes installés).
    Uninstall(usize),
}

/// Ligne affichée.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Row {
    pub id: NodeId,
    pub depth: u16,
    pub has_children: bool,
    pub expanded: bool,
}

/// État de la vue : dossiers dépliés, sélection, tri et lignes construites.
pub struct TreeView {
    expanded: HashSet<NodeId>,
    pub selected: Option<NodeId>,
    pub(crate) sort: Column,
    descending: bool,
    rows: Vec<Row>,
    dirty: bool,
    last_build: Option<Instant>,
    scroll_to: Option<usize>,
    /// Élément à amener à l'écran après la prochaine reconstruction.
    pending_focus: Option<NodeId>,
    viewport: (f32, f32),
    /// Rectangles des lignes visibles et des en-têtes au dernier affichage (tests).
    pub(crate) row_rects: Vec<(NodeId, Rect)>,
    pub(crate) header_rects: Vec<(Column, Rect)>,
    /// Bord gauche des triangles dessinés.
    #[cfg(test)]
    pub(crate) arrows: Vec<(NodeId, f32)>,
    /// Taille en ligne uniquement de chaque nœud (`analysis::online_sizes`), recalculée
    /// avec les lignes ; vide sans fichier en ligne, et la colonne « En ligne » disparaît.
    online: Vec<u64>,
}

impl Default for TreeView {
    fn default() -> TreeView {
        TreeView {
            expanded: HashSet::from([NodeId::ROOT]),
            selected: Some(NodeId::ROOT),
            sort: Column::Size,
            descending: true,
            rows: Vec::new(),
            dirty: true,
            last_build: None,
            scroll_to: None,
            pending_focus: None,
            viewport: (0.0, 0.0),
            row_rects: Vec::new(),
            header_rects: Vec::new(),
            #[cfg(test)]
            arrows: Vec::new(),
            online: Vec::new(),
        }
    }
}

/// Identifiant de l'arbre pour le clavier.
fn tree_focus() -> egui::Id {
    egui::Id::unique("tree-focus")
}

/// Élément dont rien n'est connu : inaccessible, ou laissé de côté (autre disque, dossier du
/// système). Un dossier vraiment vide, lui, a été lu.
pub(crate) fn unread(tree: &Tree, id: NodeId) -> bool {
    let flags = tree.get(id).flags;
    (flags.contains(NodeFlags::ERROR) || flags.contains(NodeFlags::SKIPPED))
        && tree.children(id).next().is_none()
}

/// Ligne grisée : l'élément ne compte pas dans le total. Un sous-volume monté et parcouru, comme
/// `/home`, compte.
fn left_out(flags: NodeFlags) -> bool {
    flags.contains(NodeFlags::SKIPPED)
        || flags.contains(NodeFlags::LINK)
        || flags.contains(NodeFlags::HARDLINK_DUP)
}

/// Explication d'un anneau ou d'une carte sans contenu : dossier non lu, ou dossier vide.
pub(crate) fn nothing_detail(tree: &Tree, id: NodeId) -> (&'static str, &'static str) {
    let flags = tree.get(id).flags;
    if unread(tree, id) && flags.contains(NodeFlags::ERROR) {
        (text::GUI_EMPTY_UNREAD.get(), text::GUI_ERRORS_FOLDER.get())
    } else if unread(tree, id) {
        (
            text::GUI_EMPTY_NOTHING.get(),
            text::GUI_EMPTY_LEFT_OUT.get(),
        )
    } else {
        (
            text::GUI_EMPTY_NOTHING.get(),
            text::GUI_EMPTY_NOTHING_DETAIL.get(),
        )
    }
}

/// Valeur d'un élément dont rien n'est connu.
pub(crate) const UNKNOWN: &str = "—";

/// Enfants triés selon une colonne. Le nom est comparé sans tenir compte de la casse.
/// `online` : tailles en ligne uniquement par nœud (vide s'il n'y en a pas).
pub fn sorted_children(
    tree: &Tree,
    id: NodeId,
    column: Column,
    descending: bool,
    basis: SizeKind,
    online: &[u64],
) -> Vec<NodeId> {
    let mut children: Vec<NodeId> = tree.children(id).collect();
    let name_key = |id: NodeId| tree.get(id).name().to_string_lossy().to_lowercase();
    match column {
        Column::Name => {
            let mut keyed: Vec<(String, NodeId)> =
                children.iter().map(|&c| (name_key(c), c)).collect();
            keyed.sort();
            children = keyed.into_iter().map(|(_, c)| c).collect();
            if descending {
                children.reverse();
            }
            return children;
        }
        _ => {
            let key = |id: NodeId| -> i128 {
                let n = tree.get(id);
                match column {
                    Column::Size => i128::from(n.logical),
                    Column::Allocated => i128::from(n.allocated),
                    Column::Online => i128::from(online_of(online, id)),
                    Column::Percent => i128::from(basis.of(n)),
                    Column::Files => i128::from(n.files),
                    Column::Dirs => i128::from(n.dirs),
                    Column::Modified => i128::from(n.modified),
                    Column::Name => 0,
                }
            };
            children.sort_by(|&a, &b| {
                let ord = key(a).cmp(&key(b));
                let ord = if descending { ord.reverse() } else { ord };
                ord.then_with(|| tree.get(a).name().cmp(tree.get(b).name()))
            });
        }
    }
    children
}

impl TreeView {
    /// Force la reconstruction des lignes au prochain affichage.
    pub fn invalidate(&mut self) {
        self.dirty = true;
    }

    /// Oublie un nœud retiré de l'arbre.
    pub fn forget(&mut self, id: NodeId) {
        self.expanded.remove(&id);
        if self.selected == Some(id) {
            self.selected = None;
        }
        self.dirty = true;
    }

    /// Déplie les ancêtres d'un élément, le sélectionne et le fait défiler à l'écran.
    pub fn focus(&mut self, tree: &Tree, id: NodeId) {
        let mut current = tree.get(id).parent();
        while let Some(parent) = current {
            self.expanded.insert(parent);
            current = tree.get(parent).parent();
        }
        self.selected = Some(id);
        self.pending_focus = Some(id);
        self.dirty = true;
    }

    #[cfg(test)]
    pub fn rows(&self) -> &[Row] {
        &self.rows
    }

    /// Reconstruit les lignes si nécessaire (`live` : scan en cours, tailles mouvantes).
    pub fn refresh(&mut self, tree: &Tree, live: bool, basis: SizeKind) {
        let stale = live && self.last_build.is_none_or(|t| t.elapsed() >= LIVE_REBUILD);
        if self.dirty || stale {
            self.build(tree, basis);
        }
    }

    fn build(&mut self, tree: &Tree, basis: SizeKind) {
        self.rows.clear();
        self.online = analysis::online_sizes(tree);
        if self.online.is_empty() && self.sort == Column::Online {
            self.sort = Column::Size;
            self.descending = true;
        }
        let mut stack = vec![(NodeId::ROOT, 0u16)];
        while let Some((id, depth)) = stack.pop() {
            let has_children = tree.children(id).next().is_some();
            let expanded = has_children && self.expanded.contains(&id);
            self.rows.push(Row {
                id,
                depth,
                has_children,
                expanded,
            });
            if expanded {
                let children =
                    sorted_children(tree, id, self.sort, self.descending, basis, &self.online);
                stack.extend(
                    children
                        .into_iter()
                        .rev()
                        .map(|c| (c, depth.saturating_add(1))),
                );
            }
        }
        self.dirty = false;
        self.last_build = Some(Instant::now());
        if let Some(target) = self.pending_focus.take() {
            self.scroll_to = self.rows.iter().position(|r| r.id == target);
        }
    }

    fn toggle(&mut self, id: NodeId) {
        if !self.expanded.remove(&id) {
            self.expanded.insert(id);
        }
        self.dirty = true;
    }

    fn set_sort(&mut self, column: Column) {
        if self.sort == column {
            self.descending = !self.descending;
        } else {
            self.sort = column;
            // Les tailles et nombres se lisent du plus grand au plus petit ; le nom de A à Z.
            self.descending = column != Column::Name;
        }
        self.dirty = true;
    }

    /// Dessine l'en-tête et les lignes. `menu.busy()` : un scan tourne (pas de modification).
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        tree: &Tree,
        opts: DisplayOptions,
        menu: MenuState,
        blocked: bool,
        actions: &mut Vec<ViewAction>,
    ) {
        if self.keyboard(ui.ctx(), blocked) {
            self.handle_keys(ui, tree);
        }
        let area = ui.available_rect_before_wrap();
        self.row_rects.clear();
        self.header_rects.clear();
        #[cfg(test)]
        self.arrows.clear();
        let widths = column_widths(ui.available_width(), !self.online.is_empty());
        self.header(ui, &widths);

        let mut scroll = egui::ScrollArea::vertical()
            .id_salt("tree-rows")
            .auto_shrink([false, false]);
        if let Some(index) = self.scroll_to.take() {
            let (offset, height) = self.viewport;
            let top = index as f32 * ROW_HEIGHT;
            if top < offset {
                scroll = scroll.vertical_scroll_offset(top);
            } else if top + ROW_HEIGHT > offset + height {
                scroll = scroll.vertical_scroll_offset(top + ROW_HEIGHT - height);
            }
        }
        ui.spacing_mut().item_spacing.y = 0.0;
        let total = self.rows.len();
        let output = scroll.show_rows(ui, ROW_HEIGHT, total, |ui, range| {
            for index in range {
                if let Some(&row) = self.rows.get(index) {
                    self.row(ui, tree, row, &widths, opts, menu, actions);
                }
            }
        });
        self.viewport = (output.state.clamped_offset().y, output.inner_rect.height());

        // Un seul arrêt de Tab pour tout l'arbre : la ligne choisie, ou la liste si cette ligne
        // n'est pas à l'écran.
        let rows = output.inner_rect;
        let chosen = self.selected.and_then(|id| {
            let row = self.row_rects.iter().find(|(row, _)| *row == id)?;
            Some((id, row.1.intersect(rows)))
        });
        let rect = chosen
            .map(|(_, rect)| rect)
            .filter(|rect| rect.is_positive())
            .unwrap_or(area);
        let focus = ui.interact(rect, tree_focus(), Sense::focusable_noninteractive());
        if let Some((id, _)) = chosen {
            item_menu(&focus, |ui| {
                context_menu(ui, id, tree.get(id).is_dir(), true, tree, menu, actions);
            });
        }
    }

    /// L'arbre prend le clavier quand rien d'autre ne l'a, sauf derrière un dialogue ou un menu
    /// (`blocked`). Vrai s'il l'a.
    fn keyboard(&self, ctx: &egui::Context, blocked: bool) -> bool {
        let id = tree_focus();
        let (tab, arrow) = ctx.input(|input| {
            let arrows = [
                egui::Key::ArrowUp,
                egui::Key::ArrowDown,
                egui::Key::ArrowLeft,
                egui::Key::ArrowRight,
            ];
            let arrow = arrows.into_iter().any(|key| input.key_pressed(key));
            (input.key_pressed(egui::Key::Tab), arrow)
        });
        ctx.memory_mut(|memory| {
            let focused = memory.focused();
            if blocked {
                memory.surrender_focus(id);
                return false;
            }
            if focused.is_none() && !tab {
                memory.request_focus(id);
            }
            if !memory.has_focus(id) {
                return false;
            }
            let arrows = egui::EventFilter {
                horizontal_arrows: true,
                vertical_arrows: true,
                ..Default::default()
            };
            memory.set_focus_lock_filter(id, arrows);
            // Ce filtre ne vaut qu'à l'image suivante : une flèche arrivée avec le clavier
            // changerait sinon d'élément.
            if arrow {
                memory.move_focus(egui::FocusDirection::None);
            }
            focused == Some(id) || focused.is_none()
        })
    }

    fn header(&mut self, ui: &mut egui::Ui, widths: &[f32; 8]) {
        let (rect, _) = ui.allocate_exact_size(
            Vec2::new(ui.available_width(), HEADER_HEIGHT),
            Sense::hover(),
        );
        ui.add_space(4.0);
        let painter = ui.painter_at(rect);
        let visuals = ui.visuals().clone();
        painter.hline(
            rect.x_range(),
            rect.bottom() - 0.5,
            visuals.widgets.noninteractive.bg_stroke,
        );
        let mut x = rect.left();
        for (i, (column, label, _)) in COLUMNS.iter().enumerate() {
            if widths[i] == 0.0 {
                continue;
            }
            let cell = Rect::from_min_size(
                Pos2::new(x, rect.top()),
                Vec2::new(widths[i], rect.height()),
            );
            self.header_rects.push((*column, cell));
            let mut response = ui.interact(cell, ui.scope_id().with(("header", i)), Sense::click());
            let mut label = label.get();
            if *column == Column::Percent && widths[i] < PERCENT_NARROW {
                response = response.on_hover_text(label);
                label = "%";
            }
            if response.hovered() {
                let lit = cell.shrink2(Vec2::new(0.0, 4.0));
                painter.rect_filled(lit, 6.0, visuals.widgets.hovered.weak_bg_fill);
            }
            if response.clicked() {
                self.set_sort(*column);
            }
            // La flèche de tri est dessinée (pas de glyphe : toutes les polices
            // système ne l'ont pas, notamment sous Windows).
            let sorted = self.sort == *column;
            let arrow_room = if sorted { 14.0 } else { 0.0 };
            let (pos, align) = if *column == Column::Name {
                (
                    Pos2::new(cell.left() + 8.0, cell.center().y),
                    Align2::LEFT_CENTER,
                )
            } else {
                (
                    Pos2::new(cell.right() - 6.0 - arrow_room, cell.center().y),
                    Align2::RIGHT_CENTER,
                )
            };
            let (color, weight) = if sorted {
                (visuals.text_color(), Weight::SemiBold)
            } else {
                (visuals.weak_text_color(), Weight::Medium)
            };
            let font = weight.font(style::SMALL_SIZE);
            let text_rect = painter
                .with_clip_rect(cell)
                .text(pos, align, label, font, color);
            if sorted {
                let x = if *column == Column::Name {
                    text_rect.right() + 10.0
                } else {
                    cell.right() - 12.0
                };
                painter.add(sort_arrow(
                    Pos2::new(x, cell.center().y),
                    self.descending,
                    color,
                ));
            }
            x += widths[i];
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn row(
        &mut self,
        ui: &mut egui::Ui,
        tree: &Tree,
        row: Row,
        widths: &[f32; 8],
        opts: DisplayOptions,
        menu: MenuState,
        actions: &mut Vec<ViewAction>,
    ) {
        let (rect, response) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW_HEIGHT), Sense::CLICK);
        self.row_rects.push((row.id, rect));
        let node = tree.get(row.id);
        let visuals = ui.visuals().clone();
        let painter = ui.painter_at(rect);
        let selected = self.selected == Some(row.id);
        row_background(&painter, rect, selected, response.hovered(), &visuals);
        let palette = Palette::from(&visuals);
        let muted = visuals.weak_text_color();
        let color = if left_out(node.flags) && !selected {
            muted
        } else {
            visuals.text_color()
        };
        let font = FontId::proportional(style::BODY_SIZE);
        let name_font = if selected {
            Weight::Medium.font(style::BODY_SIZE)
        } else {
            font.clone()
        };

        // Colonne « Nom » : indentation, triangle, icône, nom et pastilles.
        let name_cell = Rect::from_min_size(rect.min, Vec2::new(widths[0], rect.height()));
        // Dossier profond dans une colonne étroite : le décalage s'arrête là où le triangle,
        // l'icône et le début du nom tiennent encore.
        let deepest = (widths[0] - 6.0 - INDENT - 22.0 - NAME_KEPT).max(0.0);
        let indent = (f32::from(row.depth) * INDENT).min(deepest);
        let arrow_x = name_cell.left() + 6.0 + indent;
        #[cfg(test)]
        self.arrows.push((row.id, arrow_x));
        if row.has_children {
            painter.add(triangle(
                Pos2::new(arrow_x + 5.0, rect.center().y),
                row.expanded,
                color,
            ));
        }
        let (icon, icon_color) = if node.flags.contains(NodeFlags::LINK) {
            (Icon::Link, ui.visuals().weak_text_color())
        } else if node.is_dir() {
            (Icon::Folder, palette.accent_ink)
        } else {
            (
                icons::category(category_of(tree, row.id)),
                ui.visuals().weak_text_color(),
            )
        };
        let name = if row.id == NodeId::ROOT {
            tree.root_path().to_string_lossy().into_owned()
        } else {
            node.name().to_string_lossy().into_owned()
        };
        let name_painter = painter.with_clip_rect(name_cell.shrink2(Vec2::new(2.0, 0.0)));
        let text_x = arrow_x + INDENT;
        icons::paint(
            &name_painter,
            Rect::from_min_size(
                Pos2::new(text_x, rect.center().y - icons::SIZE / 2.0),
                Vec2::splat(icons::SIZE),
            ),
            icon,
            icon_color,
        );
        // Un nom trop long laisse leur place aux pastilles, tant qu'il lui en reste assez.
        let badges = badges(node, row.id);
        let badges_width: f32 = badges
            .iter()
            .map(|(label, _)| badge_width(&name_painter, label) + 6.0)
            .sum();
        let room = name_painter.clip_rect().right() - (text_x + 22.0) - 4.0;
        let beside = room - badges_width - 4.0;
        let room = if badges_width > 0.0 && beside >= NAME_BESIDE_BADGES {
            beside
        } else {
            room
        };
        let name_rect = name_painter.text(
            Pos2::new(text_x + 22.0, rect.center().y),
            Align2::LEFT_CENTER,
            elide(&name_painter, &name, &name_font, room),
            name_font,
            color,
        );
        let mut badge_x = name_rect.right() + 8.0;
        for (label, tone) in badges {
            // Une pastille coupée par la colonne suivante se lirait mal : elle est omise.
            if badge_x + badge_width(&name_painter, label) > name_painter.clip_rect().right() {
                break;
            }
            badge_x += badge(
                &name_painter,
                Pos2::new(badge_x, rect.center().y),
                label,
                tone,
                &visuals,
            ) + 6.0;
        }

        // Colonnes numériques.
        let parent_size = node
            .parent()
            .map_or(opts.basis.of(node), |p| opts.basis.of(tree.get(p)));
        let (files, dirs) = if node.is_dir() {
            (
                format::count(u64::from(node.files)),
                format::count(u64::from(node.dirs)),
            )
        } else {
            (String::new(), String::new())
        };
        let now = now_secs();
        let unread = unread(tree, row.id);
        let mut x = name_cell.right();
        for (i, (column, _, _)) in COLUMNS.iter().enumerate().skip(1) {
            if widths[i] == 0.0 {
                continue;
            }
            let cell = Rect::from_min_size(
                Pos2::new(x, rect.top()),
                Vec2::new(widths[i], rect.height()),
            );
            x += widths[i];
            let value = match column {
                _ if unread => UNKNOWN.to_owned(),
                Column::Size => format_size(node.logical, opts.units),
                Column::Allocated => format_size(node.allocated, opts.units),
                Column::Online => format_size(online_of(&self.online, row.id), opts.units),
                Column::Percent => {
                    percent_bar(
                        &painter,
                        cell,
                        opts.basis.of(node),
                        parent_size,
                        palette,
                        palette.gauge,
                    );
                    format_percent(opts.basis.of(node), parent_size)
                }
                Column::Files => files.clone(),
                Column::Dirs => dirs.clone(),
                Column::Modified => format::relative_date(node.modified_secs(), now),
                Column::Name => String::new(),
            };
            // Toutes les valeurs sont alignées à droite (le pourcentage aussi, après sa barre).
            let (pos, align) = (
                Pos2::new(cell.right() - 6.0, cell.center().y),
                Align2::RIGHT_CENTER,
            );
            // Les valeurs nulles (dossiers vides, liens) s'effacent pour alléger la lecture.
            let empty = match column {
                Column::Size | Column::Percent => node.logical == 0,
                Column::Allocated => node.allocated == 0,
                Column::Online => online_of(&self.online, row.id) == 0,
                _ => unread,
            };
            // La taille d'abord : les autres valeurs sont plus discrètes.
            let quiet = !matches!(column, Column::Size | Column::Allocated);
            let cell_color = if (empty || quiet) && !selected {
                muted
            } else {
                color
            };
            painter
                .with_clip_rect(cell)
                .text(pos, align, value, font.clone(), cell_color);
        }

        // Interactions.
        let on_arrow = response
            .interact_pointer_pos()
            .is_some_and(|p| p.x >= arrow_x - 2.0 && p.x < arrow_x + INDENT);
        if response.clicked() || response.secondary_clicked() {
            self.selected = Some(row.id);
        }
        if row.has_children
            && ((response.clicked() && on_arrow) || (response.double_clicked() && !on_arrow))
        {
            self.toggle(row.id);
        }
        let response = if response.hovered() {
            response.on_hover_text(row_tooltip(tree, row.id))
        } else {
            response
        };
        response.context_menu(|ui| {
            self.selected = Some(row.id);
            context_menu(ui, row.id, node.is_dir(), true, tree, menu, actions);
        });
    }

    /// Navigation au clavier : ↑ ↓ pour la sélection, ← → pour replier / déplier,
    /// Entrée pour basculer.
    fn handle_keys(&mut self, ui: &egui::Ui, tree: &Tree) {
        if self.rows.is_empty() {
            return;
        }
        let index = self
            .selected
            .and_then(|id| self.rows.iter().position(|r| r.id == id))
            .unwrap_or(0);
        let row = self.rows[index];
        let (up, down, left, right, enter) = ui.input(|i| {
            (
                i.key_pressed(egui::Key::ArrowUp),
                i.key_pressed(egui::Key::ArrowDown),
                i.key_pressed(egui::Key::ArrowLeft),
                i.key_pressed(egui::Key::ArrowRight),
                i.key_pressed(egui::Key::Enter),
            )
        });
        let mut target = None;
        if up {
            target = Some(index.saturating_sub(1));
        } else if down {
            target = Some((index + 1).min(self.rows.len() - 1));
        } else if left {
            if row.expanded {
                self.toggle(row.id);
            } else if let Some(parent) = tree.get(row.id).parent() {
                target = self.rows.iter().position(|r| r.id == parent);
            }
        } else if row.has_children && ((right && !row.expanded) || enter) {
            self.toggle(row.id);
        }
        if let Some(t) = target {
            self.selected = Some(self.rows[t].id);
            self.scroll_to = Some(t);
        }
    }
}

/// Menu contextuel d'un élément, partagé par l'arborescence (`in_tree`) et l'onglet
/// des types de fichiers.
pub(crate) fn context_menu(
    ui: &mut egui::Ui,
    id: NodeId,
    is_dir: bool,
    in_tree: bool,
    tree: &Tree,
    menu: MenuState,
    actions: &mut Vec<ViewAction>,
) {
    let path = &tree.path(id);
    if !in_tree && icons::button(ui, Icon::Tree, text::GUI_MENU_SHOW_IN_TREE.get()).clicked() {
        actions.push(ViewAction::ShowInTree(id));
        ui.close();
    }
    if in_tree
        && is_dir
        && icons::button_enabled(ui, !menu.busy(), Icon::Grid, text::GUI_MENU_TYPES_OF.get())
            .clicked()
    {
        actions.push(ViewAction::TypesOf(id));
        ui.close();
    }
    if icons::button(ui, Icon::Reveal, text::GUI_MENU_REVEAL.get()).clicked() {
        actions.push(ViewAction::Reveal(id));
        ui.close();
    }
    if icons::button(ui, Icon::Copy, text::GUI_MENU_COPY.get()).clicked() {
        actions.push(ViewAction::CopyPath(id));
        ui.close();
    }
    if is_dir
        && icons::button_enabled(ui, !menu.busy(), Icon::Refresh, text::GUI_MENU_RESCAN.get())
            .clicked()
    {
        actions.push(ViewAction::Rescan(id));
        ui.close();
    }
    if is_dir {
        ui.add_enabled_ui(!menu.busy(), |ui| {
            ui.menu_button(text::GUI_MENU_EXPORT_TREE.get(), |ui| {
                for (format, label) in ReportFormat::ALL {
                    if ui.button(label.get()).clicked() {
                        actions.push(ViewAction::Export(id, format));
                        ui.close();
                    }
                }
            });
        });
    }
    let programs = if is_dir {
        menu.programs_at(tree, id)
    } else {
        Vec::new()
    };
    uninstall_menu(ui, &programs, actions);
    if let Some(shortcut) = cleanup::shortcut(path).filter(|_| menu.shortcuts()) {
        let icon = match shortcut {
            Shortcut::Uninstall => Icon::Settings,
            Shortcut::DiskCleanup => Icon::Drive,
            Shortcut::FreeUpSpace => Icon::Network,
        };
        if programs.is_empty() || shortcut != Shortcut::Uninstall {
            ui.separator();
        }
        if icons::button(ui, icon, shortcut.label()).clicked() {
            actions.push(ViewAction::Shortcut(id, shortcut));
            ui.close();
        }
    }
    if protected(tree, id) {
        return;
    }
    ui.separator();
    let can_trash = menu.can_trash(tree, id);
    if icons::button_enabled(ui, can_trash, Icon::Trash, text::GUI_MENU_TRASH.get()).clicked() {
        actions.push(ViewAction::Trash(id));
        ui.close();
    }
}

/// Désinstallation des programmes d'un dossier : directe s'il n'y en a qu'un.
fn uninstall_menu(ui: &mut egui::Ui, programs: &[(usize, String)], actions: &mut Vec<ViewAction>) {
    if programs.is_empty() {
        return;
    }
    ui.separator();
    if let [(index, name)] = programs {
        let label = text::UNINSTALL_NAMED.fill(name);
        if icons::button(ui, Icon::Package, label).clicked() {
            actions.push(ViewAction::Uninstall(*index));
            ui.close();
        }
        return;
    }
    ui.menu_button(text::UNINSTALL_FROM_FOLDER.get(), |ui| {
        for (index, name) in programs {
            if ui.button(name).clicked() {
                actions.push(ViewAction::Uninstall(*index));
                ui.close();
            }
        }
    });
}

/// Élément système de Windows que le menu ne propose jamais de mettre à la corbeille :
/// la corbeille et son contenu, les dossiers et fichiers du système, reconnus au chemin
/// affiché comme au chemin réel (racine analysée à travers une jonction, un lien
/// symbolique ou un lecteur substitué).
pub(crate) fn protected(tree: &Tree, id: NodeId) -> bool {
    system_items::is_protected(&tree.path(id))
        || tree
            .real_path(id)
            .is_some_and(|real| system_items::is_protected(&real))
}

/// Élément rangé dans un dossier de programmes (Program Files, ProgramData), au chemin
/// affiché comme au chemin réel : la confirmation de mise à la corbeille avertit qu'un
/// programme installé peut cesser de fonctionner.
pub(crate) fn in_program_folder(tree: &Tree, id: NodeId) -> bool {
    system_items::in_program_folder(&tree.path(id))
        || tree
            .real_path(id)
            .is_some_and(|real| system_items::in_program_folder(&real))
}

/// Taille en ligne uniquement d'un nœud (0 sans fichier en ligne).
fn online_of(online: &[u64], id: NodeId) -> u64 {
    online.get(id.index()).copied().unwrap_or(0)
}

/// Largeurs des colonnes : fixes pour les valeurs, le reste pour le nom.
/// Une colonne secondaire masquée a une largeur nulle. `online` : l'analyse contient des
/// fichiers en ligne uniquement, la colonne « En ligne » est affichée.
pub(crate) fn column_widths(available: f32, online: bool) -> [f32; 8] {
    let mut widths = [0.0; 8];
    for (i, (column, _, w)) in COLUMNS.iter().enumerate() {
        if !OPTIONAL.contains(column) && (online || *column != Column::Online) {
            widths[i] = *w;
        }
    }
    // Place insuffisante : barre du pourcentage plus courte, puis dates et « En ligne »
    // masquées, puis pourcentage sans barre.
    for (column, width, name) in [
        (Column::Percent, PERCENT_NARROW, NAME_WHOLE),
        (Column::Modified, 0.0, NAME_MIN_WIDTH),
        (Column::Online, 0.0, NAME_MIN_WIDTH),
        (Column::Percent, PERCENT_LEAST, NAME_MIN_WIDTH),
    ] {
        if available - widths.iter().sum::<f32>() < name {
            widths[column as usize] = width;
        }
    }
    for column in OPTIONAL {
        if let Some(i) = COLUMNS.iter().position(|(c, _, _)| *c == column) {
            let used: f32 = widths.iter().sum();
            if available - used - COLUMNS[i].2 >= NAME_COMFORT {
                widths[i] = COLUMNS[i].2;
            }
        }
    }
    widths[0] = (available - widths.iter().sum::<f32>()).max(NAME_LEAST);
    widths
}

pub(crate) fn triangle(center: Pos2, expanded: bool, color: Color32) -> Shape {
    let s = 4.0;
    let points = if expanded {
        vec![
            Pos2::new(center.x - s, center.y - s / 2.0),
            Pos2::new(center.x + s, center.y - s / 2.0),
            Pos2::new(center.x, center.y + s),
        ]
    } else {
        vec![
            Pos2::new(center.x - s / 2.0, center.y - s),
            Pos2::new(center.x + s, center.y),
            Pos2::new(center.x - s / 2.0, center.y + s),
        ]
    };
    Shape::convex_polygon(points, color, Stroke::NONE)
}

/// Petit triangle de tri : pointe vers le bas pour un ordre décroissant.
pub(crate) fn sort_arrow(center: Pos2, descending: bool, color: Color32) -> Shape {
    let (w, h) = (4.0, 3.0);
    let points = if descending {
        vec![
            Pos2::new(center.x - w, center.y - h),
            Pos2::new(center.x + w, center.y - h),
            Pos2::new(center.x, center.y + h),
        ]
    } else {
        vec![
            Pos2::new(center.x - w, center.y + h),
            Pos2::new(center.x, center.y - h),
            Pos2::new(center.x + w, center.y + h),
        ]
    };
    Shape::convex_polygon(points, color, Stroke::NONE)
}

pub(crate) fn percent_bar(
    painter: &egui::Painter,
    cell: Rect,
    part: u64,
    whole: u64,
    palette: &Palette,
    fill: Color32,
) {
    // Barre à gauche, texte du pourcentage à droite (voir `PERCENT_TEXT_WIDTH`) : ils ne se
    // superposent jamais.
    let bar = Rect::from_min_max(
        Pos2::new(cell.left() + 3.0, cell.center().y - 3.0),
        Pos2::new(cell.right() - PERCENT_TEXT_WIDTH, cell.center().y + 3.0),
    );
    if bar.width() <= 0.0 {
        return;
    }
    let fraction = if whole == 0 {
        0.0
    } else {
        (part as f64 / whole as f64).clamp(0.0, 1.0) as f32
    };
    gauge(painter, bar, fraction, fill, palette.gauge_track);
}

/// Teinte d'une pastille : neutre, information ou alerte modérée.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tone {
    Neutral,
    Info,
    Warning,
}

impl Tone {
    /// Fond, trait, point et texte de la pastille.
    fn colors(self, visuals: &egui::Visuals) -> [Color32; 4] {
        let palette = Palette::from(visuals);
        match self {
            Tone::Neutral => [palette.hover, palette.line, palette.neutral, palette.muted],
            Tone::Info => {
                let soft = palette.accent_soft;
                [soft, soft, palette.accent, palette.accent_ink]
            }
            Tone::Warning => {
                let tint = &palette.warning;
                [tint.background, tint.line, tint.strong, tint.ink]
            }
        }
    }

    pub(crate) fn ink(self, visuals: &egui::Visuals) -> Color32 {
        self.colors(visuals)[3]
    }
}

/// Infobulle d'une ligne : chemin, date de modification, et l'explication d'un élément
/// système de Windows (pagefile.sys, WinSxS…).
fn row_tooltip(tree: &Tree, id: NodeId) -> String {
    let node = tree.get(id);
    let mut tooltip = tree.path(id).to_string_lossy().into_owned();
    // Comme dans le tableau, rien n'est dit d'un élément non lu.
    if !unread(tree, id) {
        tooltip.push('\n');
        tooltip.push_str(text::GUI_MODIFIED_ON.get());
        tooltip.push(' ');
        tooltip.push_str(&format::date(node.modified_secs()));
    }
    if let Some(explanation) = system_items::explain(node.name(), node.is_dir()) {
        tooltip.push_str("\n\n");
        tooltip.push_str(explanation);
    }
    tooltip
}

/// Pastilles d'un élément : ancienne installation de Windows, puis ses indicateurs
/// (accès refusé, en ligne uniquement, lien…).
pub(crate) fn badges(node: &scandisk_core::Node, id: NodeId) -> Vec<(&'static str, Tone)> {
    let mut badges = Vec::new();
    if id != NodeId::ROOT
        && node.is_dir()
        && node
            .name()
            .to_str()
            .is_some_and(|name| name.eq_ignore_ascii_case("Windows.old"))
    {
        badges.push((text::GUI_BADGE_OLD_WINDOWS.get(), Tone::Warning));
    }
    // Mêmes indicateurs, dans le même ordre, que `flag_labels`.
    badges.extend(
        flag_labels(node.flags)
            .into_iter()
            .zip(flag_tones(node.flags)),
    );
    badges
}

fn flag_tones(flags: NodeFlags) -> Vec<Tone> {
    [
        (NodeFlags::LINK, Tone::Neutral),
        (NodeFlags::ERROR, Tone::Warning),
        (NodeFlags::MOUNT_POINT, Tone::Neutral),
        (NodeFlags::HARDLINK_DUP, Tone::Neutral),
        (NodeFlags::CLOUD, Tone::Info),
        (NodeFlags::SKIPPED, Tone::Neutral),
    ]
    .into_iter()
    .filter(|(f, _)| flags.contains(*f))
    .map(|(_, tone)| tone)
    .collect()
}

/// Dessine une pastille (point de couleur et libellé sur fond teinté) dont le bord gauche
/// est en `left_center` ; renvoie sa largeur.
pub(crate) fn badge(
    painter: &egui::Painter,
    left_center: Pos2,
    label: &str,
    tone: Tone,
    visuals: &egui::Visuals,
) -> f32 {
    let size = Vec2::new(badge_width(painter, label), 20.0);
    let rect = Rect::from_min_size(Pos2::new(left_center.x, left_center.y - size.y / 2.0), size);
    wide_badge(painter, rect, label, tone, visuals);
    size.x
}

/// Pastille dessinée dans `rect`, qui peut être plus large que son texte.
pub(crate) fn wide_badge(
    painter: &egui::Painter,
    rect: Rect,
    label: &str,
    tone: Tone,
    visuals: &egui::Visuals,
) {
    let [fill, line, color, ink] = tone.colors(visuals);
    let galley = badge_galley(painter, label, ink);
    let stroke = Stroke::new(1.0, line);
    painter.rect(rect, 10.0, fill, stroke, egui::StrokeKind::Inside);
    painter.circle_filled(Pos2::new(rect.left() + 9.0, rect.center().y), 3.0, color);
    painter.galley(
        Pos2::new(rect.left() + 16.0, rect.center().y - galley.size().y / 2.0),
        galley,
        ink,
    );
}

/// Texte de la pastille « 3 éléments inaccessibles ».
pub(crate) fn pill_galley(
    painter: &egui::Painter,
    label: &str,
    ink: Color32,
) -> std::sync::Arc<egui::Galley> {
    painter.layout_no_wrap(
        label.to_owned(),
        Weight::Medium.font(style::SMALL_SIZE),
        ink,
    )
}

/// Largeur d'une pastille en plus de son texte (point coloré et marges).
const BADGE_PADDING: f32 = 22.0;

/// Texte d'une pastille, première lettre en capitale.
fn badge_galley(
    painter: &egui::Painter,
    label: &str,
    ink: Color32,
) -> std::sync::Arc<egui::Galley> {
    let mut chars = label.chars();
    let label: String = chars
        .next()
        .map(|c| c.to_uppercase().chain(chars).collect())
        .unwrap_or_default();
    painter.layout_no_wrap(label, FontId::proportional(style::SMALL_SIZE), ink)
}

/// Largeur d'une pastille, pour lui réserver sa place avant de la dessiner.
pub(crate) fn badge_width(painter: &egui::Painter, label: &str) -> f32 {
    badge_galley(painter, label, Color32::WHITE).size().x + BADGE_PADDING
}

/// Place réservée au texte du pourcentage, à droite de sa barre.
pub(crate) const PERCENT_TEXT_WIDTH: f32 = 72.0;

/// États vides : taille de l'icône, largeur maximale du texte, hauteur minimale et
/// maximale de la zone.
const EMPTY_ICON: f32 = 32.0;
const EMPTY_TEXT_WIDTH: f32 = 420.0;
const EMPTY_MIN_HEIGHT: f32 = 120.0;
const EMPTY_MAX_HEIGHT: f32 = 480.0;

/// État vide d'un écran ou d'un panneau : icône, phrase principale et détail facultatif,
/// centrés dans la place restante. Renvoie la zone occupée.
pub(crate) fn empty_state(
    ui: &mut egui::Ui,
    icon: Icon,
    title: &str,
    detail: Option<&str>,
) -> Rect {
    let size = Vec2::new(
        ui.available_width(),
        ui.available_height()
            .clamp(EMPTY_MIN_HEIGHT, EMPTY_MAX_HEIGHT),
    );
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    paint_empty(ui.painter(), rect, ui.visuals(), icon, title, detail);
    rect
}

/// Dessine un état vide centré dans `rect` (aussi pour les diagrammes, dessinés au pinceau).
pub(crate) fn paint_empty(
    painter: &egui::Painter,
    rect: Rect,
    visuals: &egui::Visuals,
    icon: Icon,
    title: &str,
    detail: Option<&str>,
) {
    let width = (rect.width() - 16.0).clamp(0.0, EMPTY_TEXT_WIDTH);
    let centered = |text: &str, size: f32, color: Color32| {
        let weight = if size > style::BODY_SIZE {
            Weight::Medium
        } else {
            Weight::Regular
        };
        let mut job =
            egui::text::LayoutJob::simple(text.to_owned(), weight.font(size), color, width);
        job.halign = egui::Align::Center;
        painter.layout_job(job)
    };
    let title = centered(title, style::BODY_SIZE + 1.0, visuals.text_color());
    let detail = detail.map(|d| centered(d, style::SMALL_SIZE, visuals.weak_text_color()));
    let height =
        EMPTY_ICON + 12.0 + title.size().y + detail.as_ref().map_or(0.0, |d| 6.0 + d.size().y);
    let mut y = (rect.center().y - height / 2.0).max(rect.top() + 8.0);
    let x = rect.center().x;
    let icon_rect =
        Rect::from_min_size(Pos2::new(x - EMPTY_ICON / 2.0, y), Vec2::splat(EMPTY_ICON));
    icons::paint(painter, icon_rect, icon, visuals.weak_text_color());
    y += EMPTY_ICON + 12.0;
    let title_height = title.size().y;
    painter.galley(Pos2::new(x, y), title, visuals.text_color());
    y += title_height + 6.0;
    if let Some(detail) = detail {
        painter.galley(Pos2::new(x, y), detail, visuals.weak_text_color());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use scandisk_core::{CancelToken, Progress, ScanOptions, scan};
    use std::fs;

    /// `/home` monté à part mais compté n'est pas grisé ; un disque laissé de côté, si.
    #[test]
    fn a_counted_mount_point_is_not_greyed() {
        let mut flags = NodeFlags::DIR;
        flags.insert(NodeFlags::MOUNT_POINT);
        assert!(!left_out(flags));
        flags.insert(NodeFlags::SKIPPED);
        assert!(left_out(flags));
    }

    fn sample_tree(tag: &str) -> (Tree, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("scandisk-gui-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("Beta/inner")).unwrap();
        fs::create_dir_all(dir.join("alpha")).unwrap();
        fs::write(dir.join("Beta/inner/big.bin"), vec![1u8; 5000]).unwrap();
        fs::write(dir.join("alpha/small.bin"), vec![1u8; 10]).unwrap();
        fs::write(dir.join("Gamma.txt"), vec![1u8; 100]).unwrap();
        let out = scan(
            &dir,
            &ScanOptions::default(),
            &CancelToken::new(),
            &Progress::new(),
        )
        .unwrap();
        (out.tree, dir)
    }

    fn names(tree: &Tree, ids: &[NodeId]) -> Vec<String> {
        ids.iter()
            .map(|&id| tree.get(id).name().to_string_lossy().into_owned())
            .collect()
    }

    /// Écran de 1366 px avec la barre latérale et l'anneau : les colonnes secondaires
    /// s'effacent plutôt que de couper le nom ; sur un grand écran, tout est là.
    #[test]
    fn secondary_columns_appear_when_there_is_room() {
        let shown = |widths: [f32; 8]| -> Vec<Column> {
            COLUMNS
                .iter()
                .zip(widths)
                .filter(|(_, w)| *w > 0.0)
                .map(|((c, _, _), _)| *c)
                .collect()
        };
        let narrow = column_widths(700.0, false);
        assert_eq!(
            shown(narrow),
            [
                Column::Name,
                Column::Size,
                Column::Percent,
                Column::Modified
            ]
        );
        assert!(narrow[0] >= NAME_COMFORT);
        let medium = column_widths(780.0, false);
        assert_eq!(
            shown(medium),
            [
                Column::Name,
                Column::Size,
                Column::Percent,
                Column::Files,
                Column::Modified
            ]
        );
        let wide = column_widths(1400.0, false);
        assert_eq!(shown(wide).len(), 7);
        assert!((wide.iter().sum::<f32>() - 1400.0).abs() < 0.01);
        assert!(
            !shown(wide).contains(&Column::Online),
            "sans fichier en ligne"
        );
        // Avec des fichiers en ligne uniquement, « En ligne » passe avant les colonnes
        // secondaires : elle est là dès la fenêtre étroite.
        assert_eq!(
            shown(column_widths(700.0, true)),
            [
                Column::Name,
                Column::Size,
                Column::Online,
                Column::Percent,
                Column::Modified
            ]
        );
        assert_eq!(shown(column_widths(1400.0, true)).len(), 8);
        // Même très étroit, le pourcentage et son tri restent là, sans déborder.
        for online in [false, true] {
            for width in 216..=700 {
                let widths = column_widths(width as f32, online);
                assert!(shown(widths).contains(&Column::Percent), "{width}");
                assert!(widths.iter().sum::<f32>() <= width as f32 + 0.01, "{width}");
            }
        }
        assert!(column_widths(TABLE_MIN, false)[0] >= 120.0);
    }

    #[test]
    fn sorting_by_online_size() {
        let (tree, dir) = sample_tree("online");
        let id = |name: &str| {
            tree.children(NodeId::ROOT)
                .find(|&c| tree.get(c).name() == name)
                .unwrap()
        };
        let mut online = vec![0; tree.len()];
        online[id("alpha").index()] = 9_000;
        online[id("Gamma.txt").index()] = 50;
        let by_online = sorted_children(
            &tree,
            NodeId::ROOT,
            Column::Online,
            true,
            SizeKind::Logical,
            &online,
        );
        assert_eq!(names(&tree, &by_online), ["alpha", "Gamma.txt", "Beta"]);
        let plain = sorted_children(
            &tree,
            NodeId::ROOT,
            Column::Online,
            true,
            SizeKind::Logical,
            &[],
        );
        assert_eq!(plain.len(), 3, "sans tailles en ligne : rien ne manque");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn system_files_are_explained_in_the_row_tooltip() {
        let dir =
            std::env::temp_dir().join(format!("scandisk-gui-infobulle-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("Documents")).unwrap();
        fs::write(dir.join("pagefile.sys"), b"x").unwrap();
        let tree = scan(
            &dir,
            &ScanOptions::default(),
            &CancelToken::new(),
            &Progress::new(),
        )
        .unwrap()
        .tree;
        let id = |name: &str| {
            tree.children(NodeId::ROOT)
                .find(|&c| tree.get(c).name() == name)
                .unwrap()
        };
        let pagefile = row_tooltip(&tree, id("pagefile.sys"));
        assert!(pagefile.starts_with(&*dir.join("pagefile.sys").to_string_lossy()));
        assert!(
            pagefile.ends_with(text::EXPLAIN_PAGEFILE.get()),
            "{pagefile}"
        );
        let documents = row_tooltip(&tree, id("Documents"));
        assert_eq!(documents.lines().count(), 2, "{documents}");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn old_windows_and_flags_get_badges() {
        let dir = std::env::temp_dir().join(format!("scandisk-gui-badges-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("Windows.old/Windows")).unwrap();
        fs::create_dir_all(dir.join("Windows")).unwrap();
        let tree = scan(
            &dir,
            &ScanOptions::default(),
            &CancelToken::new(),
            &Progress::new(),
        )
        .unwrap()
        .tree;
        let id = |name: &str| {
            tree.children(NodeId::ROOT)
                .find(|&c| tree.get(c).name() == name)
                .unwrap()
        };
        let old = id("Windows.old");
        assert_eq!(
            badges(tree.get(old), old),
            [(text::GUI_BADGE_OLD_WINDOWS.get(), Tone::Warning)]
        );
        let current = id("Windows");
        assert!(badges(tree.get(current), current).is_empty());
        let mut node = tree.get(current).clone();
        node.flags.insert(NodeFlags::ERROR);
        node.flags.insert(NodeFlags::CLOUD);
        assert_eq!(
            badges(&node, current),
            [
                (text::FLAG_ERROR.get(), Tone::Warning),
                (text::FLAG_CLOUD.get(), Tone::Info)
            ]
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn sorting_by_size_and_name() {
        let (tree, dir) = sample_tree("sort");
        let by_size = sorted_children(
            &tree,
            NodeId::ROOT,
            Column::Size,
            true,
            SizeKind::Logical,
            &[],
        );
        assert_eq!(names(&tree, &by_size), ["Beta", "Gamma.txt", "alpha"]);
        let by_name = sorted_children(
            &tree,
            NodeId::ROOT,
            Column::Name,
            false,
            SizeKind::Logical,
            &[],
        );
        assert_eq!(
            names(&tree, &by_name),
            ["alpha", "Beta", "Gamma.txt"],
            "casse ignorée"
        );
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn only_expanded_folders_produce_rows() {
        let (tree, dir) = sample_tree("rows");
        let mut view = TreeView::default();
        view.build(&tree, SizeKind::Logical);
        assert_eq!(view.rows().len(), 4, "racine + 3 enfants");
        let beta = view.rows()[1].id;
        assert!(view.rows()[1].has_children && !view.rows()[1].expanded);
        view.toggle(beta);
        view.build(&tree, SizeKind::Logical);
        assert_eq!(view.rows().len(), 5);
        assert_eq!(view.rows()[2].depth, 2);
        view.toggle(NodeId::ROOT);
        view.build(&tree, SizeKind::Logical);
        assert_eq!(view.rows().len(), 1, "racine repliée");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn empty_states_are_centred_and_wrap_inside_narrow_panels() {
        let ctx = egui::Context::default();
        let detail = "Les fichiers de même taille sont comparés sur leurs 64 premiers Kio, \
                      puis en entier s'ils coïncident encore.";
        for size in [Vec2::new(900.0, 600.0), Vec2::new(260.0, 90.0)] {
            let raw = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                ..Default::default()
            };
            let mut area = Rect::NOTHING;
            let mut output = ctx.run_ui(raw, |ui| {
                area = empty_state(
                    ui,
                    Icon::Duplicates,
                    "Aucune recherche lancée",
                    Some(detail),
                );
            });
            // Pas de moteur de rendu : les textures produites sont jetées volontairement.
            output.textures_delta.clear();
            assert!(area.width() > size.x - 40.0, "toute la largeur : {area:?}");
            assert!(area.height() >= EMPTY_MIN_HEIGHT && area.height() <= EMPTY_MAX_HEIGHT);
            let texts: Vec<Rect> = output
                .shapes
                .iter()
                .filter_map(|clipped| match &clipped.shape {
                    // L'icône est un caractère seul.
                    Shape::Text(text) if text.galley.text().chars().count() > 1 => {
                        Some(text.galley.rect.translate(text.pos.to_vec2()))
                    }
                    _ => None,
                })
                .collect();
            assert_eq!(texts.len(), 2, "titre et détail");
            for text in texts {
                assert!(
                    (text.center().x - area.center().x).abs() < 1.0,
                    "centré : {text:?}"
                );
                assert!(text.width() <= EMPTY_TEXT_WIDTH, "texte limité : {text:?}");
                assert!(
                    text.left() >= area.left() && text.right() <= area.right(),
                    "dans la zone : {text:?} {area:?}"
                );
            }
        }
    }

    /// Textes du menu contextuel de `id`, dessiné à plat dans une image.
    fn menu_texts(tree: &Tree, id: NodeId) -> Vec<String> {
        menu_texts_in(tree, id, MenuState::Local)
    }

    fn menu_texts_in(tree: &Tree, id: NodeId, menu: MenuState) -> Vec<String> {
        fn collect(shape: &Shape, out: &mut Vec<String>) {
            match shape {
                Shape::Text(text) => out.push(text.galley.text().to_owned()),
                Shape::Vec(shapes) => shapes.iter().for_each(|s| collect(s, out)),
                _ => {}
            }
        }
        let ctx = egui::Context::default();
        let mut actions = Vec::new();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            context_menu(
                ui,
                id,
                tree.get(id).is_dir(),
                true,
                tree,
                menu,
                &mut actions,
            );
        });
        output.textures_delta.clear();
        let mut texts = Vec::new();
        for clipped in &output.shapes {
            collect(&clipped.shape, &mut texts);
        }
        texts
    }

    /// Le dossier d'un programme reconnu propose de le désinstaller, sans retirer l'accès à la
    /// liste des programmes de Windows.
    #[test]
    fn a_recognized_program_keeps_the_windows_shortcut_in_the_menu() {
        use scandisk_core::programs::{EntryId, RawEntry, RawList, Source};
        let (scanned, dir) = sample_tree("raccourci");
        fs::remove_dir_all(&dir).unwrap();
        let root = std::path::PathBuf::from(r"C:\Program Files");
        let mut tree = Tree::new(root.clone(), None);
        tree.set_root_real(Some(root));
        assert!(tree.graft(NodeId::ROOT, scanned));
        let beta = tree
            .children(NodeId::ROOT)
            .find(|&id| tree.get(id).name() == "Beta")
            .unwrap();
        let entry = |key: &str| {
            let id = EntryId {
                source: Source::Machine64,
                key: key.into(),
            };
            let raw = RawEntry {
                display_name: Some(key.into()),
                install_location: Some(r"C:\Program Files\Beta".into()),
                ..RawEntry::default()
            };
            (id, raw)
        };
        let windows = text::SHORTCUT_UNINSTALL.get();
        for (keys, named) in [
            (vec!["Beta"], text::UNINSTALL_NAMED.fill("Beta")),
            (
                vec!["Beta", "Beta 2"],
                text::UNINSTALL_FROM_FOLDER.get().to_string(),
            ),
        ] {
            let mut list = ProgramList::new(RawList {
                entries: keys.into_iter().map(entry).collect(),
                ..RawList::default()
            });
            list.locate(|path| Some(path.to_path_buf()));
            let texts = menu_texts_in(&tree, beta, MenuState::LocalWithPrograms(&list));
            assert!(texts.contains(&named), "{texts:?}");
            // Les raccourcis vers Windows ne sont proposés que sous Windows.
            assert_eq!(
                texts.iter().any(|shown| shown == windows),
                cfg!(windows),
                "{texts:?}"
            );
        }
    }

    #[test]
    fn recycle_bin_and_system_folders_have_no_trash_entry_in_the_menu() {
        let dir = std::env::temp_dir().join(format!("scandisk-gui-protege-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let bin = dir.join("$Recycle.Bin/S-1-5-21-1-2-3-1001");
        fs::create_dir_all(&bin).unwrap();
        fs::write(bin.join("$RABC123.docx"), vec![1u8; 300]).unwrap();
        fs::create_dir_all(dir.join("Windows/Temp")).unwrap();
        fs::write(dir.join("Windows/Temp/setup.log"), vec![1u8; 30]).unwrap();
        fs::create_dir_all(dir.join("Users/Jean")).unwrap();
        fs::write(dir.join("Users/Jean/rapport.docx"), vec![1u8; 40]).unwrap();
        fs::write(dir.join("pagefile.sys"), vec![1u8; 50]).unwrap();
        let scanned = scan(
            &dir,
            &ScanOptions::default(),
            &CancelToken::new(),
            &Progress::new(),
        )
        .unwrap()
        .tree;
        // Même contenu, vu à la racine d'un lecteur Windows.
        let mut tree = Tree::new(std::path::PathBuf::from(r"C:\"), None);
        tree.set_root_real(Some(std::path::PathBuf::from(r"C:\")));
        assert!(tree.graft(NodeId::ROOT, scanned));
        let find = |path: &str| {
            let mut id = NodeId::ROOT;
            for name in path.split('/') {
                id = tree
                    .children(id)
                    .find(|&c| tree.get(c).name() == name)
                    .unwrap_or_else(|| panic!("{path}"));
            }
            id
        };
        for path in [
            "$Recycle.Bin",
            "$Recycle.Bin/S-1-5-21-1-2-3-1001",
            "$Recycle.Bin/S-1-5-21-1-2-3-1001/$RABC123.docx",
            "Windows",
            "Windows/Temp",
            "Windows/Temp/setup.log",
            "Users",
            "pagefile.sys",
        ] {
            let id = find(path);
            let texts = menu_texts(&tree, id);
            assert!(
                !texts.iter().any(|t| t == text::GUI_MENU_TRASH.get()),
                "{path} : {texts:?}"
            );
            assert!(
                texts.iter().any(|t| t == text::GUI_MENU_COPY.get()),
                "{path} : {texts:?}"
            );
            assert!(!MenuState::Local.can_trash(&tree, id), "{path}");
        }
        for path in ["Users/Jean", "Users/Jean/rapport.docx"] {
            let id = find(path);
            let texts = menu_texts(&tree, id);
            assert!(
                texts.iter().any(|t| t == text::GUI_MENU_TRASH.get()),
                "{path} : {texts:?}"
            );
            assert!(MenuState::Local.can_trash(&tree, id), "{path}");
        }
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn system_folders_reached_through_a_junction_have_no_trash_entry() {
        let dir =
            std::env::temp_dir().join(format!("scandisk-gui-jonction-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("System32/drivers")).unwrap();
        fs::write(dir.join("System32/drivers/disk.sys"), vec![1u8; 300]).unwrap();
        fs::create_dir_all(dir.join("Temp")).unwrap();
        fs::write(dir.join("Temp/setup.log"), vec![1u8; 30]).unwrap();
        let scanned = scan(
            &dir,
            &ScanOptions::default(),
            &CancelToken::new(),
            &Progress::new(),
        )
        .unwrap()
        .tree;
        // Analyse de D:\Jonction, jonction vers C:\Windows : le chemin affiché ne dit rien.
        let mut tree = Tree::new(std::path::PathBuf::from(r"D:\Jonction"), None);
        tree.set_root_real(Some(std::path::PathBuf::from(r"\\?\C:\Windows")));
        assert!(tree.graft(NodeId::ROOT, scanned));
        let find = |path: &str| {
            let mut id = NodeId::ROOT;
            for name in path.split('/') {
                id = tree
                    .children(id)
                    .find(|&c| tree.get(c).name() == name)
                    .unwrap_or_else(|| panic!("{path}"));
            }
            id
        };
        for path in [
            "System32",
            "System32/drivers",
            "System32/drivers/disk.sys",
            "Temp",
            "Temp/setup.log",
        ] {
            let id = find(path);
            let texts = menu_texts(&tree, id);
            assert!(
                !texts.iter().any(|t| t == text::GUI_MENU_TRASH.get()),
                "{path} : {texts:?}"
            );
            assert!(!MenuState::Local.can_trash(&tree, id), "{path}");
        }
        // La même jonction vers un dossier ordinaire : son contenu est proposé.
        let temp = [find("Temp"), find("Temp/setup.log")];
        tree.set_root_real(Some(std::path::PathBuf::from(r"\\?\D:\Données")));
        for id in temp {
            assert!(MenuState::Local.can_trash(&tree, id));
        }
        // Chemin réel inconnu : rien n'est mis à la corbeille.
        tree.set_root_real(None);
        for id in temp {
            assert!(!MenuState::Local.can_trash(&tree, id));
        }
        fs::remove_dir_all(&dir).unwrap();
    }

    /// Contenu de Program Files et de ProgramData : « Envoyer à la corbeille… » reste au
    /// menu, avec un avertissement à la confirmation, qu'on le voie à son chemin, à travers
    /// une jonction ou par un partage administratif. Les dossiers eux-mêmes restent protégés.
    #[test]
    fn program_folders_contents_keep_the_trash_entry_with_a_warning() {
        let dir =
            std::env::temp_dir().join(format!("scandisk-gui-programmes-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        for folder in ["Program Files", "Program Files (x86)", "ProgramData"] {
            fs::create_dir_all(dir.join(folder).join("Ancien logiciel")).unwrap();
            fs::write(
                dir.join(folder).join("Ancien logiciel/app.exe"),
                vec![1u8; 30],
            )
            .unwrap();
        }
        fs::create_dir_all(dir.join("Données")).unwrap();
        fs::write(dir.join("Données/photo.jpg"), vec![1u8; 40]).unwrap();
        let scanned = scan(
            &dir,
            &ScanOptions::default(),
            &CancelToken::new(),
            &Progress::new(),
        )
        .unwrap()
        .tree;
        for (shown, real) in [
            (r"C:\", r"C:\"),
            (r"D:\Jonction", r"\\?\C:\"),
            (r"\\localhost\C$", r"\\localhost\C$"),
        ] {
            let mut tree = Tree::new(std::path::PathBuf::from(shown), None);
            tree.set_root_real(Some(std::path::PathBuf::from(real)));
            assert!(tree.graft(NodeId::ROOT, scanned.clone()));
            let find = |path: &str| {
                let mut id = NodeId::ROOT;
                for name in path.split('/') {
                    id = tree
                        .children(id)
                        .find(|&c| tree.get(c).name() == name)
                        .unwrap_or_else(|| panic!("{path}"));
                }
                id
            };
            for folder in ["Program Files", "Program Files (x86)", "ProgramData"] {
                let top = find(folder);
                assert!(!MenuState::Local.can_trash(&tree, top), "{shown} {folder}");
                for path in [
                    format!("{folder}/Ancien logiciel"),
                    format!("{folder}/Ancien logiciel/app.exe"),
                ] {
                    let id = find(&path);
                    let texts = menu_texts(&tree, id);
                    assert!(
                        texts.iter().any(|t| t == text::GUI_MENU_TRASH.get()),
                        "{shown} {path} : {texts:?}"
                    );
                    assert!(MenuState::Local.can_trash(&tree, id), "{shown} {path}");
                    assert!(in_program_folder(&tree, id), "{shown} {path}");
                }
            }
            let photo = find("Données/photo.jpg");
            assert!(MenuState::Local.can_trash(&tree, photo), "{shown}");
            assert!(!in_program_folder(&tree, photo), "{shown}");
        }
        fs::remove_dir_all(&dir).unwrap();
    }
}
