//! Thème de l'application : une seule couleur d'accent (bleu) et des gris neutres, trois
//! tailles de texte, espacements de 4, 8 et 16 px, et palette des types de fichiers (une
//! couleur fixe par catégorie, la même partout). Les couleurs vives sont réservées aux
//! données ; l'orange et le rouge, aux alertes.

use eframe::egui::{self, Color32, FontId, TextStyle, Theme, Vec2};
use scandisk_core::categories::Category;

/// Couleur d'accent de ScanDisk, proche du bleu de Windows 11.
pub const ACCENT: Color32 = Color32::from_rgb(0x3b, 0x5b, 0xdb);
/// Alerte modérée (disque presque plein) et alerte forte (plein, accès refusé).
pub const WARNING: Color32 = Color32::from_rgb(0xe0, 0x8a, 0x1e);
pub const DANGER: Color32 = Color32::from_rgb(0xd6, 0x3a, 0x3a);
/// Texte de la taille clé (« 382 Gio »), du texte courant et du texte secondaire.
pub const KEY_SIZE: f32 = 20.0;
pub const BODY_SIZE: f32 = 13.0;
pub const SMALL_SIZE: f32 = 12.0;

/// Applique le thème aux deux variantes (clair et sombre).
pub fn apply(ctx: &egui::Context) {
    ctx.all_styles_mut(|style| {
        style.text_styles = [
            (TextStyle::Heading, FontId::proportional(KEY_SIZE)),
            (TextStyle::Body, FontId::proportional(BODY_SIZE)),
            (TextStyle::Button, FontId::proportional(BODY_SIZE)),
            (TextStyle::Small, FontId::proportional(SMALL_SIZE)),
            (TextStyle::Monospace, FontId::monospace(BODY_SIZE)),
        ]
        .into();
        style.spacing.item_spacing = Vec2::new(8.0, 4.0);
        style.spacing.button_padding = Vec2::new(8.0, 4.0);
        style.spacing.interact_size.y = 24.0;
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
        v.panel_fill = Color32::from_rgb(0x1c, 0x1e, 0x22);
        v.window_fill = Color32::from_rgb(0x24, 0x27, 0x2c);
        v.faint_bg_color = Color32::from_rgb(0x22, 0x25, 0x2a);
        v.extreme_bg_color = Color32::from_rgb(0x15, 0x17, 0x1a);
        v.selection.bg_fill = Color32::from_rgb(0x27, 0x37, 0x66);
        v.selection.stroke.color = Color32::WHITE;
        v.widgets.inactive.weak_bg_fill = Color32::from_rgb(0x2b, 0x2e, 0x34);
        v.widgets.hovered.weak_bg_fill = Color32::from_rgb(0x31, 0x35, 0x3d);
        v.widgets.active.weak_bg_fill = Color32::from_rgb(0x27, 0x37, 0x66);
        v.window_stroke.color = Color32::from_rgb(0x34, 0x38, 0x40);
        v.widgets.noninteractive.bg_stroke.color = Color32::from_rgb(0x30, 0x34, 0x3b);
        v.hyperlink_color = Color32::from_rgb(0x8c, 0xa4, 0xf5);
        // Texte quasi blanc : le gris par défaut d'egui manque de contraste sur fond sombre.
        v.widgets.noninteractive.fg_stroke.color = Color32::from_rgb(0xe6, 0xe9, 0xed);
        v.widgets.inactive.fg_stroke.color = Color32::from_rgb(0xec, 0xef, 0xf2);
        v.widgets.hovered.fg_stroke.color = Color32::WHITE;
        v.weak_text_color = Some(Color32::from_rgb(0xa7, 0xb0, 0xba));
    });
    ctx.style_mut_of(Theme::Light, |style| {
        let v = &mut style.visuals;
        v.panel_fill = Color32::from_rgb(0xfa, 0xfa, 0xfb);
        v.window_fill = Color32::WHITE;
        v.faint_bg_color = Color32::from_rgb(0xf3, 0xf4, 0xf6);
        v.extreme_bg_color = Color32::from_rgb(0xec, 0xee, 0xf1);
        v.selection.bg_fill = Color32::from_rgb(0xe2, 0xe8, 0xfb);
        v.selection.stroke.color = Color32::from_rgb(0x1b, 0x2a, 0x63);
        v.widgets.inactive.weak_bg_fill = Color32::from_rgb(0xf0, 0xf1, 0xf3);
        v.widgets.hovered.weak_bg_fill = Color32::from_rgb(0xe8, 0xeb, 0xf0);
        v.widgets.active.weak_bg_fill = Color32::from_rgb(0xe2, 0xe8, 0xfb);
        v.window_stroke.color = Color32::from_rgb(0xe1, 0xe4, 0xe8);
        v.widgets.noninteractive.bg_stroke.color = Color32::from_rgb(0xe4, 0xe7, 0xeb);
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
        Category::Games => "🎮",
        Category::Development => "🛠",
        Category::Font => "🔤",
        Category::AppData => "🗃",
        Category::System => "🖥",
        Category::Trash => "🗑",
        Category::Other => "📃",
    }
}

/// Couleur d'occupation d'un volume : l'accent tant que tout va bien, l'orange au-delà de
/// 90 % et le rouge à 95 % (un disque rempli à 82 % n'est pas une alerte).
pub fn usage_color(fraction: f32) -> Color32 {
    if fraction >= 0.95 {
        DANGER
    } else if fraction >= 0.90 {
        WARNING
    } else {
        ACCENT
    }
}

/// Mélange une couleur avec la transparence (pour les barres en arrière-plan du texte).
pub fn translucent(color: Color32, alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha)
}
