//! Affichage des tailles en unités binaires (Kio, Mio…) ou décimales (Ko, Mo…).

use crate::text;

/// Système d'unités pour l'affichage des tailles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum UnitSystem {
    /// Puissances de 1024 : Kio, Mio, Gio… (défaut).
    #[default]
    Binary,
    /// Puissances de 1000 : Ko, Mo, Go…
    Decimal,
}

impl UnitSystem {
    fn base(self) -> f64 {
        match self {
            UnitSystem::Binary => 1024.0,
            UnitSystem::Decimal => 1000.0,
        }
    }

    fn units(self) -> &'static [&'static str] {
        match self {
            UnitSystem::Binary => text::UNITS_BINARY,
            UnitSystem::Decimal => text::UNITS_DECIMAL,
        }
    }
}

/// Formate une taille avec une décimale et la virgule française : « 1,5 Gio ».
/// Les tailles inférieures à une unité s'affichent en octets entiers : « 512 o ».
pub fn format_size(bytes: u64, system: UnitSystem) -> String {
    let units = system.units();
    let base = system.base();
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= base && unit + 1 < units.len() {
        value /= base;
        unit += 1;
    }
    if unit == 0 {
        return format!("{bytes} {}", units[0]);
    }
    // Évite « 1024,0 Kio » quand l'arrondi atteint l'unité suivante.
    if (value * 10.0).round() / 10.0 >= base && unit + 1 < units.len() {
        value /= base;
        unit += 1;
    }
    format!("{value:.1} {}", units[unit]).replacen('.', ",", 1)
}

/// Formate un pourcentage avec une décimale : « 42,5 % ».
pub fn format_percent(part: u64, whole: u64) -> String {
    let pct = if whole == 0 {
        0.0
    } else {
        part as f64 * 100.0 / whole as f64
    };
    format!("{pct:.1} %").replacen('.', ",", 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn binary_units() {
        assert_eq!(format_size(0, UnitSystem::Binary), "0 o");
        assert_eq!(format_size(1023, UnitSystem::Binary), "1023 o");
        assert_eq!(format_size(1024, UnitSystem::Binary), "1,0 Kio");
        assert_eq!(format_size(1536, UnitSystem::Binary), "1,5 Kio");
        assert_eq!(
            format_size(5 * 1024 * 1024 * 1024, UnitSystem::Binary),
            "5,0 Gio"
        );
        assert_eq!(format_size(1024 * 1024 - 1, UnitSystem::Binary), "1,0 Mio");
    }

    #[test]
    fn decimal_units() {
        assert_eq!(format_size(999, UnitSystem::Decimal), "999 o");
        assert_eq!(format_size(1000, UnitSystem::Decimal), "1,0 Ko");
        assert_eq!(format_size(2_500_000_000, UnitSystem::Decimal), "2,5 Go");
    }

    #[test]
    fn percent() {
        assert_eq!(format_percent(1, 3), "33,3 %");
        assert_eq!(format_percent(5, 0), "0,0 %");
    }
}
