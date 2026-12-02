//! Liste de fichiers partagée par les onglets Types, Âge et Recherche : taille,
//! allouée, date et emplacement ; clic = sélection, double-clic = afficher dans
//! l'arborescence, clic droit = actions.

use eframe::egui::{self, Align2, FontId, Pos2, Rect, Sense, Vec2};
use scandisk_core::filter::now_secs;
use scandisk_core::{NodeId, Tree, format_size, text};

use crate::format;
use crate::style;
use crate::view::{DisplayOptions, MenuState, ROW_HEIGHT, ViewAction, context_menu};

/// Largeurs des colonnes : taille, allouée, date (l'emplacement prend le reste).
const FILE_COLUMNS: [f32; 3] = [92.0, 92.0, 128.0];

/// État d'une liste de fichiers.
#[derive(Default)]
pub struct FileList {
    pub selected: Option<NodeId>,
    /// Rectangles des lignes visibles au dernier affichage (tests).
    pub(crate) rects: Vec<(NodeId, Rect)>,
}

impl FileList {
    /// Oublie un élément retiré de l'arbre.
    pub fn forget(&mut self, id: NodeId) {
        if self.selected == Some(id) {
            self.selected = None;
        }
    }

    /// Dessine l'en-tête et les lignes (seules les lignes visibles sont dessinées).
    #[allow(clippy::too_many_arguments)]
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        id_salt: &str,
        tree: &Tree,
        files: &[NodeId],
        opts: DisplayOptions,
        menu: MenuState,
        actions: &mut Vec<ViewAction>,
    ) {
        self.rects.clear();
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
            .id_salt(id_salt)
            .auto_shrink([false, false])
            .show_rows(ui, ROW_HEIGHT, files.len(), |ui, range| {
                for index in range {
                    if let Some(&id) = files.get(index) {
                        self.file_row(ui, tree, id, &widths, opts, menu, actions);
                    }
                }
            });
    }

    #[allow(clippy::too_many_arguments)]
    fn file_row(
        &mut self,
        ui: &mut egui::Ui,
        tree: &Tree,
        id: NodeId,
        widths: &[f32],
        opts: DisplayOptions,
        menu: MenuState,
        actions: &mut Vec<ViewAction>,
    ) {
        let (rect, response) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW_HEIGHT), Sense::click());
        self.rects.push((id, rect));
        let node = tree.get(id);
        let visuals = ui.visuals().clone();
        let painter = ui.painter_at(rect);
        let selected = self.selected == Some(id);
        row_background(&painter, rect, selected, response.hovered(), &visuals);
        let color = if selected {
            visuals.selection.stroke.color
        } else {
            visuals.text_color()
        };
        let font = FontId::proportional(style::BODY_SIZE);
        let values = [
            format_size(node.logical, opts.units),
            format_size(node.allocated, opts.units),
            format::relative_date(node.modified_secs(), now_secs()),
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
            self.selected = Some(id);
        }
        if response.double_clicked() {
            actions.push(ViewAction::ShowInTree(id));
        }
        response.context_menu(|ui| {
            self.selected = Some(id);
            context_menu(ui, id, false, false, menu, actions);
        });
    }
}

/// En-tête simple (non triable) : une colonne de libellé optionnelle puis des colonnes
/// alignées à droite, sauf la dernière quand `first_width` vaut 0 (liste des fichiers).
pub(crate) fn header(
    ui: &mut egui::Ui,
    first_width: f32,
    labels: &[&str],
    widths: &[f32],
    first: &str,
) {
    let (rect, _) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), ROW_HEIGHT + 2.0),
        Sense::hover(),
    );
    let visuals = ui.visuals().clone();
    let painter = ui.painter_at(rect);
    painter.hline(
        rect.x_range(),
        rect.bottom() - 0.5,
        visuals.widgets.noninteractive.bg_stroke,
    );
    let font = FontId::proportional(style::BODY_SIZE);
    let color = visuals.weak_text_color();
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

/// Fond d'une ligne : rien au repos (pas de lignes alternées), un fond léger au survol
/// et à la sélection.
pub(crate) fn row_background(
    painter: &egui::Painter,
    rect: Rect,
    selected: bool,
    hovered: bool,
    visuals: &egui::Visuals,
) {
    let fill = if selected {
        visuals.selection.bg_fill
    } else if hovered {
        visuals.widgets.hovered.weak_bg_fill
    } else {
        return;
    };
    painter.rect_filled(rect.shrink2(Vec2::new(2.0, 1.0)), 4.0, fill);
}
