//! Petits éléments communs aux écrans : cartes, jauges et fenêtres internes, noms coupés au
//! milieu, cadre de l'élément atteint au clavier, réglages qui passent ensemble à la ligne, menu
//! du clic droit au clavier.

use eframe::egui::{
    self, Color32, FontId, Frame, Key, Margin, Modifiers, Painter, Popup, Rect, Response,
    SetOpenCommand, Shadow, Stroke, StrokeKind, Vec2,
};

use crate::fonts::Weight;
use crate::icons::{self, Icon};
use crate::palette::{NAV_FOCUS, Palette, Tint};
use crate::style;

/// Largeur sous laquelle la fenêtre est petite : barre latérale réduite, marges plus petites.
pub const SMALL: f32 = 1060.0;
/// Largeur sous laquelle le titre est plus petit aussi.
pub const COMFORTABLE: f32 = 860.0;
/// Écart entre deux cartes.
pub const GAP: f32 = 12.0;

/// Marges d'une page, sur les côtés et en haut.
pub fn page_margin(ctx: &egui::Context) -> Vec2 {
    if ctx.content_rect().width() < SMALL {
        Vec2::new(16.0, 14.0)
    } else {
        Vec2::new(24.0, 20.0)
    }
}

/// Carte arrondie au bord fin, avec une ombre légère en clair.
pub fn card(ui: &egui::Ui) -> Frame {
    let palette = Palette::of(ui);
    let frame = Frame::new()
        .fill(palette.card)
        .stroke(Stroke::new(1.0, palette.line))
        .corner_radius(12);
    if palette.shadow {
        frame.shadow(CARD_SHADOW)
    } else {
        frame
    }
}

const CARD_SHADOW: Shadow = Shadow {
    offset: [0, 1],
    blur: 4,
    spread: 0,
    color: Color32::from_black_alpha(18),
};

/// Carte posée dans `rect`, remplie par `add`.
pub fn card_at(ui: &mut egui::Ui, rect: Rect, margin: Margin, add: impl FnOnce(&mut egui::Ui)) {
    let layout = egui::Layout::top_down(egui::Align::Min);
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(layout));
    card(ui).inner_margin(margin).show(&mut child, |ui| {
        ui.set_min_size(ui.available_size());
        add(ui);
    });
}

/// Carte dans toute la place restante.
pub fn card_rest(ui: &mut egui::Ui, margin: Margin, add: impl FnOnce(&mut egui::Ui)) {
    let (rect, _) = ui.allocate_exact_size(ui.available_size(), egui::Sense::hover());
    card_at(ui, rect, margin, add);
}

/// Carte dessinée à la main ; `chosen` : bord bleu de deux points.
pub fn paint_card(painter: &Painter, rect: Rect, palette: &Palette, fill: Color32, chosen: bool) {
    if palette.shadow {
        painter.add(CARD_SHADOW.as_shape(rect, 12));
    }
    let stroke = if chosen {
        Stroke::new(2.0, palette.accent)
    } else {
        Stroke::new(1.0, palette.line)
    };
    painter.rect(rect, 12, fill, stroke, StrokeKind::Inside);
}

/// Icône bleue sur un carré arrondi pâle.
pub fn badge(painter: &Painter, center: egui::Pos2, icon: Icon, palette: &Palette) {
    let rect = Rect::from_center_size(center, Vec2::splat(BADGE));
    painter.rect_filled(rect, 10, palette.accent_soft);
    let icon_rect = Rect::from_center_size(center, Vec2::splat(22.0));
    icons::paint(painter, icon_rect, icon, palette.accent_ink);
}

pub const BADGE: f32 = 42.0;

/// Barre de proportion : `part` de 0 à 1.
pub fn gauge(painter: &Painter, rect: Rect, part: f32, fill: Color32, track: Color32) {
    let radius = rect.height() / 2.0;
    painter.rect_filled(rect, radius, track);
    let width = rect.width() * part.clamp(0.0, 1.0);
    // Sous un demi-point, rien : « 0,0 % » ne montre pas de barre.
    if width >= 0.5 {
        let part = Rect::from_min_size(rect.min, Vec2::new(width, rect.height()));
        painter.rect_filled(part, radius, fill);
    }
}

/// Bandeau d'erreur ou d'alerte, sur son fond pâle.
pub fn notice(tint: &Tint) -> Frame {
    Frame::new()
        .fill(tint.background)
        .stroke(Stroke::new(1.0, tint.line))
        .corner_radius(10)
        .inner_margin(Margin::symmetric(14, 8))
}

/// Texte d'un bandeau, avec son icône à gauche.
pub fn message(
    ui: &mut egui::Ui,
    frame: Frame,
    icon: Icon,
    strong: Color32,
    ink: Color32,
    text: &str,
) {
    frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_top(|ui| {
            let (rect, _) = ui.allocate_exact_size(Vec2::splat(icons::SIZE), egui::Sense::hover());
            icons::paint(ui.painter(), rect, icon, strong);
            ui.add_space(4.0);
            ui.add(egui::Label::new(egui::RichText::new(text).color(ink)).wrap());
        });
    });
}

/// Case à cocher : contour gris au repos, fond bleu une fois cochée.
pub fn checkbox(ui: &mut egui::Ui, checked: &mut bool, text: impl Into<String>) -> Response {
    let palette = Palette::of(ui);
    let before = ui.style().clone();
    let (fill, border) = if *checked {
        (palette.accent, palette.accent)
    } else {
        (palette.field, palette.neutral)
    };
    let text = egui::RichText::new(text).color(palette.ink);
    let widgets = &mut ui.visuals_mut().widgets;
    for w in [
        &mut widgets.noninteractive,
        &mut widgets.inactive,
        &mut widgets.hovered,
        &mut widgets.active,
    ] {
        w.bg_fill = fill;
        w.bg_stroke = Stroke::new(1.5, border);
        w.fg_stroke = Stroke::new(2.0, Color32::WHITE);
    }
    let response = ui.checkbox(checked, text);
    ui.set_style(before);
    response
}

/// Hauteur d'un champ de saisie.
pub const FIELD: f32 = 34.0;

/// Champ de saisie, de la hauteur des boutons voisins.
pub fn field(edit: egui::TextEdit<'_>) -> egui::TextEdit<'_> {
    edit.min_size(Vec2::new(0.0, FIELD))
        .align(egui::Align2::LEFT_CENTER)
}

/// Très peu de hauteur (petite fenêtre et fort zoom) : les marges cèdent la place au texte.
fn tight(ctx: &egui::Context) -> bool {
    ctx.content_rect().height() < 260.0
}

/// Fenêtre interne, au-dessus d'un voile ; `width` au plus.
pub fn modal(ctx: &egui::Context, name: &str, width: f32, add: impl FnOnce(&mut egui::Ui)) {
    let palette = Palette::from(&ctx.global_style().visuals);
    let margin = if tight(ctx) {
        8
    } else if ctx.content_rect().width() < COMFORTABLE {
        16
    } else {
        24
    };
    let frame = Frame::new()
        .fill(palette.card)
        .stroke(Stroke::new(1.0, palette.line))
        .corner_radius(14)
        .inner_margin(margin);
    let room = ctx.content_rect().width() - 2.0 * f32::from(margin) - 16.0;
    egui::Modal::new(egui::Id::unique(name))
        .frame(frame)
        .backdrop_color(style::veil())
        .show(ctx, |ui| {
            ui.set_max_width(width.min(room));
            if tight(ctx) {
                ui.spacing_mut().item_spacing.y = 2.0;
                let title = Weight::SemiBold.font(style::BODY_SIZE + 1.5);
                ui.style_mut()
                    .text_styles
                    .insert(egui::TextStyle::Heading, title);
            }
            add(ui);
        });
}

/// Boutons d'une fenêtre interne, en bas à droite : l'action d'abord, « Annuler » à sa gauche.
pub fn dialog_buttons(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    ui.add_space(if tight(ui.ctx()) { 0.0 } else { 14.0 });
    let size = Vec2::new(ui.available_width(), 38.0);
    let layout = egui::Layout::right_to_left(egui::Align::Center);
    ui.allocate_ui_with_layout(size, layout, |ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        add(ui);
    });
}

/// Fin du nom toujours lisible, en plus de l'extension.
const TAIL: usize = 5;
/// Plus longue extension gardée, point compris (« .scandisk »).
const EXTENSION: usize = 9;

/// `text`, coupé au milieu s'il dépasse `width` : le début, « … », puis la fin avec
/// l'extension. Sans la place de cette fin, seulement le début ; jamais plus large que `width`.
pub fn elide(painter: &Painter, text: &str, font: &FontId, width: f32) -> String {
    let measure = measure(painter, font);
    middle(text, width, &measure).unwrap_or_else(|| start(text, width, &measure))
}

/// Un libellé, coupé à la fin : son début le fait reconnaître, et il n'a pas d'extension.
pub fn elide_label(painter: &Painter, text: &str, font: &FontId, width: f32) -> String {
    label(text, width, measure(painter, font))
}

fn label(text: &str, width: f32, measure: impl Fn(&str) -> f32) -> String {
    if measure(text) <= width {
        return text.to_owned();
    }
    start(text, width, measure)
}

/// Comme `elide`, mais rien si même la fin du nom ne tient pas dans `width`.
pub fn elide_or_nothing(painter: &Painter, text: &str, font: &FontId, width: f32) -> String {
    middle(text, width, measure(painter, font)).unwrap_or_default()
}

fn measure(painter: &Painter, font: &FontId) -> impl Fn(&str) -> f32 {
    move |text| {
        let galley = painter.layout_no_wrap(text.to_owned(), font.clone(), Color32::WHITE);
        galley.size().x
    }
}

/// Le début de `text` et « … », rien si même « … » ne tient pas.
fn start(text: &str, width: f32, measure: impl Fn(&str) -> f32) -> String {
    let chars: Vec<char> = text.chars().collect();
    let cut = |kept: usize| {
        let head: String = chars[..kept].iter().collect();
        format!("{}…", head.trim_end())
    };
    let kept = (0..chars.len())
        .take_while(|&kept| measure(&cut(kept)) <= width)
        .last();
    kept.map(cut).unwrap_or_default()
}

fn middle(text: &str, width: f32, measure: impl Fn(&str) -> f32) -> Option<String> {
    let chars: Vec<char> = text.chars().collect();
    let extension = text
        .rfind('.')
        .map(|at| text[at..].chars().count())
        .filter(|&length| (2..=EXTENSION).contains(&length))
        .unwrap_or(0);
    let least = extension + TAIL;
    if measure(text) <= width {
        return Some(text.to_owned());
    }
    if chars.len() <= least + 1 {
        return None;
    }
    let cut = |kept: usize| {
        let tail = least.max(kept / 2);
        let head: String = chars[..kept - tail].iter().collect();
        let end: String = chars[chars.len() - tail..].iter().collect();
        format!("{}…{}", head.trim_end(), end.trim_start())
    };
    let (mut low, mut high) = (least, chars.len() - 1);
    while low < high {
        let half = (low + high).div_ceil(2);
        if measure(&cut(half)) <= width {
            low = half;
        } else {
            high = half - 1;
        }
    }
    let shown = cut(low);
    (measure(&shown) <= width).then_some(shown)
}

/// Texte entier au survol d'une ligne dont le nom est affiché coupé.
pub fn whole_on_hover(response: &Response, shown: &str, whole: &str) {
    if shown != whole {
        response.clone().on_hover_text(whole);
    }
}

/// Libellé coupé au milieu dans `width` ; texte entier au survol.
pub fn elided_label(ui: &mut egui::Ui, text: &str, color: Color32, width: f32) -> Response {
    let font = egui::TextStyle::Body.resolve(ui.style());
    let shown = elide(ui.painter(), text, &font, width);
    let label = egui::Label::new(egui::RichText::new(&shown).color(color));
    let response = ui.add(label.wrap_mode(egui::TextWrapMode::Extend));
    if shown == text {
        response
    } else {
        response.on_hover_text(text)
    }
}

/// Ligne de `height` points : libellés, champs et boutons centrés sur la même ligne.
pub fn row<R>(ui: &mut egui::Ui, height: f32, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let before = std::mem::replace(&mut ui.spacing_mut().interact_size.y, height);
    let inner = ui.horizontal(|ui| {
        ui.spacing_mut().interact_size.y = before;
        add(ui)
    });
    ui.spacing_mut().interact_size.y = before;
    inner.inner
}

/// Un libellé et son champ, gardés ensemble quand la barre passe à la ligne.
pub fn together<R>(ui: &mut egui::Ui, salt: &str, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let id = ui.scope_id().with(salt);
    let known: Option<f32> = ui.data(|data| data.get_temp(id));
    let started = ui.cursor().left() > ui.max_rect().left() + 1.0;
    if started && known.is_some_and(|width| width > ui.available_size_before_wrap().x) {
        ui.end_row();
    }
    let mut width = 0.0;
    let inner = row(ui, FIELD, |ui| {
        let inner = add(ui);
        width = ui.min_rect().width();
        inner
    });
    if known != Some(width) {
        ui.data_mut(|data| data.insert_temp(id, width));
        ui.ctx().request_repaint();
    }
    inner
}

/// Dernier geste fait au clavier (Tab, flèches) plutôt qu'à la souris.
fn keyboard_id() -> egui::Id {
    egui::Id::unique("keyboard-navigation")
}

/// À la fin d'une zone qui défile : l'élément qu'elle contient, quand le clavier l'atteint, est
/// amené à l'écran.
pub fn follow_focus(ui: &mut egui::Ui) {
    let Some(reached) = ringed(ui.ctx()).filter(Response::gained_focus) else {
        return;
    };
    // Un élément d'à côté est visible, mais hors de la zone ; un élément défilé n'a plus rien de
    // visible.
    let seen = reached.interact_rect;
    let inside = reached.layer_id == ui.layer_id()
        && ui.min_rect().intersects(reached.rect)
        && (!seen.is_positive() || ui.clip_rect().contains_rect(seen));
    if inside {
        ui.scroll_to_rect(reached.rect, None);
    }
}

/// Donne le clavier à `response` et le montre, même après un clic.
pub fn focus(response: &Response) {
    response.request_focus();
    let shown = |data: &mut egui::util::IdTypeMap| data.insert_temp(keyboard_id(), true);
    response.ctx.data_mut(shown);
}

/// Retient si le dernier geste vient du clavier. À appeler avant de dessiner l'image : [`focus`]
/// a ensuite le dernier mot, même si le clic qui ouvre une fenêtre est dans la même image.
pub fn note_keyboard(ctx: &egui::Context) {
    let (key, click) = ctx.input(|input| {
        let keys = [
            Key::Tab,
            Key::ArrowUp,
            Key::ArrowDown,
            Key::ArrowLeft,
            Key::ArrowRight,
        ];
        let key = keys.into_iter().any(|key| input.key_pressed(key));
        (key, input.pointer.any_pressed())
    });
    if key || click {
        ctx.data_mut(|data| data.insert_temp(keyboard_id(), key && !click));
    }
}

/// L'élément entouré, s'il y en a un.
pub fn ringed(ctx: &egui::Context) -> Option<Response> {
    let shown: Option<bool> = ctx.data(|data| data.get_temp(keyboard_id()));
    let focused = ctx.memory(egui::Memory::focused);
    focused
        .filter(|_| shown == Some(true))
        .and_then(|id| ctx.read_response(id))
}

/// Cadre autour de l'élément atteint au clavier ; rien après un clic. À appeler une fois
/// l'image dessinée.
pub fn focus_ring(ctx: &egui::Context) {
    let Some(response) = ringed(ctx) else {
        return;
    };
    let rect = response.interact_rect;
    // Dans une liste, le cadre reste dans sa ligne ; ailleurs, il entoure l'élément.
    let around = if rect.width() > 10.0 * rect.height() {
        rect
    } else {
        rect.expand(4.0)
    };
    let sidebar = ctx
        .data(|data| data.get_temp::<(egui::LayerId, Rect)>(sidebar_id()))
        .is_some_and(|(layer, area)| response.layer_id == layer && area.contains_rect(rect));
    let color = if sidebar {
        NAV_FOCUS
    } else {
        Palette::from(&ctx.global_style().visuals).accent
    };
    ctx.layer_painter(response.layer_id).rect_stroke(
        around,
        9.0,
        Stroke::new(2.0, color),
        StrokeKind::Inside,
    );
}

/// Place de la barre latérale : le cadre du clavier y est plus clair.
fn sidebar_id() -> egui::Id {
    egui::Id::unique("sidebar-area")
}

pub fn set_sidebar(ctx: &egui::Context, layer: egui::LayerId, area: Rect) {
    ctx.data_mut(|data| data.insert_temp(sidebar_id(), (layer, area)));
}

/// Maj + F10 ou touche Menu.
fn menu_key(ctx: &egui::Context) -> bool {
    ctx.input_mut(|input| {
        input.key_pressed(Key::Menu) || input.consume_key(Modifiers::SHIFT, Key::F10)
    })
}

/// Menu du clic droit d'un élément. Au clavier, il s'ouvre sous l'élément qui a le focus.
pub fn item_menu(response: &Response, add: impl FnOnce(&mut egui::Ui)) {
    let ctx = &response.ctx;
    let id = Popup::default_response_id(response).with("keyboard");
    let asked = response.has_focus() && menu_key(ctx);
    if asked || response.secondary_clicked() {
        ctx.data_mut(|data| data.insert_temp(id, asked));
    }
    let popup = Popup::context_menu(response);
    let popup = match ctx.data(|data| data.get_temp::<bool>(id)) {
        Some(true) => popup
            .open_memory(asked.then_some(SetOpenCommand::Bool(true)))
            .at_position(response.interact_rect.left_bottom() + egui::vec2(48.0, 0.0)),
        _ => popup,
    };
    popup.show(add);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cut(text: &str, width: usize) -> String {
        let measure = |text: &str| text.chars().count() as f32;
        let width = width as f32;
        middle(text, width, measure).unwrap_or_else(|| start(text, width, measure))
    }

    #[test]
    fn long_labels_keep_their_beginning() {
        let cut = |width: usize| {
            label("Images disque et machines", width as f32, |text| {
                text.chars().count() as f32
            })
        };
        assert_eq!(cut(25), "Images disque et machines");
        assert_eq!(cut(18), "Images disque et…");
        assert_eq!(cut(0), "");
    }

    #[test]
    fn long_names_keep_their_number_and_extension() {
        let name = "Album de famille version définitive 42.jpg";
        assert_eq!(cut(name, 60), name);
        let shown = cut(name, 20);
        assert!(shown.chars().count() <= 20, "{shown}");
        assert!(shown.starts_with("Album"), "{shown}");
        assert!(shown.ends_with("ve 42.jpg"), "{shown}");
        assert_eq!(cut(name, 10), "…ve 42.jpg");
        assert_eq!(cut(name, 7), "Album…", "pas la place de la fin");
        assert_eq!(cut("photo.jpg", 9), "photo.jpg");
        assert_eq!(cut("photo.jpg", 6), "photo…", "nom court coupé aussi");
        assert_eq!(cut("photo.jpg", 1), "…");
        assert_eq!(cut("photo.jpg", 0), "");
        assert_eq!(cut("sauvegarde-2026", 9), "sau…-2026");
        assert_eq!(cut("Rapport. Version finale signée", 8), "Ra…ignée");
        assert_eq!(
            cut("日本語の長い名前のファイル.png", 12),
            "日本…のファイル.png"
        );
    }
}
