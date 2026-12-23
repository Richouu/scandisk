//! Liste de fichiers partagée par les écrans Types, Âge et Recherche : nom (et dossier,
//! relatif à l'analyse), taille et date ; clic = sélection, double-clic = afficher dans
//! l'arborescence, clic droit = actions.

use eframe::egui::{self, Align2, FontId, Pos2, Rect, Sense, Vec2};
use scandisk_core::filter::now_secs;
use scandisk_core::{NodeId, SizeKind, Tree, format_size, text};

use crate::fonts::Weight;
use crate::format;
use crate::icons::{self, Icon};
use crate::style;
use crate::view::{
    DisplayOptions, HEADER_HEIGHT, MenuState, ROW_HEIGHT, UNKNOWN, ViewAction, context_menu, unread,
};
use crate::widgets::{elide, item_menu};

/// Largeurs des colonnes : taille (ou taille allouée, selon le réglage) et date ; le nom
/// prend le reste.
const FILE_COLUMNS: [f32; 2] = [92.0, 112.0];
/// Largeur minimale du nom.
const NAME_MIN: f32 = 124.0;
/// Place en dessous de laquelle le dossier n'est plus écrit après le nom (il est au survol).
const FOLDER_MIN: f32 = 90.0;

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
        let name_width = (ui.available_width() - FILE_COLUMNS.iter().sum::<f32>()).max(NAME_MIN);
        let mut widths = vec![name_width];
        widths.extend(FILE_COLUMNS);
        let size_label = match opts.basis {
            SizeKind::Logical => text::GUI_COL_SIZE.get(),
            SizeKind::Allocated => text::GUI_COL_ALLOCATED.get(),
        };
        header(
            ui,
            name_width,
            &[size_label, text::GUI_COL_MODIFIED.get()],
            &FILE_COLUMNS,
            text::GUI_COL_NAME.get(),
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
        let color = visuals.text_color();
        let font = FontId::proportional(style::BODY_SIZE);
        // Nom, puis son dossier relatif à l'analyse, en gris (chemin complet au survol).
        let name_cell = Rect::from_min_size(rect.min, Vec2::new(widths[0], rect.height()));
        let name_painter = painter.with_clip_rect(name_cell.shrink2(Vec2::new(4.0, 0.0)));
        icons::paint(
            &name_painter,
            Rect::from_center_size(
                Pos2::new(name_cell.left() + 16.0, rect.center().y),
                Vec2::splat(icons::SIZE),
            ),
            if node.is_dir() {
                Icon::Folder
            } else {
                Icon::File
            },
            visuals.weak_text_color(),
        );
        let name = name_painter.text(
            Pos2::new(name_cell.left() + 30.0, rect.center().y),
            Align2::LEFT_CENTER,
            elide(
                &name_painter,
                &node.name().to_string_lossy(),
                &font,
                name_painter.clip_rect().right() - name_cell.left() - 30.0,
            ),
            font.clone(),
            color,
        );
        let path = tree.path(id);
        let folder = path
            .parent()
            .map(|p| p.strip_prefix(tree.root_path()).unwrap_or(p))
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default();
        let room = name_painter.clip_rect().right() - name.right() - 8.0;
        if !folder.is_empty() && room >= FOLDER_MIN {
            let small = FontId::proportional(style::SMALL_SIZE);
            name_painter.text(
                Pos2::new(name.right() + 8.0, rect.center().y),
                Align2::LEFT_CENTER,
                elide(&name_painter, &folder, &small, room),
                small,
                visuals.weak_text_color(),
            );
        }
        let values = [
            format_size(
                match opts.basis {
                    SizeKind::Logical => node.logical,
                    SizeKind::Allocated => node.allocated,
                },
                opts.units,
            ),
            format::relative_date(node.modified_secs(), now_secs()),
        ];
        let unread = unread(tree, id);
        let mut x = name_cell.right();
        for (i, value) in values.iter().enumerate() {
            let value = if unread { UNKNOWN } else { value.as_str() };
            let cell = Rect::from_min_size(
                Pos2::new(x, rect.top()),
                Vec2::new(widths[i + 1], rect.height()),
            );
            x += widths[i + 1];
            painter.with_clip_rect(cell).text(
                Pos2::new(cell.right() - 6.0, cell.center().y),
                Align2::RIGHT_CENTER,
                value,
                font.clone(),
                color,
            );
        }
        let response = response.on_hover_text(path.to_string_lossy());
        if response.clicked() || response.secondary_clicked() {
            self.selected = Some(id);
        }
        if response.double_clicked() {
            actions.push(ViewAction::ShowInTree(id));
        }
        item_menu(&response, |ui| {
            self.selected = Some(id);
            context_menu(ui, id, false, false, tree, menu, actions);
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
        Vec2::new(ui.available_width(), HEADER_HEIGHT),
        Sense::hover(),
    );
    let visuals = ui.visuals().clone();
    let painter = ui.painter_at(rect);
    painter.hline(
        rect.x_range(),
        rect.bottom() - 0.5,
        visuals.widgets.noninteractive.bg_stroke,
    );
    let font = Weight::Medium.font(style::SMALL_SIZE);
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
    painter.rect_filled(rect, 7.0, fill);
}
