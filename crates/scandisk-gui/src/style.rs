//! Thème de l'application : tailles de texte, espacements et couleurs de `palette.rs`, et palette
//! des types de fichiers (une couleur fixe par catégorie, la même partout). Les couleurs vives
//! sont réservées aux données ; l'orange et le rouge, aux alertes.

use eframe::egui::{self, Color32, FontId, Margin, Shadow, Stroke, TextStyle, Theme, Vec2};
use scandisk_core::categories::Category;

use crate::fonts::{self, Weight};
use crate::palette::{DARK, LIGHT, NAV_VEIL};

/// Titre d'une fenêtre ou chiffre important, texte courant, bouton et texte secondaire.
pub const KEY_SIZE: f32 = 20.0;
pub const SECTION_SIZE: f32 = 14.0;
pub const BODY_SIZE: f32 = 13.5;
pub const BUTTON_SIZE: f32 = 13.0;
pub const SMALL_SIZE: f32 = 12.5;
/// Marges d'un bouton. Les menus d'egui les remettent presque à zéro.
pub const BUTTON_PADDING: Vec2 = Vec2::new(13.0, 8.0);

/// Applique le thème aux deux variantes (clair et sombre).
pub fn apply(ctx: &egui::Context) {
    fonts::install(ctx);
    ctx.all_styles_mut(|style| {
        style.text_styles = [
            (TextStyle::Heading, Weight::SemiBold.font(KEY_SIZE)),
            (TextStyle::Body, FontId::proportional(BODY_SIZE)),
            (TextStyle::Button, Weight::Medium.font(BUTTON_SIZE)),
            (TextStyle::Small, FontId::proportional(SMALL_SIZE)),
            (TextStyle::Monospace, FontId::monospace(BODY_SIZE)),
        ]
        .into();
        let spacing = &mut style.spacing;
        spacing.item_spacing = Vec2::new(8.0, 4.0);
        spacing.button_padding = BUTTON_PADDING;
        spacing.interact_size.y = 24.0;
        spacing.icon_width = 18.0;
        spacing.icon_width_inner = 10.0;
        spacing.icon_spacing = 8.0;
        spacing.menu_margin = Margin::same(6);
        spacing.window_margin = Margin::same(24);
        let scroll = &mut spacing.scroll;
        scroll.dormant_handle_opacity = 0.2;
        scroll.active_handle_opacity = 0.3;
        scroll.interact_handle_opacity = 0.5;
        let v = &mut style.visuals;
        v.disabled_alpha = 0.45;
        v.menu_corner_radius = 10.into();
        v.window_corner_radius = 14.into();
        let widgets = &mut v.widgets;
        for w in [
            &mut widgets.noninteractive,
            &mut widgets.inactive,
            &mut widgets.hovered,
            &mut widgets.active,
            &mut widgets.open,
        ] {
            w.corner_radius = 7.into();
            w.expansion = 0.0;
        }
    });
    for (theme, palette) in [(Theme::Light, &LIGHT), (Theme::Dark, &DARK)] {
        ctx.style_mut_of(theme, |style| {
            let v = &mut style.visuals;
            v.panel_fill = palette.background;
            v.window_fill = palette.card;
            v.faint_bg_color = palette.background;
            v.extreme_bg_color = palette.field;
            v.selection.bg_fill = palette.accent_soft;
            v.selection.stroke = Stroke::new(1.5, palette.accent_ink);
            v.hyperlink_color = palette.accent_ink;
            v.weak_text_color = Some(palette.muted);
            v.warn_fg_color = palette.warning.ink;
            v.error_fg_color = palette.danger.ink;
            v.window_stroke = Stroke::new(1.0, palette.menu_line);
            v.popup_shadow = Shadow {
                offset: [0, 4],
                blur: 16,
                spread: 0,
                color: Color32::from_black_alpha(if palette.shadow { 28 } else { 90 }),
            };
            v.window_shadow = v.popup_shadow;
            let line = Stroke::new(1.0, palette.line);
            let widgets = &mut v.widgets;
            for w in [
                &mut widgets.noninteractive,
                &mut widgets.inactive,
                &mut widgets.hovered,
                &mut widgets.active,
                &mut widgets.open,
            ] {
                w.bg_stroke = line;
                w.fg_stroke.color = palette.ink;
                w.bg_fill = palette.field;
                w.weak_bg_fill = palette.hover;
            }
            widgets.inactive.weak_bg_fill = palette.card;
            widgets.noninteractive.weak_bg_fill = palette.card;
        });
    }
}

/// Voile derrière une fenêtre interne.
pub fn veil() -> Color32 {
    veil_of(153)
}

/// Voile plus léger, derrière la barre latérale ouverte par-dessus le contenu.
pub fn light_veil() -> Color32 {
    veil_of(102)
}

fn veil_of(alpha: u8) -> Color32 {
    let [r, g, b] = NAV_VEIL;
    Color32::from_rgba_unmultiplied(r, g, b, alpha)
}

/// Facteur de zoom minimal et maximal de l'interface (loupe, Ctrl + molette).
pub const ZOOM_MIN: f32 = 0.7;
pub const ZOOM_MAX: f32 = 2.5;
/// Pas des boutons de la loupe.
pub const ZOOM_STEP: f32 = 0.1;

/// Applique un facteur de zoom borné (arrondi au pour cent près).
pub fn set_zoom(ctx: &egui::Context, factor: f32) {
    let clamped = factor.clamp(ZOOM_MIN, ZOOM_MAX);
    ctx.set_zoom_factor((clamped * 100.0).round() / 100.0);
}

/// Couleur d'une catégorie de fichiers (définie dans le moteur, partagée avec le
/// rapport HTML).
pub fn category_color(category: Category) -> Color32 {
    let [r, g, b] = category.rgb();
    Color32::from_rgb(r, g, b)
}

/// Couleur d'une tranche d'âge : du turquoise (récent) au rouge (très ancien).
pub fn age_color(bucket: scandisk_core::filter::AgeBucket) -> Color32 {
    use scandisk_core::filter::AgeBucket;
    match bucket {
        AgeBucket::LessThanMonth => Color32::from_rgb(0x3b, 0x5b, 0xdb),
        AgeBucket::OneToSixMonths => Color32::from_rgb(0x2f, 0x86, 0xe0),
        AgeBucket::SixToTwelveMonths => Color32::from_rgb(0x8a, 0x6c, 0xe8),
        AgeBucket::OneToThreeYears => Color32::from_rgb(0xf0, 0x9a, 0x2a),
        AgeBucket::MoreThanThreeYears => Color32::from_rgb(0xe0, 0x4b, 0x3c),
        AgeBucket::Unknown => Color32::from_rgb(0x9a, 0xa3, 0xad),
    }
}

/// Mélange une couleur avec la transparence (pour les barres en arrière-plan du texte).
pub fn translucent(color: Color32, alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha)
}
