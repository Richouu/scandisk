//! Couleurs communes à la suite, en clair et en sombre. La couleur propre à ScanDisk ne sert
//! qu'au logo et à l'icône de la page ouverte.

use eframe::egui::{Color32, Ui, Visuals};

pub struct Palette {
    /// Barre latérale : fond, page ouverte, texte.
    pub nav: Color32,
    pub nav_open: Color32,
    pub nav_text: Color32,
    pub background: Color32,
    pub card: Color32,
    pub field: Color32,
    pub line: Color32,
    /// Bord d'un menu ouvert, plus marqué : il passe au-dessus d'une carte de même couleur.
    pub menu_line: Color32,
    pub hover: Color32,
    pub ink: Color32,
    pub muted: Color32,
    /// Bouton principal ; fond et texte de ce qui est choisi.
    pub accent: Color32,
    pub accent_soft: Color32,
    pub accent_ink: Color32,
    /// Barre de progression : partie pleine, fond.
    pub gauge: Color32,
    pub gauge_track: Color32,
    /// Première part d'un graphique ; petites parts regroupées.
    pub chart: Color32,
    pub others: Color32,
    /// Autre espace utilisé, espace libre.
    pub neutral: Color32,
    pub neutral_soft: Color32,
    pub warning: Tint,
    pub danger: Tint,
    /// Contrôle sans problème.
    pub good: Color32,
    pub shadow: bool,
}

/// Couleurs d'une alerte : icône, texte, trait et fond.
pub struct Tint {
    pub strong: Color32,
    pub ink: Color32,
    pub line: Color32,
    pub background: Color32,
}

const fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

/// Dans la barre latérale : texte secondaire, icône de la page ouverte, cadre du clavier, jauge.
pub const NAV_MUTED: Color32 = rgb(0x93a2c4);
pub const NAV_PAGE: Color32 = rgb(0xff9fcf);
pub const NAV_FOCUS: Color32 = rgb(0x8fa8ff);
pub const NAV_WARNING: Color32 = rgb(0xf5a940);
pub const NAV_DANGER: Color32 = rgb(0xff7b7b);
pub const NAV_GOOD: Color32 = rgb(0x5fcf8b);

/// Trait d'un bouton de la barre, fond d'une jauge et d'un bouton, survol.
pub const NAV_LINE: Color32 = rgb(0x3a4d7d);
pub const NAV_TRACK: Color32 = Color32::from_rgba_premultiplied(27, 27, 27, 27);
pub const NAV_BUTTON: Color32 = Color32::from_rgba_premultiplied(9, 9, 9, 9);
pub const NAV_HOVER: Color32 = Color32::from_rgba_premultiplied(13, 13, 13, 13);
/// Voile derrière une fenêtre interne.
pub const NAV_VEIL: [u8; 3] = [0x0b, 0x12, 0x22];

pub static LIGHT: Palette = Palette {
    nav: rgb(0x14213d),
    nav_open: rgb(0x22335a),
    nav_text: rgb(0xaebbd6),
    background: rgb(0xf5f6f9),
    card: rgb(0xffffff),
    field: rgb(0xffffff),
    line: rgb(0xe3e6ec),
    menu_line: rgb(0xc3cad6),
    hover: rgb(0xf0f2f7),
    ink: rgb(0x161b26),
    muted: rgb(0x5b6577),
    accent: rgb(0x3b5bdb),
    accent_soft: rgb(0xe8edfd),
    accent_ink: rgb(0x2b46b5),
    gauge: rgb(0x3b5bdb),
    gauge_track: rgb(0xcdd8fb),
    chart: rgb(0x3b5bdb),
    others: rgb(0xaab3c2),
    neutral: rgb(0x7a869c),
    neutral_soft: rgb(0xdfe3ea),
    warning: Tint {
        strong: rgb(0xc56a00),
        ink: rgb(0xa35700),
        line: rgb(0xf3d6a3),
        background: rgb(0xfff6e6),
    },
    danger: Tint {
        strong: rgb(0xc42b2b),
        ink: rgb(0xc42b2b),
        line: rgb(0xf0bcbc),
        background: rgb(0xfdefef),
    },
    good: rgb(0x23804f),
    shadow: true,
};

pub static DARK: Palette = Palette {
    nav: rgb(0x0e1626),
    nav_open: rgb(0x1f2f52),
    nav_text: rgb(0x9fadc8),
    background: rgb(0x161a22),
    card: rgb(0x1f242e),
    field: rgb(0x161a22),
    line: rgb(0x2e3542),
    menu_line: rgb(0x45506a),
    hover: rgb(0x272d39),
    ink: rgb(0xeef1f6),
    muted: rgb(0xa3aec0),
    accent: rgb(0x4969ed),
    accent_soft: rgb(0x26335c),
    accent_ink: rgb(0xa9bbff),
    gauge: rgb(0x5c7cfa),
    gauge_track: rgb(0x2d3b69),
    chart: rgb(0x7f98ff),
    others: rgb(0x5b667a),
    neutral: rgb(0x8491a8),
    neutral_soft: rgb(0x363e4c),
    warning: Tint {
        strong: rgb(0xf5a940),
        ink: rgb(0xf5a940),
        line: rgb(0x574421),
        background: rgb(0x2c2517),
    },
    danger: Tint {
        strong: rgb(0xff7b7b),
        ink: rgb(0xff7b7b),
        line: rgb(0x5c2d32),
        background: rgb(0x2d1c20),
    },
    good: rgb(0x5fcf8b),
    shadow: false,
};

impl Palette {
    pub fn of(ui: &Ui) -> &'static Palette {
        Palette::from(ui.visuals())
    }

    pub fn from(visuals: &Visuals) -> &'static Palette {
        if visuals.dark_mode { &DARK } else { &LIGHT }
    }

    /// Occupation d'un volume : orange au-delà de 90 %, rouge à 95 % (un disque rempli à 82 %
    /// n'est pas une alerte).
    pub fn usage(&self, fraction: f32) -> Color32 {
        if fraction >= 0.95 {
            self.danger.strong
        } else if fraction >= 0.90 {
            self.warning.strong
        } else {
            self.gauge
        }
    }
}
