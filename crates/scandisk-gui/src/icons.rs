//! Icônes de ScanDisk : celles de Phosphor, embarquées comme une police (`fonts.rs`), et les
//! boutons qui les portent.

use eframe::egui::{
    self, Align2, Atom, Color32, FontId, IdSalt, Painter, Pos2, Rect, Response, RichText, Stroke,
    TextStyle, Vec2,
};
use scandisk_core::categories::Category;

use crate::fonts::{self, Weight, Weighted};
use crate::palette::Palette;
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
    Package,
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
    User,
    More,
    Next,
    Category(Category),
}

/// Icône d'une catégorie de fichiers.
pub fn category(category: Category) -> Icon {
    Icon::Category(category)
}

/// Hauteur d'un bouton, et de l'action principale d'un écran.
pub const BUTTON: f32 = 32.0;
pub const PRIMARY: f32 = 38.0;

/// Bouton avec icône et libellé.
pub fn button(ui: &mut egui::Ui, icon: Icon, text: impl Into<String>) -> Response {
    let ink = ui.visuals().text_color();
    let text = label(ui, text, false);
    show(ui, egui::Button::new(atoms(text)), icon, ink)
}

/// Bouton sans icône.
pub fn plain(ui: &mut egui::Ui, text: impl Into<String>) -> Response {
    let text = label(ui, text, false);
    ui.add(egui::Button::new(text).min_size(tall(ui)))
}

/// Action principale d'un écran, une seule : fond bleu, texte blanc.
pub fn primary(ui: &mut egui::Ui, icon: Option<Icon>, text: &str) -> Response {
    let accent = Palette::of(ui).accent;
    let text = RichText::new(text)
        .size(style::BODY_SIZE)
        .semibold()
        .color(Color32::WHITE);
    let before = ui.style().clone();
    ui.spacing_mut().button_padding.x = 19.0;
    let fill = |button: egui::Button<'static>| {
        let button = button.fill(accent).stroke(Stroke::NONE);
        button.corner_radius(8).min_size(Vec2::new(0.0, PRIMARY))
    };
    let response = match icon {
        Some(icon) => show_within(
            ui,
            fill(egui::Button::new(atoms(text))),
            icon,
            Color32::WHITE,
        ),
        None => ui.add(fill(egui::Button::new(text))),
    };
    ui.set_style(before);
    response
}

/// Autre action d'un écran, à côté de la principale : même hauteur, simple contour.
pub fn large(ui: &mut egui::Ui, icon: Icon, text: &str) -> Response {
    let ink = Palette::of(ui).ink;
    let text = RichText::new(text)
        .size(style::BODY_SIZE)
        .semibold()
        .color(ink);
    let before = ui.style().clone();
    ui.spacing_mut().button_padding.x = 19.0;
    let button = egui::Button::new(atoms(text)).corner_radius(8);
    let response = show_within(ui, button.min_size(Vec2::new(0.0, PRIMARY)), icon, ink);
    ui.set_style(before);
    response
}

/// « Annuler » d'une fenêtre interne, de la hauteur de l'action. Il a souvent le clavier : son
/// fond reste alors celui d'un bouton, le cadre bleu suffit.
pub fn wide(ui: &mut egui::Ui, text: &str) -> Response {
    let palette = Palette::of(ui);
    let text = RichText::new(text)
        .size(style::BODY_SIZE)
        .semibold()
        .color(palette.ink);
    let before = ui.style().clone();
    ui.visuals_mut().widgets.active.weak_bg_fill = palette.card;
    let response = ui.add(egui::Button::new(text).min_size(Vec2::new(0.0, PRIMARY)));
    ui.set_style(before);
    response
}

/// Suppression : texte et icône rouges, sans fond rouge.
pub fn danger(ui: &mut egui::Ui, icon: Icon, text: &str) -> Response {
    let ink = Palette::of(ui).danger.ink;
    let text = label(ui, text, false).color(ink);
    let button = egui::Button::new(atoms(text)).stroke(Stroke::new(1.0, ink));
    show_within(ui, button.min_size(Vec2::new(0.0, PRIMARY)), icon, ink)
}

/// Bouton qui reste enfoncé quand il est choisi (onglet, mode).
pub fn selectable(
    ui: &mut egui::Ui,
    selected: bool,
    icon: Icon,
    text: impl Into<String>,
) -> Response {
    let text = label(ui, text, selected);
    toggle(ui, selected, |ui, ink| {
        let button = egui::Button::selectable(selected, atoms(text));
        show(ui, button.frame_when_inactive(true), icon, ink)
    })
}

/// Choix entre deux listes : nom en gras, puis ce qu'elle contient.
pub fn choice(
    ui: &mut egui::Ui,
    selected: bool,
    icon: Icon,
    name: &str,
    content: String,
) -> Response {
    let name = label(ui, name, true);
    let content = label(ui, content, false);
    toggle(ui, selected, |ui, ink| {
        let button = egui::Button::selectable(selected, (alone(), name, content));
        show(ui, button.frame_when_inactive(true), icon, ink)
    })
}

/// Étape numérotée, qui reste enfoncée quand elle est choisie.
pub fn step(ui: &mut egui::Ui, selected: bool, number: &str, text: &str) -> Response {
    let text = label(ui, text, selected);
    toggle(ui, selected, |ui, _| {
        let button = egui::Button::selectable(selected, atoms(text)).frame_when_inactive(true);
        let atom = button.min_size(tall(ui)).atom_ui(ui);
        if let Some(rect) = atom.rect(IdSalt::new(ATOM)) {
            paint_number(ui, rect.center(), number, selected);
        }
        atom.response
    })
}

/// Numéro d'une étape dans son cercle, plein pour l'étape ouverte.
pub fn paint_number(ui: &egui::Ui, center: Pos2, number: &str, open: bool) {
    let palette = Palette::of(ui);
    let radius = SIZE / 2.0 + 1.0;
    let ink = if open {
        ui.painter().circle_filled(center, radius, palette.accent);
        Color32::WHITE
    } else {
        let line = Stroke::new(1.3, palette.neutral);
        ui.painter().circle_stroke(center, radius, line);
        palette.muted
    };
    let font = Weight::SemiBold.font(style::SMALL_SIZE - 1.0);
    let align = egui::Align2::CENTER_CENTER;
    ui.painter().text(center, align, number, font, ink);
}

/// Bouton actif ou grisé.
pub fn button_enabled(
    ui: &mut egui::Ui,
    enabled: bool,
    icon: Icon,
    text: impl Into<String>,
) -> Response {
    ui.add_enabled_ui(enabled, |ui| button(ui, icon, text))
        .inner
}

/// Bouton réduit à son icône ; `hint` s'affiche au survol.
pub fn icon_button(ui: &mut egui::Ui, icon: Icon, hint: &str) -> Response {
    let ink = ui.visuals().text_color();
    square(ui, |ui| show(ui, egui::Button::new(alone()), icon, ink)).on_hover_text(hint)
}

/// Bouton réduit à son icône, qui reste enfoncé quand il est choisi.
pub fn icon_toggle(ui: &mut egui::Ui, selected: bool, icon: Icon, hint: &str) -> Response {
    square(ui, |ui| {
        toggle(ui, selected, |ui, ink| {
            let button = egui::Button::selectable(selected, alone());
            show(ui, button.frame_when_inactive(true), icon, ink)
        })
    })
    .on_hover_text(hint)
}

/// Icône cliquable sans contour, à l'intérieur d'une ligne ou d'un message.
pub fn quiet(ui: &mut egui::Ui, icon: Icon, hint: &str) -> Response {
    let ink = ui.visuals().weak_text_color();
    let before = ui.style().clone();
    ui.spacing_mut().button_padding = Vec2::splat(4.0);
    let button = egui::Button::new(alone())
        .frame_when_inactive(false)
        .stroke(Stroke::NONE);
    let response = show_within(ui, button, icon, ink);
    ui.set_style(before);
    response.on_hover_text(hint)
}

const ATOM: &str = "icon";

/// Dans un menu, egui retire les marges des boutons : ses lignes restent basses et légères.
fn in_menu(ui: &egui::Ui) -> bool {
    ui.spacing().button_padding.y == 0.0
}

fn tall(ui: &egui::Ui) -> Vec2 {
    Vec2::new(0.0, if in_menu(ui) { 26.0 } else { BUTTON })
}

fn label(ui: &egui::Ui, text: impl Into<String>, chosen: bool) -> RichText {
    let text = RichText::new(text);
    if in_menu(ui) {
        text
    } else if chosen {
        text.size(style::BUTTON_SIZE)
            .family(Weight::SemiBold.family())
    } else {
        text.text_style(TextStyle::Button)
    }
}

fn alone() -> Atom<'static> {
    Atom::custom(IdSalt::new(ATOM), Vec2::splat(SIZE))
}

fn atoms(text: RichText) -> (Atom<'static>, RichText) {
    (alone(), text)
}

/// Mêmes marges de chaque côté de l'icône.
fn square(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> Response) -> Response {
    let before = ui.style().clone();
    ui.spacing_mut().button_padding = Vec2::splat((BUTTON - SIZE) / 2.0);
    let response = add(ui);
    ui.set_style(before);
    response
}

/// Choisi : bordure bleue de 2 points, sans déplacer ses voisins.
fn toggle(
    ui: &mut egui::Ui,
    selected: bool,
    add: impl FnOnce(&mut egui::Ui, Color32) -> Response,
) -> Response {
    let palette = Palette::of(ui);
    if !selected {
        return add(ui, palette.ink);
    }
    let before = ui.style().clone();
    let widgets = &mut ui.visuals_mut().widgets;
    for w in [
        &mut widgets.inactive,
        &mut widgets.hovered,
        &mut widgets.active,
    ] {
        w.bg_stroke = Stroke::new(2.0, palette.accent);
    }
    let response = add(ui, palette.accent_ink);
    ui.set_style(before);
    response
}

fn show(ui: &mut egui::Ui, button: egui::Button<'_>, icon: Icon, ink: Color32) -> Response {
    let height = tall(ui);
    show_within(ui, button.min_size(height), icon, ink)
}

fn show_within(ui: &mut egui::Ui, button: egui::Button<'_>, icon: Icon, ink: Color32) -> Response {
    let atom = button.atom_ui(ui);
    if let Some(rect) = atom.rect(IdSalt::new(ATOM)) {
        paint(ui.painter(), rect, icon, ink);
    }
    atom.response
}

impl Icon {
    /// Caractère de la police Phosphor ; rien pour les deux unités de taille, écrites en lettres.
    fn glyph(self) -> Option<char> {
        Some(match self {
            Icon::Folder => '\u{e24a}',
            Icon::FolderOpen => '\u{e256}',
            Icon::File | Icon::Category(Category::Other) => '\u{e230}',
            Icon::Link => '\u{e2e2}',
            Icon::Drive => '\u{e29e}',
            Icon::Usb => '\u{e956}',
            Icon::Network => '\u{edde}',
            Icon::Optical | Icon::Category(Category::DiskImage) => '\u{e564}',
            Icon::Refresh => '\u{e036}',
            Icon::Stop => '\u{e46c}',
            Icon::Shield => '\u{e40a}',
            Icon::Save => '\u{e248}',
            Icon::Compare => '\u{e4ae}',
            Icon::Reveal => '\u{e5de}',
            Icon::Copy | Icon::Duplicates => '\u{e1ca}',
            Icon::Trash | Icon::Category(Category::Trash) => '\u{e4a6}',
            Icon::Tree => '\u{e67c}',
            Icon::Grid => '\u{e464}',
            Icon::Clock => '\u{e19a}',
            Icon::Search => '\u{e30c}',
            Icon::Ring => '\u{eaa6}',
            Icon::SizeMap => '\u{ec8c}',
            Icon::Table => '\u{e476}',
            Icon::Ruler => '\u{e6b8}',
            Icon::Blocks | Icon::Category(Category::AppData) => '\u{e466}',
            Icon::Package => '\u{e390}',
            Icon::Report | Icon::Category(Category::Document) => '\u{e23a}',
            Icon::Code | Icon::Category(Category::Development) => '\u{e1bc}',
            Icon::Monitor | Icon::Category(Category::System) => '\u{e32e}',
            Icon::Sun => '\u{e472}',
            Icon::Moon => '\u{e330}',
            Icon::ZoomIn => '\u{e310}',
            Icon::ZoomOut => '\u{e30e}',
            Icon::Close => '\u{e4f6}',
            Icon::Move => '\u{e42a}',
            Icon::Up => '\u{e08e}',
            Icon::Info => '\u{e2ce}',
            Icon::Settings => '\u{e270}',
            Icon::Check => '\u{e182}',
            Icon::Globe => '\u{e288}',
            Icon::Home => '\u{e2c2}',
            Icon::History | Icon::Category(Category::Backup) => '\u{e1a0}',
            Icon::Sidebar => '\u{ec24}',
            Icon::Alert => '\u{e4e0}',
            Icon::User => '\u{e4c2}',
            Icon::More => '\u{e1fe}',
            Icon::Next => '\u{e06c}',
            Icon::Category(Category::Video) => '\u{e792}',
            Icon::Category(Category::Image) => '\u{e2ca}',
            Icon::Category(Category::Audio) => '\u{e340}',
            Icon::Category(Category::Archive) => '\u{eb2a}',
            Icon::Category(Category::Mail) => '\u{e214}',
            Icon::Category(Category::Program) => '\u{e5da}',
            Icon::Category(Category::Database) => '\u{e1de}',
            Icon::Category(Category::Temporary) => '\u{e2b2}',
            Icon::Category(Category::Games) => '\u{e26e}',
            Icon::Category(Category::Font) => '\u{e6ee}',
            Icon::Decimal | Icon::Binary => return None,
        })
    }
}

/// Dessine `icon` dans `rect` (carré de préférence), au trait. L'alerte est toujours pleine.
pub fn paint(painter: &Painter, rect: Rect, icon: Icon, color: Color32) {
    paint_as(painter, rect, icon, icon == Icon::Alert, color);
}

/// Version pleine ou au trait : seuls les pages, les lecteurs et l'alerte ont les deux.
pub fn paint_as(painter: &Painter, rect: Rect, icon: Icon, filled: bool, color: Color32) {
    let side = rect.width().min(rect.height());
    let (text, font) = match icon.glyph() {
        Some(glyph) => (String::from(glyph), FontId::new(side, fonts::icons(filled))),
        None => {
            let unit = if icon == Icon::Decimal { "k" } else { "Ki" };
            (unit.to_owned(), Weight::SemiBold.font(side * 0.8))
        }
    };
    painter.text(rect.center(), Align2::CENTER_CENTER, text, font, color);
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::pos2;

    /// Chaque icône se dessine dans son carré, quelle que soit la taille demandée.
    #[test]
    fn every_icon_stays_in_its_square() {
        let ctx = egui::Context::default();
        fonts::install(&ctx);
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
            Icon::Package,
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
            Icon::User,
            Icon::More,
            Icon::Next,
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
