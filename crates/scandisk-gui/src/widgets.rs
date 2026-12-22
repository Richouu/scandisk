//! Petits éléments communs aux écrans : noms coupés au milieu, cadre de l'élément atteint au
//! clavier, réglages qui passent ensemble à la ligne, menu du clic droit au clavier.

use eframe::egui::{
    self, Color32, FontId, Key, Modifiers, Painter, Popup, Response, SetOpenCommand,
};

use crate::style;

/// Fin du nom toujours lisible, en plus de l'extension.
const TAIL: usize = 5;
/// Plus longue extension gardée, point compris (« .scandisk »).
const EXTENSION: usize = 9;

/// `text`, coupé au milieu s'il dépasse `width` : le début, « … », puis la fin avec
/// l'extension.
pub fn elide(painter: &Painter, text: &str, font: &FontId, width: f32) -> String {
    middle(text, width, |text| {
        let galley = painter.layout_no_wrap(text.to_owned(), font.clone(), Color32::WHITE);
        galley.size().x
    })
}

/// Comme `elide`, mais rien si même la fin du nom ne tient pas dans `width`.
pub fn elide_or_nothing(painter: &Painter, text: &str, font: &FontId, width: f32) -> String {
    let shown = elide(painter, text, font, width);
    let galley = painter.layout_no_wrap(shown.clone(), font.clone(), Color32::WHITE);
    if galley.size().x <= width {
        shown
    } else {
        String::new()
    }
}

fn middle(text: &str, width: f32, measure: impl Fn(&str) -> f32) -> String {
    let chars: Vec<char> = text.chars().collect();
    let extension = text
        .rfind('.')
        .map(|at| text[at..].chars().count())
        .filter(|&length| (2..=EXTENSION).contains(&length))
        .unwrap_or(0);
    let least = extension + TAIL;
    if chars.len() <= least + 1 || measure(text) <= width {
        return text.to_owned();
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
    cut(low)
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

/// Un libellé et son champ, gardés ensemble quand la barre passe à la ligne.
pub fn together<R>(ui: &mut egui::Ui, salt: &str, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let id = ui.scope_id().with(salt);
    let known: Option<f32> = ui.data(|data| data.get_temp(id));
    let started = ui.cursor().left() > ui.max_rect().left() + 1.0;
    if started && known.is_some_and(|width| width > ui.available_size_before_wrap().x) {
        ui.end_row();
    }
    let inner = ui.horizontal(add);
    let width = inner.response.rect.width();
    if known != Some(width) {
        ui.data_mut(|data| data.insert_temp(id, width));
        ui.ctx().request_repaint();
    }
    inner.inner
}

/// Dernier geste fait au clavier (Tab, flèches) plutôt qu'à la souris.
fn keyboard_id() -> egui::Id {
    egui::Id::unique("keyboard-navigation")
}

/// Cadre autour de l'élément atteint au clavier ; rien après un clic. À appeler une fois
/// l'image dessinée.
pub fn focus_ring(ctx: &egui::Context) {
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
    let shown: Option<bool> = ctx.data(|data| data.get_temp(keyboard_id()));
    let focused = ctx.memory(egui::Memory::focused);
    let Some(response) = focused
        .filter(|_| shown == Some(true))
        .and_then(|id| ctx.read_response(id))
    else {
        return;
    };
    let color = if ctx.global_style().visuals.dark_mode {
        style::FOCUS_DARK
    } else {
        style::ACCENT
    };
    ctx.layer_painter(response.layer_id).rect_stroke(
        response.interact_rect,
        6.0,
        egui::Stroke::new(2.0, color),
        egui::StrokeKind::Inside,
    );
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
        middle(text, width as f32, |text| text.chars().count() as f32)
    }

    #[test]
    fn long_names_keep_their_number_and_extension() {
        let name = "Album de famille version définitive 42.jpg";
        assert_eq!(cut(name, 60), name);
        let shown = cut(name, 20);
        assert!(shown.chars().count() <= 20, "{shown}");
        assert!(shown.starts_with("Album"), "{shown}");
        assert!(shown.ends_with("ve 42.jpg"), "{shown}");
        assert_eq!(cut(name, 1), "…ve 42.jpg", "la fin reste même sans place");
        assert_eq!(cut("photo.jpg", 1), "photo.jpg", "nom court entier");
        assert_eq!(cut("sauvegarde-2026", 9), "sau…-2026");
        assert_eq!(cut("Rapport. Version finale signée", 8), "Ra…ignée");
        assert_eq!(
            cut("日本語の長い名前のファイル.png", 12),
            "日本…のファイル.png"
        );
    }
}
