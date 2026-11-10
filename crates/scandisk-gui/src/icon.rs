//! Icône de ScanDisk dessinée par le code (aucun fichier image, aucune dépendance) :
//! un carré arrondi bleu nuit contenant une petite treemap de quatre blocs colorés.
//!
//! Partagé avec `build.rs`, qui en tire le fichier `.ico` embarqué dans l'exécutable
//! Windows : ce module ne doit dépendre que de `std`.

/// Fond (bleu nuit) et blocs de la treemap, en RGB.
const BACKGROUND: [u8; 3] = [0x1d, 0x2b, 0x45];
const BLOCKS: [([f32; 4], [u8; 3]); 4] = [
    // (x0, y0, x1, y1) en fraction de la zone intérieure, couleur
    ([0.00, 0.00, 0.58, 1.00], [0xf2, 0x8c, 0x28]),
    ([0.58, 0.00, 1.00, 0.55], [0x2a, 0xb7, 0xa9]),
    ([0.58, 0.55, 1.00, 0.80], [0x6c, 0xc5, 0x51]),
    ([0.58, 0.80, 1.00, 1.00], [0x9b, 0x6c, 0xe0]),
];

/// Pixels RGBA (non prémultipliés) de l'icône, de `size` × `size`, lignes de haut en bas.
pub fn rgba(size: u32) -> Vec<u8> {
    let s = size as f32;
    let radius = s * 0.18;
    let margin = s * 0.14;
    let gap = (s / 32.0).max(1.0);
    let inner = s - 2.0 * margin;
    let mut out = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            let alpha = rounded_rect_coverage(px, py, s, radius);
            let mut color = BACKGROUND;
            for (rect, block_color) in BLOCKS {
                let x0 = margin + rect[0] * inner + gap / 2.0;
                let y0 = margin + rect[1] * inner + gap / 2.0;
                let x1 = margin + rect[2] * inner - gap / 2.0;
                let y1 = margin + rect[3] * inner - gap / 2.0;
                if px >= x0 && px < x1 && py >= y0 && py < y1 {
                    color = block_color;
                }
            }
            out.extend_from_slice(&[color[0], color[1], color[2], (alpha * 255.0) as u8]);
        }
    }
    out
}

/// Couverture (0 à 1) d'un pixel par le carré arrondi, avec un anticrénelage simple.
fn rounded_rect_coverage(px: f32, py: f32, size: f32, radius: f32) -> f32 {
    let cx = px.clamp(radius, size - radius);
    let cy = py.clamp(radius, size - radius);
    let dist = ((px - cx).powi(2) + (py - cy).powi(2)).sqrt();
    (radius - dist + 0.5).clamp(0.0, 1.0)
}
