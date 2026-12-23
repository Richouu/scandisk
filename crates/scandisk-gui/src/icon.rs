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
