//! Icône de ScanDisk dessinée par le code (aucun fichier image, aucune dépendance) : un carré
//! arrondi rose foncé et l'anneau du graphique, en deux moitiés blanches.
//!
//! Partagé avec `build.rs`, qui en tire le fichier `.ico` embarqué dans l'exécutable
//! Windows : ce module ne doit dépendre que de `std`.

pub const BACKGROUND: [u8; 3] = [0xb8, 0x32, 0x7a];
/// Rayon des coins, bords de l'anneau et largeur de sa coupure, en fraction du côté.
const RADIUS: f32 = 7.0 / 30.0;
const RING: [f32; 2] = [4.1 / 30.0, 9.1 / 30.0];
const CUT: f32 = 1.5 / 30.0;
/// Moitié gauche plus discrète.
const PALE: f32 = 0.7;

/// Pixels RGBA (non prémultipliés) de l'icône, de `size` × `size`, lignes de haut en bas.
pub fn rgba(size: u32) -> Vec<u8> {
    let s = size as f32;
    let middle = s / 2.0;
    // Au moins un pixel : la coupure reste visible à 16 pixels.
    let cut = (CUT * s).max(1.0) / 2.0;
    let mut out = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            let (dx, dy) = (px - middle, py - middle);
            let distance = dx.hypot(dy);
            let ring = coverage(RING[1] * s - distance).min(coverage(distance - RING[0] * s));
            let half = coverage(dx - cut) + PALE * coverage(-dx - cut);
            let white = (ring * half).min(1.0);
            for channel in BACKGROUND {
                let channel = f32::from(channel);
                out.push((channel + (255.0 - channel) * white).round() as u8);
            }
            out.push((rounded_square(px, py, s) * 255.0).round() as u8);
        }
    }
    out
}

/// Part (0 à 1) d'un pixel dont le centre est à `inside` pixels à l'intérieur d'un bord.
fn coverage(inside: f32) -> f32 {
    (inside + 0.5).clamp(0.0, 1.0)
}

fn rounded_square(px: f32, py: f32, size: f32) -> f32 {
    let radius = size * RADIUS;
    let cx = px.clamp(radius, size - radius);
    let cy = py.clamp(radius, size - radius);
    coverage(radius - (px - cx).hypot(py - cy))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Même dessin en SVG, pour le menu des applications de Linux.
    fn svg() -> String {
        const SIZE: f32 = 256.0;
        let [r, g, b] = BACKGROUND;
        let (middle, cut) = (SIZE / 2.0, CUT * SIZE / 2.0);
        let (inner, outer) = (RING[0] * SIZE, RING[1] * SIZE);
        // Demi-anneau : de haut en bas par l'extérieur, retour par l'intérieur.
        let half = |x: f32, sweep: u8, opacity: &str| {
            let height = |radius: f32| (radius * radius - cut * cut).sqrt();
            let (out, back) = (height(outer), height(inner));
            format!(
                "  <path fill=\"#fff\"{opacity} d=\"M{x:.2} {:.2}A{outer:.2} {outer:.2} 0 0 {sweep} \
                 {x:.2} {:.2}V{:.2}A{inner:.2} {inner:.2} 0 0 {} {x:.2} {:.2}Z\"/>\n",
                middle - out,
                middle + out,
                middle + back,
                1 - sweep,
                middle - back,
            )
        };
        format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 256 256\" width=\"256\" \
             height=\"256\">\n  <!-- Même dessin que crates/scandisk-gui/src/icon.rs, dont un test \
             vérifie ce fichier. -->\n  <rect width=\"256\" height=\"256\" rx=\"{:.2}\" \
             fill=\"#{r:02x}{g:02x}{b:02x}\"/>\n{}{}</svg>\n",
            RADIUS * SIZE,
            half(middle - cut, 0, &format!(" fill-opacity=\"{PALE}\"")),
            half(middle + cut, 1, ""),
        )
    }

    /// L'icône du menu Linux était restée à l'ancien dessin.
    #[test]
    fn the_linux_menu_icon_is_the_same_drawing() {
        let file = include_str!("../../../packaging/linux/org.scandisk.ScanDisk.svg");
        assert_eq!(file.replace("\r\n", "\n"), svg());
    }
}
