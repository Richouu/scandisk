//! Thème de l'application : couleur d'accent (le turquoise de l'icône), tailles de
//! texte, espacements, et palette des types de fichiers (une couleur et une icône
//! par catégorie, lisibles en thème clair comme sombre).

use eframe::egui::{self, Color32, FontId, TextStyle, Theme, Vec2};
use scandisk_core::categories::Category;

/// Couleur d'accent de ScanDisk.
pub const ACCENT: Color32 = Color32::from_rgb(0x2a, 0xb7, 0xa9);

/// Applique le thème aux deux variantes (clair et sombre).
pub fn apply(ctx: &egui::Context) {
    ctx.all_styles_mut(|style| {
        style.text_styles = [
            (TextStyle::Heading, FontId::proportional(22.0)),
            (TextStyle::Body, FontId::proportional(14.5)),
            (TextStyle::Button, FontId::proportional(14.5)),
            (TextStyle::Small, FontId::proportional(12.0)),
            (TextStyle::Monospace, FontId::monospace(13.5)),
        ]
        .into();
        style.spacing.item_spacing = Vec2::new(8.0, 6.0);
        style.spacing.button_padding = Vec2::new(10.0, 5.0);
        style.spacing.interact_size.y = 26.0;
        let radius = egui::CornerRadius::same(6);
        let widgets = &mut style.visuals.widgets;
        for w in [
            &mut widgets.noninteractive,
            &mut widgets.inactive,
            &mut widgets.hovered,
            &mut widgets.active,
            &mut widgets.open,
        ] {
            w.corner_radius = radius;
        }
        style.visuals.hyperlink_color = ACCENT;
    });
    ctx.style_mut_of(Theme::Dark, |style| {
        let v = &mut style.visuals;
        v.panel_fill = Color32::from_rgb(0x1b, 0x1e, 0x24);
        v.window_fill = Color32::from_rgb(0x22, 0x26, 0x2d);
        v.faint_bg_color = Color32::from_rgb(0x22, 0x26, 0x2d);
        v.extreme_bg_color = Color32::from_rgb(0x13, 0x15, 0x19);
        v.selection.bg_fill = Color32::from_rgb(0x1d, 0x63, 0x5d);
        v.selection.stroke.color = Color32::WHITE;
        v.widgets.inactive.weak_bg_fill = Color32::from_rgb(0x2a, 0x2f, 0x37);
        v.widgets.hovered.weak_bg_fill = Color32::from_rgb(0x2c, 0x38, 0x3e);
        // Texte quasi blanc : le gris par défaut d'egui manque de contraste sur fond sombre.
        v.widgets.noninteractive.fg_stroke.color = Color32::from_rgb(0xe6, 0xe9, 0xed);
        v.widgets.inactive.fg_stroke.color = Color32::from_rgb(0xec, 0xef, 0xf2);
        v.widgets.hovered.fg_stroke.color = Color32::WHITE;
        v.weak_text_color = Some(Color32::from_rgb(0xa7, 0xb0, 0xba));
    });
    ctx.style_mut_of(Theme::Light, |style| {
        let v = &mut style.visuals;
        v.panel_fill = Color32::from_rgb(0xf6, 0xf7, 0xf9);
        v.window_fill = Color32::WHITE;
        v.faint_bg_color = Color32::from_rgb(0xee, 0xf1, 0xf4);
        v.extreme_bg_color = Color32::from_rgb(0xe3, 0xe7, 0xec);
        v.selection.bg_fill = Color32::from_rgb(0xc4, 0xeb, 0xe6);
        v.selection.stroke.color = Color32::from_rgb(0x0b, 0x3d, 0x38);
        v.widgets.inactive.weak_bg_fill = Color32::from_rgb(0xe6, 0xea, 0xee);
        v.widgets.hovered.weak_bg_fill = Color32::from_rgb(0xdc, 0xf1, 0xee);
        // Texte quasi noir, texte secondaire gris foncé (toujours lisible sur fond clair).
        v.widgets.noninteractive.fg_stroke.color = Color32::from_rgb(0x1c, 0x21, 0x27);
        v.widgets.inactive.fg_stroke.color = Color32::from_rgb(0x1c, 0x21, 0x27);
        v.widgets.hovered.fg_stroke.color = Color32::BLACK;
        v.weak_text_color = Some(Color32::from_rgb(0x5a, 0x65, 0x70));
    });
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

/// Couleur d'une catégorie de fichiers (assez saturée pour les deux thèmes).
pub fn category_color(category: Category) -> Color32 {
    match category {
        Category::Video => Color32::from_rgb(0xf0, 0x6a, 0x2a),
        Category::Image => Color32::from_rgb(0xe0, 0x4f, 0x8a),
        Category::Audio => Color32::from_rgb(0xa8, 0x5c, 0xe0),
        Category::Archive => Color32::from_rgb(0xf2, 0xa9, 0x1c),
        Category::Mail => Color32::from_rgb(0x2f, 0x86, 0xe0),
        Category::Document => Color32::from_rgb(0x3d, 0xb0, 0x5c),
        Category::DiskImage => Color32::from_rgb(0x6e, 0x6a, 0xe8),
        Category::Program => Color32::from_rgb(0x26, 0xa6, 0x9a),
        Category::Database => Color32::from_rgb(0x8c, 0xb8, 0x2a),
        Category::Backup => Color32::from_rgb(0xc2, 0x7c, 0x4e),
        Category::Temporary => Color32::from_rgb(0x9a, 0xa3, 0xad),
        Category::Other => Color32::from_rgb(0x7d, 0x86, 0x91),
    }
}

/// Couleur d'une tranche d'âge : du turquoise (récent) au rouge (très ancien).
pub fn age_color(bucket: scandisk_core::filter::AgeBucket) -> Color32 {
    use scandisk_core::filter::AgeBucket;
    match bucket {
        AgeBucket::LessThanMonth => ACCENT,
        AgeBucket::OneToSixMonths => Color32::from_rgb(0x2f, 0x86, 0xe0),
        AgeBucket::SixToTwelveMonths => Color32::from_rgb(0x8a, 0x6c, 0xe8),
        AgeBucket::OneToThreeYears => Color32::from_rgb(0xf0, 0x9a, 0x2a),
        AgeBucket::MoreThanThreeYears => Color32::from_rgb(0xe0, 0x4b, 0x3c),
        AgeBucket::Unknown => Color32::from_rgb(0x9a, 0xa3, 0xad),
    }
}

/// Icône d'une catégorie de fichiers.
pub fn category_icon(category: Category) -> &'static str {
    match category {
        Category::Video => "🎬",
        Category::Image => "🖼",
        Category::Audio => "🎵",
        Category::Archive => "📦",
        Category::Mail => "✉",
        Category::Document => "📄",
        Category::DiskImage => "💿",
        Category::Program => "⚙",
        Category::Database => "🗄",
        Category::Backup => "💾",
        Category::Temporary => "🧹",
        Category::Other => "📃",
    }
}

/// Couleur d'occupation d'un volume : accent, puis orange au-delà de 75 %, rouge à 90 %.
pub fn usage_color(fraction: f32) -> Color32 {
    if fraction >= 0.90 {
        Color32::from_rgb(0xe0, 0x4b, 0x3c)
    } else if fraction >= 0.75 {
        Color32::from_rgb(0xf0, 0x9a, 0x2a)
    } else {
        ACCENT
    }
}

/// Mélange une couleur avec la transparence (pour les barres en arrière-plan du texte).
pub fn translucent(color: Color32, alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha)
}
