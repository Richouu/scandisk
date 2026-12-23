//! Polices embarquées : Inter pour le texte, Phosphor pour les icônes. Les deux sont réduites aux
//! caractères utiles ; leurs licences sont dans le dossier `fonts`. Les chiffres d'Inter ont
//! tous la même largeur : les tailles s'alignent dans les tableaux.

use std::sync::Arc;

use eframe::egui::epaint::text::VariationCoords;
use eframe::egui::{Context, FontData, FontDefinitions, FontFamily, FontId, FontTweak, RichText};

static INTER: &[u8] = include_bytes!("../fonts/Inter.ttf");
static PHOSPHOR: &[u8] = include_bytes!("../fonts/Phosphor.ttf");
static PHOSPHOR_FILL: &[u8] = include_bytes!("../fonts/Phosphor-Fill.ttf");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Weight {
    Regular,
    Medium,
    SemiBold,
}

impl Weight {
    pub fn family(self) -> FontFamily {
        match self {
            Weight::Regular => FontFamily::Proportional,
            Weight::Medium => FontFamily::Name("Inter 500".into()),
            Weight::SemiBold => FontFamily::Name("Inter 600".into()),
        }
    }

    pub fn font(self, size: f32) -> FontId {
        FontId::new(size, self.family())
    }
}

/// Graisse d'un texte : egui ne change que sa couleur avec `strong`.
pub trait Weighted {
    /// Titre ou chiffre important.
    fn semibold(self) -> RichText;
    /// Mot important dans un texte, nom d'un bouton.
    fn medium(self) -> RichText;
}

impl Weighted for RichText {
    fn semibold(self) -> RichText {
        self.strong().family(Weight::SemiBold.family())
    }

    fn medium(self) -> RichText {
        self.family(Weight::Medium.family())
    }
}

/// Icônes au trait, ou pleines.
pub fn icons(filled: bool) -> FontFamily {
    FontFamily::Name(if filled { "Phosphor Fill" } else { "Phosphor" }.into())
}

pub fn install(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    // Polices d'egui : pour les caractères qu'Inter n'a pas.
    let spare = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    for (weight, value) in [
        (Weight::Regular, 400.0),
        (Weight::Medium, 500.0),
        (Weight::SemiBold, 600.0),
    ] {
        let name = format!("inter-{value}");
        let tweak = FontTweak {
            coords: VariationCoords::new([(b"wght", value)]),
            ..FontTweak::default()
        };
        fonts.font_data.insert(
            name.clone(),
            Arc::new(FontData::from_static(INTER).tweak(tweak)),
        );
        let chain = std::iter::once(name).chain(spare.iter().cloned()).collect();
        fonts.families.insert(weight.family(), chain);
    }
    for (filled, data) in [(false, PHOSPHOR), (true, PHOSPHOR_FILL)] {
        let family = icons(filled);
        let name = family.to_string();
        fonts
            .font_data
            .insert(name.clone(), Arc::new(FontData::from_static(data)));
        fonts.families.insert(family, vec![name]);
    }
    ctx.set_fonts(fonts);
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui;

    /// Les tailles d'une colonne s'alignent : « 1 » est aussi large que « 8 ».
    #[test]
    fn digits_have_the_same_width_in_every_weight() {
        let ctx = egui::Context::default();
        install(&ctx);
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            for weight in [Weight::Regular, Weight::Medium, Weight::SemiBold] {
                let width = |digit: char| {
                    let font = weight.font(100.0);
                    ui.fonts_mut(|fonts| fonts.glyph_width(&font, digit))
                };
                for digit in '0'..='9' {
                    let gap = (width(digit) - width('0')).abs();
                    assert!(gap < 0.01, "{weight:?} {digit} : {gap}");
                }
            }
        });
        output.textures_delta.clear();
    }
}
