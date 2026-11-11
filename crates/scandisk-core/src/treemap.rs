//! Disposition « squarified » d'une treemap (Bruls, Huizing et van Wijk, 2000) :
//! découpe un rectangle en sous-rectangles d'aires proportionnelles aux poids, en
//! gardant des proportions aussi proches du carré que possible.
//!
//! Géométrie pure, sans dépendance graphique : l'interface s'en sert pour dessiner.

/// Rectangle en coordonnées écran (origine en haut à gauche).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct TileRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl TileRect {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> TileRect {
        TileRect { x, y, w, h }
    }

    pub fn area(&self) -> f32 {
        self.w * self.h
    }
}

/// Découpe `area` selon `weights`, supposés triés par ordre décroissant (l'algorithme
/// reste correct sinon, mais les rectangles sont moins carrés). Renvoie un rectangle
/// par poids, dans le même ordre ; un poids nul donne un rectangle vide.
pub fn squarify(weights: &[f64], area: TileRect) -> Vec<TileRect> {
    let mut out = vec![TileRect::new(area.x, area.y, 0.0, 0.0); weights.len()];
    let total: f64 = weights.iter().map(|w| w.max(0.0)).sum();
    if total <= 0.0 || area.w <= 0.0 || area.h <= 0.0 {
        return out;
    }
    // Aire (en pixels²) de chaque élément.
    let scale = f64::from(area.w) * f64::from(area.h) / total;
    let areas: Vec<f64> = weights.iter().map(|w| w.max(0.0) * scale).collect();

    let mut rest = area;
    let mut start = 0;
    while start < areas.len() && areas[start] > 0.0 {
        let side = f64::from(rest.w.min(rest.h));
        // Agrandit la rangée tant que le pire rapport d'aspect ne se dégrade pas.
        let mut end = start + 1;
        let mut row_sum = areas[start];
        let mut row_min = areas[start];
        let mut row_max = areas[start];
        let mut best = worst_ratio(row_sum, row_min, row_max, side);
        while end < areas.len() && areas[end] > 0.0 {
            let a = areas[end];
            let candidate = worst_ratio(row_sum + a, row_min.min(a), row_max.max(a), side);
            if candidate > best {
                break;
            }
            best = candidate;
            row_sum += a;
            row_min = row_min.min(a);
            row_max = row_max.max(a);
            end += 1;
        }
        rest = place_row(&areas[start..end], row_sum, rest, &mut out[start..end]);
        start = end;
    }
    out
}

/// Pire rapport d'aspect (≥ 1) d'une rangée de somme `sum` posée le long d'un côté.
fn worst_ratio(sum: f64, min: f64, max: f64, side: f64) -> f64 {
    if sum <= 0.0 || min <= 0.0 {
        return f64::INFINITY;
    }
    let s2 = sum * sum;
    let w2 = side * side;
    (w2 * max / s2).max(s2 / (w2 * min))
}

/// Pose une rangée le long du petit côté de `rest` et renvoie la place restante.
fn place_row(areas: &[f64], sum: f64, rest: TileRect, out: &mut [TileRect]) -> TileRect {
    if rest.w >= rest.h {
        // Colonne à gauche, de largeur sum / hauteur.
        let width = (sum / f64::from(rest.h)) as f32;
        let mut y = rest.y;
        for (a, r) in areas.iter().zip(out.iter_mut()) {
            let h = (a / sum) as f32 * rest.h;
            *r = TileRect::new(rest.x, y, width, h);
            y += h;
        }
        TileRect::new(rest.x + width, rest.y, (rest.w - width).max(0.0), rest.h)
    } else {
        // Ligne en haut, de hauteur sum / largeur.
        let height = (sum / f64::from(rest.w)) as f32;
        let mut x = rest.x;
        for (a, r) in areas.iter().zip(out.iter_mut()) {
            let w = (a / sum) as f32 * rest.w;
            *r = TileRect::new(x, rest.y, w, height);
            x += w;
        }
        TileRect::new(rest.x, rest.y + height, rest.w, (rest.h - height).max(0.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EPS: f32 = 0.05;

    fn inside(r: &TileRect, area: &TileRect) -> bool {
        r.x >= area.x - EPS
            && r.y >= area.y - EPS
            && r.x + r.w <= area.x + area.w + EPS
            && r.y + r.h <= area.y + area.h + EPS
    }

    fn overlap(a: &TileRect, b: &TileRect) -> f32 {
        let w = (a.x + a.w).min(b.x + b.w) - a.x.max(b.x);
        let h = (a.y + a.h).min(b.y + b.h) - a.y.max(b.y);
        w.max(0.0) * h.max(0.0)
    }

    #[test]
    fn areas_are_proportional_and_disjoint() {
        let area = TileRect::new(10.0, 20.0, 600.0, 400.0);
        let weights = [6.0, 6.0, 4.0, 3.0, 2.0, 2.0, 1.0];
        let rects = squarify(&weights, area);
        let total: f64 = weights.iter().sum();
        for (r, w) in rects.iter().zip(weights) {
            assert!(inside(r, &area), "{r:?} hors de la zone");
            let expected = area.area() * (w / total) as f32;
            assert!(
                (r.area() - expected).abs() < 1.0,
                "{} au lieu de {expected}",
                r.area()
            );
        }
        for i in 0..rects.len() {
            for j in i + 1..rects.len() {
                assert!(
                    overlap(&rects[i], &rects[j]) < 1.0,
                    "{i} et {j} se chevauchent"
                );
            }
        }
        let covered: f32 = rects.iter().map(TileRect::area).sum();
        assert!((covered - area.area()).abs() < 1.0);
    }

    #[test]
    fn equal_weights_in_a_square_give_squares() {
        let rects = squarify(&[1.0; 4], TileRect::new(0.0, 0.0, 100.0, 100.0));
        for r in rects {
            assert!(
                (r.w - 50.0).abs() < EPS && (r.h - 50.0).abs() < EPS,
                "{r:?}"
            );
        }
    }

    #[test]
    fn aspect_ratios_stay_reasonable() {
        let weights: Vec<f64> = (1..=40).rev().map(f64::from).collect();
        let rects = squarify(&weights, TileRect::new(0.0, 0.0, 800.0, 500.0));
        let worst = rects
            .iter()
            .map(|r| (r.w / r.h).max(r.h / r.w))
            .fold(0.0f32, f32::max);
        assert!(worst < 4.0, "rapport d'aspect {worst}");
    }

    #[test]
    fn zero_weights_and_empty_area() {
        let rects = squarify(&[5.0, 0.0, 0.0], TileRect::new(0.0, 0.0, 10.0, 10.0));
        assert!((rects[0].area() - 100.0).abs() < EPS);
        assert_eq!(rects[1].area(), 0.0);
        assert!(
            squarify(&[0.0, 0.0], TileRect::new(0.0, 0.0, 10.0, 10.0))
                .iter()
                .all(|r| r.area() == 0.0)
        );
        assert_eq!(squarify(&[], TileRect::new(0.0, 0.0, 10.0, 10.0)).len(), 0);
        assert!(squarify(&[1.0], TileRect::new(0.0, 0.0, 0.0, 10.0))[0].area() == 0.0);
    }
}
