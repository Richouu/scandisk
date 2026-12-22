//! Jeu d'icônes de ScanDisk : des dessins au trait, d'une seule couleur, tracés avec le
//! `Painter` d'egui dans un carré de 16 px. Ils remplacent les emoji, dont les couleurs,
//! les tailles et le style changeaient d'un système à l'autre (et qui demandaient une
//! police emoji sous Linux).

use eframe::egui::{
    self, Align2, Atom, Color32, FontId, IdSalt, Painter, Pos2, Rect, Response, Shape, Stroke,
    Vec2, WidgetText, pos2, vec2,
};
use scandisk_core::categories::Category;

use crate::style;

/// Côté d'une icône dans le texte, en pixels logiques.
pub const SIZE: f32 = 16.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Folder,
    FolderOpen,
    File,
    Link,
    Drive,
    Usb,
    Network,
    Optical,
    Refresh,
    Stop,
    Shield,
    Save,
    Compare,
    Reveal,
    Copy,
    Trash,
    Tree,
    Grid,
    Clock,
    Search,
    Duplicates,
    Ring,
    SizeMap,
    Ruler,
    Blocks,
    Decimal,
    Binary,
    Report,
    Table,
    Code,
    Monitor,
    Sun,
    Moon,
    ZoomIn,
    ZoomOut,
    Close,
    Move,
    Up,
    Info,
    Settings,
    Check,
    Globe,
    Home,
    History,
    Sidebar,
    Alert,
    Category(Category),
}

/// Icône d'une catégorie de fichiers.
pub fn category(category: Category) -> Icon {
    Icon::Category(category)
}

/// Bouton avec icône et libellé.
pub fn button(ui: &mut egui::Ui, icon: Icon, text: impl Into<WidgetText>) -> Response {
    show(ui, egui::Button::new(atoms(text)), icon)
}

/// Bouton principal d'un écran : fond de la couleur d'accent, texte blanc.
pub fn primary(ui: &mut egui::Ui, icon: Option<Icon>, text: &str) -> Response {
    let text = egui::RichText::new(text).color(Color32::WHITE);
    let Some(icon) = icon else {
        return ui.add(egui::Button::new(text).fill(style::ACCENT));
    };
    let atom = egui::Button::new(atoms(text))
        .fill(style::ACCENT)
        .atom_ui(ui);
    if let Some(rect) = atom.rect(IdSalt::new(ATOM)) {
        paint(ui.painter(), rect, icon, Color32::WHITE);
    }
    atom.response
}

/// Bouton qui reste enfoncé quand il est choisi (onglet, mode).
pub fn selectable(
    ui: &mut egui::Ui,
    selected: bool,
    icon: Icon,
    text: impl Into<WidgetText>,
) -> Response {
    show(ui, egui::Button::selectable(selected, atoms(text)), icon)
}

/// Bouton actif ou grisé.
pub fn button_enabled(
    ui: &mut egui::Ui,
    enabled: bool,
    icon: Icon,
    text: impl Into<WidgetText>,
) -> Response {
    ui.add_enabled_ui(enabled, |ui| button(ui, icon, text))
        .inner
}

/// Bouton réduit à son icône ; `hint` s'affiche au survol.
pub fn icon_button(ui: &mut egui::Ui, icon: Icon, hint: &str) -> Response {
    show(
        ui,
        egui::Button::new(Atom::custom(IdSalt::new(ATOM), Vec2::splat(SIZE))),
        icon,
    )
    .on_hover_text(hint)
}

/// Bouton réduit à son icône, qui reste enfoncé quand il est choisi.
pub fn icon_toggle(ui: &mut egui::Ui, selected: bool, icon: Icon, hint: &str) -> Response {
    show(
        ui,
        egui::Button::selectable(selected, Atom::custom(IdSalt::new(ATOM), Vec2::splat(SIZE))),
        icon,
    )
    .on_hover_text(hint)
}

const ATOM: &str = "icon";

fn atoms(text: impl Into<WidgetText>) -> (Atom<'static>, WidgetText) {
    (
        Atom::custom(IdSalt::new(ATOM), Vec2::splat(SIZE)),
        text.into(),
    )
}

fn show(ui: &mut egui::Ui, button: egui::Button<'_>, icon: Icon) -> Response {
    let atom = button.atom_ui(ui);
    if let Some(rect) = atom.rect(IdSalt::new(ATOM)) {
        let color = if ui.is_enabled() {
            ui.style().interact(&atom.response).text_color()
        } else {
            ui.visuals().weak_text_color()
        };
        paint(ui.painter(), rect, icon, color);
    }
    atom.response
}

/// Dessine `icon` dans `rect` (carré de préférence), au trait de couleur `color`.
pub fn paint(painter: &Painter, rect: Rect, icon: Icon, color: Color32) {
    let pen = Pen::new(painter, rect, color);
    match icon {
        Icon::Folder => pen.folder(false),
        Icon::FolderOpen => pen.folder(true),
        Icon::File | Icon::Category(Category::Other) => pen.file(),
        Icon::Link => {
            pen.round_rect(pos2(1.5, 5.5), pos2(9.0, 10.5), 2.5);
            pen.round_rect(pos2(7.0, 5.5), pos2(14.5, 10.5), 2.5);
        }
        Icon::Drive => {
            pen.round_rect(pos2(1.5, 4.5), pos2(14.5, 11.5), 2.0);
            pen.dot(pos2(11.5, 8.0), 1.0);
            pen.line(&[pos2(4.0, 8.0), pos2(8.0, 8.0)]);
        }
        Icon::Usb => {
            pen.round_rect(pos2(5.0, 1.5), pos2(11.0, 5.5), 0.5);
            pen.round_rect(pos2(3.5, 5.5), pos2(12.5, 14.5), 2.0);
        }
        Icon::Network => {
            pen.round_rect(pos2(5.5, 1.5), pos2(10.5, 5.5), 1.0);
            pen.round_rect(pos2(1.5, 10.5), pos2(6.5, 14.5), 1.0);
            pen.round_rect(pos2(9.5, 10.5), pos2(14.5, 14.5), 1.0);
            pen.line(&[pos2(8.0, 5.5), pos2(8.0, 8.0)]);
            pen.line(&[
                pos2(4.0, 10.5),
                pos2(4.0, 8.0),
                pos2(12.0, 8.0),
                pos2(12.0, 10.5),
            ]);
        }
        Icon::Optical | Icon::Category(Category::DiskImage) => {
            pen.circle(pos2(8.0, 8.0), 6.5);
            pen.circle(pos2(8.0, 8.0), 2.0);
        }
        Icon::Refresh => {
            pen.arc(pos2(8.0, 8.0), 5.5, -0.35, 4.9);
            pen.line(&[pos2(13.6, 2.8), pos2(13.4, 6.6), pos2(9.7, 6.2)]);
        }
        Icon::Stop => pen.fill_rect(pos2(4.0, 4.0), pos2(12.0, 12.0), 1.5),
        Icon::Shield => pen.line(&[
            pos2(8.0, 1.5),
            pos2(13.5, 3.5),
            pos2(13.0, 9.0),
            pos2(8.0, 14.5),
            pos2(3.0, 9.0),
            pos2(2.5, 3.5),
            pos2(8.0, 1.5),
        ]),
        Icon::Save => {
            pen.line(&[
                pos2(2.5, 2.5),
                pos2(11.5, 2.5),
                pos2(13.5, 4.5),
                pos2(13.5, 13.5),
                pos2(2.5, 13.5),
                pos2(2.5, 2.5),
            ]);
            pen.line(&[
                pos2(5.0, 2.5),
                pos2(5.0, 6.0),
                pos2(10.5, 6.0),
                pos2(10.5, 2.5),
            ]);
            pen.round_rect(pos2(5.0, 9.0), pos2(11.0, 13.5), 0.5);
        }
        Icon::Compare => {
            pen.line(&[
                pos2(1.5, 12.5),
                pos2(5.5, 8.0),
                pos2(8.5, 10.5),
                pos2(14.5, 3.5),
            ]);
            pen.line(&[pos2(10.5, 3.5), pos2(14.5, 3.5), pos2(14.5, 7.5)]);
        }
        Icon::Reveal => {
            pen.folder(false);
            pen.line(&[pos2(7.0, 11.0), pos2(11.0, 7.0)]);
            pen.line(&[pos2(8.0, 7.0), pos2(11.0, 7.0), pos2(11.0, 10.0)]);
        }
        Icon::Copy => {
            pen.round_rect(pos2(5.5, 5.5), pos2(14.0, 14.0), 1.5);
            pen.line(&[
                pos2(10.5, 3.0),
                pos2(10.5, 2.0),
                pos2(2.0, 2.0),
                pos2(2.0, 10.5),
                pos2(3.0, 10.5),
            ]);
        }
        Icon::Trash | Icon::Category(Category::Trash) => {
            pen.line(&[pos2(2.0, 4.0), pos2(14.0, 4.0)]);
            pen.line(&[
                pos2(6.0, 4.0),
                pos2(6.5, 2.0),
                pos2(9.5, 2.0),
                pos2(10.0, 4.0),
            ]);
            pen.line(&[
                pos2(3.5, 4.0),
                pos2(4.5, 14.0),
                pos2(11.5, 14.0),
                pos2(12.5, 4.0),
            ]);
            pen.line(&[pos2(6.5, 7.0), pos2(6.5, 11.5)]);
            pen.line(&[pos2(9.5, 7.0), pos2(9.5, 11.5)]);
        }
        Icon::Tree => {
            for (x, y) in [(2.0, 3.0), (5.5, 8.0), (5.5, 13.0)] {
                pen.dot(pos2(x, y), 1.2);
                pen.line(&[pos2(x + 3.0, y), pos2(14.5, y)]);
            }
            pen.line(&[pos2(2.0, 5.0), pos2(2.0, 13.0), pos2(3.5, 13.0)]);
            pen.line(&[pos2(2.0, 8.0), pos2(3.5, 8.0)]);
        }
        Icon::Grid => {
            pen.round_rect(pos2(2.0, 2.0), pos2(7.0, 7.0), 1.0);
            pen.round_rect(pos2(9.0, 2.0), pos2(14.0, 7.0), 1.0);
            pen.round_rect(pos2(2.0, 9.0), pos2(7.0, 14.0), 1.0);
            pen.round_rect(pos2(9.0, 9.0), pos2(14.0, 14.0), 1.0);
        }
        Icon::Clock => {
            pen.circle(pos2(8.0, 8.0), 6.5);
            pen.line(&[pos2(8.0, 4.0), pos2(8.0, 8.0), pos2(11.0, 9.5)]);
        }
        Icon::Search => {
            pen.circle(pos2(6.5, 6.5), 4.5);
            pen.line(&[pos2(10.0, 10.0), pos2(14.5, 14.5)]);
        }
        Icon::Duplicates => {
            pen.round_rect(pos2(2.0, 2.0), pos2(10.5, 10.5), 1.5);
            pen.round_rect(pos2(5.5, 5.5), pos2(14.0, 14.0), 1.5);
        }
        Icon::Ring => {
            pen.circle(pos2(8.0, 8.0), 6.5);
            pen.circle(pos2(8.0, 8.0), 3.0);
            pen.line(&[pos2(8.0, 1.5), pos2(8.0, 5.0)]);
            pen.line(&[pos2(10.6, 9.5), pos2(13.6, 11.3)]);
        }
        Icon::SizeMap => {
            pen.round_rect(pos2(1.5, 2.5), pos2(14.5, 13.5), 1.5);
            pen.line(&[pos2(9.0, 2.5), pos2(9.0, 13.5)]);
            pen.line(&[pos2(9.0, 8.0), pos2(14.5, 8.0)]);
            pen.line(&[pos2(1.5, 9.5), pos2(9.0, 9.5)]);
        }
        Icon::Ruler => {
            pen.round_rect(pos2(1.5, 5.0), pos2(14.5, 11.0), 1.0);
            for x in [4.5, 7.5, 10.5] {
                pen.line(&[pos2(x, 5.0), pos2(x, 8.0)]);
            }
        }
        Icon::Blocks => {
            for (x, y) in [(1.5, 8.5), (8.5, 8.5), (5.0, 2.0)] {
                pen.round_rect(pos2(x, y), pos2(x + 6.0, y + 5.5), 0.8);
            }
        }
        Icon::Decimal => pen.text("k", 13.0),
        Icon::Binary => pen.text("Ki", 12.0),
        Icon::Report | Icon::Category(Category::Document) => {
            pen.file();
            pen.line(&[pos2(5.5, 8.0), pos2(10.5, 8.0)]);
            pen.line(&[pos2(5.5, 11.0), pos2(10.5, 11.0)]);
        }
        Icon::Table => {
            pen.round_rect(pos2(1.5, 2.5), pos2(14.5, 13.5), 1.5);
            pen.line(&[pos2(1.5, 6.5), pos2(14.5, 6.5)]);
            pen.line(&[pos2(1.5, 10.0), pos2(14.5, 10.0)]);
            pen.line(&[pos2(6.0, 2.5), pos2(6.0, 13.5)]);
        }
        Icon::Code | Icon::Category(Category::Development) => {
            pen.line(&[pos2(5.0, 4.0), pos2(1.5, 8.0), pos2(5.0, 12.0)]);
            pen.line(&[pos2(11.0, 4.0), pos2(14.5, 8.0), pos2(11.0, 12.0)]);
            pen.line(&[pos2(9.0, 3.0), pos2(7.0, 13.0)]);
        }
        Icon::Monitor | Icon::Category(Category::System) => {
            pen.round_rect(pos2(1.5, 2.0), pos2(14.5, 11.0), 1.5);
            pen.line(&[pos2(8.0, 11.0), pos2(8.0, 14.0)]);
            pen.line(&[pos2(5.0, 14.0), pos2(11.0, 14.0)]);
        }
        Icon::Sun => {
            pen.circle(pos2(8.0, 8.0), 3.0);
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::FRAC_PI_4;
                let (s, c) = a.sin_cos();
                pen.line(&[
                    pos2(8.0 + 5.0 * c, 8.0 + 5.0 * s),
                    pos2(8.0 + 6.8 * c, 8.0 + 6.8 * s),
                ]);
            }
        }
        Icon::Moon => {
            pen.arc(pos2(8.0, 8.0), 6.0, 0.9, 5.4);
            pen.arc(pos2(11.0, 6.0), 4.6, 1.75, 3.9);
        }
        Icon::ZoomIn | Icon::ZoomOut => {
            pen.circle(pos2(6.5, 6.5), 4.5);
            pen.line(&[pos2(10.0, 10.0), pos2(14.5, 14.5)]);
            pen.line(&[pos2(4.5, 6.5), pos2(8.5, 6.5)]);
            if icon == Icon::ZoomIn {
                pen.line(&[pos2(6.5, 4.5), pos2(6.5, 8.5)]);
            }
        }
        Icon::Close => {
            pen.line(&[pos2(4.0, 4.0), pos2(12.0, 12.0)]);
            pen.line(&[pos2(12.0, 4.0), pos2(4.0, 12.0)]);
        }
        Icon::Move => {
            pen.round_rect(pos2(1.5, 4.5), pos2(8.5, 11.5), 1.5);
            pen.line(&[pos2(6.0, 8.0), pos2(14.5, 8.0)]);
            pen.line(&[pos2(11.5, 5.0), pos2(14.5, 8.0), pos2(11.5, 11.0)]);
        }
        Icon::Up => {
            pen.line(&[pos2(8.0, 14.0), pos2(8.0, 2.5)]);
            pen.line(&[pos2(3.5, 7.0), pos2(8.0, 2.5), pos2(12.5, 7.0)]);
        }
        Icon::Info => {
            pen.circle(pos2(8.0, 8.0), 6.5);
            pen.line(&[pos2(8.0, 7.0), pos2(8.0, 11.5)]);
            pen.dot(pos2(8.0, 4.8), 0.9);
        }
        Icon::Settings => {
            pen.circle(pos2(8.0, 8.0), 4.5);
            pen.circle(pos2(8.0, 8.0), 1.8);
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::FRAC_PI_4;
                let (s, c) = a.sin_cos();
                pen.line(&[
                    pos2(8.0 + 4.5 * c, 8.0 + 4.5 * s),
                    pos2(8.0 + 6.5 * c, 8.0 + 6.5 * s),
                ]);
            }
        }
        Icon::Check => pen.line(&[pos2(2.5, 8.5), pos2(6.0, 12.0), pos2(13.5, 4.0)]),
        Icon::Globe => {
            pen.circle(pos2(8.0, 8.0), 6.5);
            pen.line(&[pos2(1.5, 8.0), pos2(14.5, 8.0)]);
            let meridian: Vec<_> = (0..=16)
                .map(|i| {
                    let a = std::f32::consts::PI * (i as f32 / 16.0 - 0.5);
                    pos2(8.0 + 3.0 * a.cos(), 8.0 + 6.5 * a.sin())
                })
                .collect();
            pen.line(&meridian);
            let other: Vec<_> = meridian.iter().map(|p| pos2(16.0 - p.x, p.y)).collect();
            pen.line(&other);
        }
        Icon::Home => {
            pen.line(&[pos2(1.5, 8.0), pos2(8.0, 2.0), pos2(14.5, 8.0)]);
            pen.line(&[
                pos2(3.5, 6.5),
                pos2(3.5, 14.0),
                pos2(12.5, 14.0),
                pos2(12.5, 6.5),
            ]);
            pen.line(&[
                pos2(6.5, 14.0),
                pos2(6.5, 9.5),
                pos2(9.5, 9.5),
                pos2(9.5, 14.0),
            ]);
        }
        Icon::History => {
            pen.arc(pos2(8.5, 8.0), 5.8, -2.6, 2.6);
            pen.line(&[pos2(1.5, 3.0), pos2(3.4, 5.6), pos2(6.4, 4.8)]);
            pen.line(&[pos2(8.5, 5.0), pos2(8.5, 8.0), pos2(11.0, 9.5)]);
        }
        Icon::Sidebar => {
            pen.round_rect(pos2(1.5, 2.5), pos2(14.5, 13.5), 1.5);
            pen.line(&[pos2(6.0, 2.5), pos2(6.0, 13.5)]);
        }
        Icon::Alert => {
            pen.circle(pos2(8.0, 8.0), 6.5);
            pen.line(&[pos2(8.0, 4.5), pos2(8.0, 9.0)]);
            pen.dot(pos2(8.0, 11.3), 0.9);
        }
        Icon::Category(category) => pen.category(category),
    }
}

/// Crayon : coordonnées dans un carré de 16 × 16, mises à l'échelle de `rect`.
struct Pen<'a> {
    painter: &'a Painter,
    origin: Pos2,
    scale: f32,
    stroke: Stroke,
    color: Color32,
}

impl<'a> Pen<'a> {
    fn new(painter: &'a Painter, rect: Rect, color: Color32) -> Pen<'a> {
        let side = rect.width().min(rect.height());
        let scale = side / SIZE;
        Pen {
            painter,
            origin: rect.center() - Vec2::splat(side / 2.0),
            scale,
            stroke: Stroke::new(1.3 * scale.max(0.75), color),
            color,
        }
    }

    fn at(&self, p: Pos2) -> Pos2 {
        self.origin + p.to_vec2() * self.scale
    }

    fn line(&self, points: &[Pos2]) {
        let points = points.iter().map(|&p| self.at(p)).collect();
        self.painter.add(Shape::line(points, self.stroke));
    }

    fn round_rect(&self, min: Pos2, max: Pos2, radius: f32) {
        self.painter.rect_stroke(
            Rect::from_min_max(self.at(min), self.at(max)),
            radius * self.scale,
            self.stroke,
            egui::StrokeKind::Middle,
        );
    }

    fn fill_rect(&self, min: Pos2, max: Pos2, radius: f32) {
        self.painter.rect_filled(
            Rect::from_min_max(self.at(min), self.at(max)),
            radius * self.scale,
            self.color,
        );
    }

    fn circle(&self, center: Pos2, radius: f32) {
        self.painter
            .circle_stroke(self.at(center), radius * self.scale, self.stroke);
    }

    fn dot(&self, center: Pos2, radius: f32) {
        self.painter
            .circle_filled(self.at(center), radius * self.scale, self.color);
    }

    /// Arc de cercle de `from` à `to` (radians, sens horaire à l'écran).
    fn arc(&self, center: Pos2, radius: f32, from: f32, to: f32) {
        let steps = 16;
        let points: Vec<Pos2> = (0..=steps)
            .map(|i| {
                let a = from + (to - from) * i as f32 / steps as f32;
                center + vec2(a.cos(), a.sin()) * radius
            })
            .collect();
        self.line(&points);
    }

    fn text(&self, text: &str, size: f32) {
        self.painter.text(
            self.at(pos2(8.0, 8.0)),
            Align2::CENTER_CENTER,
            text,
            FontId::proportional(size * self.scale),
            self.color,
        );
    }

    fn folder(&self, open: bool) {
        self.line(&[
            pos2(1.5, 12.5),
            pos2(1.5, 3.0),
            pos2(6.0, 3.0),
            pos2(7.5, 4.5),
            pos2(14.5, 4.5),
            pos2(14.5, 12.5),
            pos2(1.5, 12.5),
        ]);
        if open {
            self.line(&[pos2(1.5, 7.0), pos2(14.5, 7.0)]);
        }
    }

    fn file(&self) {
        self.line(&[
            pos2(9.5, 1.5),
            pos2(3.0, 1.5),
            pos2(3.0, 14.5),
            pos2(13.0, 14.5),
            pos2(13.0, 5.0),
            pos2(9.5, 1.5),
            pos2(9.5, 5.0),
            pos2(13.0, 5.0),
        ]);
    }

    fn category(&self, category: Category) {
        match category {
            Category::Video => {
                self.round_rect(pos2(1.5, 3.0), pos2(14.5, 13.0), 2.0);
                self.line(&[
                    pos2(6.5, 5.5),
                    pos2(11.0, 8.0),
                    pos2(6.5, 10.5),
                    pos2(6.5, 5.5),
                ]);
            }
            Category::Image => {
                self.round_rect(pos2(1.5, 2.5), pos2(14.5, 13.5), 1.5);
                self.line(&[
                    pos2(1.5, 12.0),
                    pos2(6.0, 7.5),
                    pos2(9.0, 10.5),
                    pos2(11.0, 8.5),
                    pos2(14.5, 12.0),
                ]);
                self.dot(pos2(10.5, 5.5), 1.2);
            }
            Category::Audio => {
                self.line(&[
                    pos2(6.0, 12.0),
                    pos2(6.0, 2.5),
                    pos2(13.0, 1.5),
                    pos2(13.0, 10.5),
                ]);
                self.circle(pos2(4.3, 12.2), 1.9);
                self.circle(pos2(11.3, 10.7), 1.9);
            }
            Category::Archive => {
                self.round_rect(pos2(1.5, 2.5), pos2(14.5, 6.0), 1.0);
                self.line(&[
                    pos2(2.5, 6.0),
                    pos2(2.5, 13.5),
                    pos2(13.5, 13.5),
                    pos2(13.5, 6.0),
                ]);
                self.line(&[pos2(6.5, 8.5), pos2(9.5, 8.5)]);
            }
            Category::Mail => {
                self.round_rect(pos2(1.5, 3.5), pos2(14.5, 12.5), 1.5);
                self.line(&[pos2(1.5, 4.0), pos2(8.0, 9.0), pos2(14.5, 4.0)]);
            }
            Category::Program => {
                self.circle(pos2(8.0, 8.0), 4.0);
                self.circle(pos2(8.0, 8.0), 1.5);
                for i in 0..6 {
                    let a = i as f32 * std::f32::consts::FRAC_PI_3;
                    let (s, c) = a.sin_cos();
                    self.line(&[
                        pos2(8.0 + 4.0 * c, 8.0 + 4.0 * s),
                        pos2(8.0 + 6.5 * c, 8.0 + 6.5 * s),
                    ]);
                }
            }
            Category::Database => {
                self.round_rect(pos2(2.5, 1.5), pos2(13.5, 5.0), 3.0);
                self.line(&[pos2(2.5, 3.5), pos2(2.5, 12.5)]);
                self.line(&[pos2(13.5, 3.5), pos2(13.5, 12.5)]);
                self.arc(pos2(8.0, 9.5), 5.5, 0.55, 2.6);
                self.arc(pos2(8.0, 9.0), 5.5, 0.0, std::f32::consts::PI);
            }
            Category::Backup => {
                self.arc(pos2(8.0, 8.0), 6.0, 3.6, 8.6);
                self.line(&[pos2(1.5, 3.5), pos2(2.4, 6.5), pos2(5.3, 5.6)]);
                self.line(&[pos2(8.0, 5.0), pos2(8.0, 8.0), pos2(10.5, 9.5)]);
            }
            Category::Temporary => {
                self.line(&[pos2(3.5, 1.5), pos2(12.5, 1.5)]);
                self.line(&[pos2(3.5, 14.5), pos2(12.5, 14.5)]);
                self.line(&[
                    pos2(4.5, 1.5),
                    pos2(4.5, 4.0),
                    pos2(11.5, 12.0),
                    pos2(11.5, 14.5),
                ]);
                self.line(&[
                    pos2(11.5, 1.5),
                    pos2(11.5, 4.0),
                    pos2(4.5, 12.0),
                    pos2(4.5, 14.5),
                ]);
            }
            Category::Games => {
                self.round_rect(pos2(1.5, 4.5), pos2(14.5, 12.0), 3.5);
                self.line(&[pos2(5.0, 6.5), pos2(5.0, 10.0)]);
                self.line(&[pos2(3.25, 8.25), pos2(6.75, 8.25)]);
                self.dot(pos2(10.5, 7.2), 0.9);
                self.dot(pos2(12.0, 9.2), 0.9);
            }
            Category::Font => {
                self.line(&[pos2(2.5, 14.0), pos2(8.0, 2.0), pos2(13.5, 14.0)]);
                self.line(&[pos2(4.8, 9.5), pos2(11.2, 9.5)]);
            }
            Category::AppData => {
                self.line(&[
                    pos2(8.0, 1.5),
                    pos2(14.5, 4.5),
                    pos2(8.0, 7.5),
                    pos2(1.5, 4.5),
                    pos2(8.0, 1.5),
                ]);
                self.line(&[pos2(1.5, 8.0), pos2(8.0, 11.0), pos2(14.5, 8.0)]);
                self.line(&[pos2(1.5, 11.5), pos2(8.0, 14.5), pos2(14.5, 11.5)]);
            }
            Category::DiskImage
            | Category::Document
            | Category::Development
            | Category::System
            | Category::Trash
            | Category::Other => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Chaque icône se dessine dans son carré, quelle que soit la taille demandée.
    #[test]
    fn every_icon_stays_in_its_square() {
        let ctx = egui::Context::default();
        let mut icons = vec![
            Icon::Folder,
            Icon::FolderOpen,
            Icon::File,
            Icon::Link,
            Icon::Drive,
            Icon::Usb,
            Icon::Network,
            Icon::Optical,
            Icon::Refresh,
            Icon::Stop,
            Icon::Shield,
            Icon::Save,
            Icon::Compare,
            Icon::Reveal,
            Icon::Copy,
            Icon::Trash,
            Icon::Tree,
            Icon::Grid,
            Icon::Clock,
            Icon::Search,
            Icon::Duplicates,
            Icon::Ring,
            Icon::SizeMap,
            Icon::Ruler,
            Icon::Blocks,
            Icon::Decimal,
            Icon::Binary,
            Icon::Report,
            Icon::Table,
            Icon::Code,
            Icon::Monitor,
            Icon::Sun,
            Icon::Moon,
            Icon::ZoomIn,
            Icon::ZoomOut,
            Icon::Close,
            Icon::Move,
            Icon::Up,
            Icon::Info,
            Icon::Settings,
            Icon::Check,
            Icon::Globe,
            Icon::Home,
            Icon::History,
            Icon::Sidebar,
            Icon::Alert,
        ];
        icons.extend(Category::ALL.iter().map(|&c| category(c)));
        for side in [12.0, 16.0, 32.0] {
            let mut output = ctx.run_ui(Default::default(), |ui| {
                let rect = Rect::from_min_size(pos2(100.0, 50.0), Vec2::splat(side));
                for &icon in &icons {
                    paint(ui.painter(), rect, icon, Color32::WHITE);
                }
            });
            // Pas de moteur de rendu : les textures produites sont jetées volontairement.
            output.textures_delta.clear();
            let area = Rect::from_min_size(pos2(100.0, 50.0), Vec2::splat(side)).expand(2.0);
            let mut shapes = 0;
            for clipped in output.shapes {
                let bounds = clipped.shape.visual_bounding_rect();
                if bounds.is_positive() {
                    shapes += 1;
                    assert!(area.contains_rect(bounds), "{bounds:?} hors de {area:?}");
                }
            }
            assert!(
                shapes >= icons.len(),
                "{shapes} formes pour {} icônes",
                icons.len()
            );
        }
    }
}
