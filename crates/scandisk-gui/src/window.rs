//! Taille et position de la fenêtre principale : réduite sur un écran trop petit,
//! ramenée sur un écran si elle n'y est plus, et mémorisée d'un lancement à l'autre.

use eframe::egui::{Pos2, Rect, Vec2, vec2};

use crate::prefs::Prefs;

/// Taille de la fenêtre au premier lancement, et taille minimale.
pub const DEFAULT_SIZE: Vec2 = vec2(1100.0, 700.0);
pub const MIN_SIZE: Vec2 = vec2(760.0, 420.0);
/// Part de l'écran que la fenêtre peut occuper : la barre des tâches et les bordures
/// restent visibles.
const SCREEN_SHARE: f32 = 0.9;
/// Point de la barre de titre testé, sous le bord haut de la fenêtre.
pub const TITLE_PROBE: f32 = 10.0;

/// Taille intérieure et position extérieure de départ, en pixels logiques : celles
/// enregistrées, sinon la taille par défaut (centrée par eframe).
pub fn initial(prefs: &Prefs) -> (Vec2, Option<Pos2>) {
    let size = prefs
        .window_size
        .map(Vec2::from)
        .filter(|s| s.is_finite() && s.x >= MIN_SIZE.x && s.y >= MIN_SIZE.y)
        .unwrap_or(DEFAULT_SIZE);
    let position = prefs
        .window_position
        .map(Pos2::from)
        .filter(|p| p.is_finite());
    (size, position)
}

/// Correction de la fenêtre une fois son écran connu, toutes valeurs dans la même unité :
/// `inner` taille du contenu, `outer` rectangle extérieur (`None` si la position est
/// inconnue : Wayland, ou écran sans origine connue), `screen` zone utilisable de l'écran,
/// `reachable` : la barre de titre est sur un écran.
///
/// Une fenêtre plus grande que 90 % de l'écran y est réduite, et une fenêtre perdue hors
/// des écrans y revient ; si sa position est connue, elle est alors centrée. Renvoie la
/// taille intérieure et la position extérieure à appliquer, `None` si tout va bien.
pub fn fit(
    inner: Vec2,
    outer: Option<Rect>,
    screen: Rect,
    reachable: bool,
) -> Option<(Vec2, Option<Pos2>)> {
    let chrome = outer.map_or(Vec2::ZERO, |o| (o.size() - inner).max(Vec2::ZERO));
    let limit = screen.size() * SCREEN_SHARE - chrome;
    if limit.x <= 0.0 || limit.y <= 0.0 {
        return None;
    }
    let size = inner.min(limit);
    let lost = outer.is_some() && !reachable;
    if size == inner && !lost {
        return None;
    }
    let position = outer.map(|_| screen.center() - (size + chrome) / 2.0);
    Some((size, position))
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::pos2;

    fn screen(w: f32, h: f32) -> Rect {
        Rect::from_min_size(Pos2::ZERO, vec2(w, h))
    }

    /// Sur l'écran de 1024 × 768 de la VM Windows, la fenêtre de 1100 × 700 dépassait à
    /// droite ; en 1366 × 768, en bas.
    #[test]
    fn a_window_larger_than_the_screen_is_shrunk_and_centred() {
        let outer = |w: f32, h: f32| Some(Rect::from_min_size(pos2(40.0, 30.0), vec2(w, h)));
        // 1024 × 768 (zone de travail 1024 × 728), cadre de 16 × 39.
        let (size, position) = fit(
            DEFAULT_SIZE,
            outer(1116.0, 739.0),
            screen(1024.0, 728.0),
            true,
        )
        .unwrap();
        assert_eq!(size, vec2(1024.0 * 0.9 - 16.0, 728.0 * 0.9 - 39.0));
        let total = size + vec2(16.0, 39.0);
        assert_eq!(
            position,
            Some(pos2((1024.0 - total.x) / 2.0, (728.0 - total.y) / 2.0))
        );
        // 1366 × 768 : seule la hauteur dépasse.
        let (size, _) = fit(
            DEFAULT_SIZE,
            outer(1116.0, 739.0),
            screen(1366.0, 728.0),
            true,
        )
        .unwrap();
        assert_eq!(size.x, 1100.0);
        assert!(size.y < 700.0);
        // Second écran, à droite du premier : centrée sur celui-ci.
        let second = Rect::from_min_size(pos2(1920.0, 0.0), vec2(1024.0, 728.0));
        let (_, position) = fit(DEFAULT_SIZE, outer(1116.0, 739.0), second, true).unwrap();
        assert!(position.is_some_and(|p| p.x > 1920.0));
        // Wayland : position inconnue, seule la taille change.
        let (size, position) = fit(DEFAULT_SIZE, None, screen(1024.0, 768.0), true).unwrap();
        assert_eq!(size, vec2(1024.0 * 0.9, 768.0 * 0.9));
        assert_eq!(position, None);
        // Elle tient : rien ne change.
        assert_eq!(
            fit(
                DEFAULT_SIZE,
                outer(1116.0, 739.0),
                screen(1920.0, 1040.0),
                true
            ),
            None
        );
        assert_eq!(fit(DEFAULT_SIZE, None, screen(0.0, 0.0), true), None);
    }

    /// Position enregistrée sur un écran débranché depuis : la fenêtre revient au centre.
    #[test]
    fn a_window_left_outside_every_screen_comes_back() {
        let lost = Some(Rect::from_min_size(
            pos2(3000.0, 200.0),
            vec2(1116.0, 739.0),
        ));
        let (size, position) = fit(DEFAULT_SIZE, lost, screen(1920.0, 1040.0), false).unwrap();
        assert_eq!(size, DEFAULT_SIZE);
        assert_eq!(
            position,
            Some(pos2((1920.0 - 1116.0) / 2.0, (1040.0 - 739.0) / 2.0))
        );
    }

    #[test]
    fn saved_geometry_is_used_when_sane() {
        let mut prefs = Prefs::default();
        assert_eq!(initial(&prefs), (DEFAULT_SIZE, None));
        prefs.window_size = Some([1300.0, 820.0]);
        prefs.window_position = Some([-1200.0, 40.0]);
        assert_eq!(
            initial(&prefs),
            (vec2(1300.0, 820.0), Some(pos2(-1200.0, 40.0)))
        );
        prefs.window_size = Some([100.0, f32::NAN]);
        assert_eq!(initial(&prefs).0, DEFAULT_SIZE);
    }
}
