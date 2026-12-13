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
            UnitSystem::Binary => text::UNITS_BINARY.get(),
            UnitSystem::Decimal => text::UNITS_DECIMAL.get(),
        }
    }
}

/// Formate une taille avec une décimale : « 1,5 Gio » en français, « 1.5 GiB » en anglais.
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
    format!("{} {}", decimal_point(format!("{value:.1}")), units[unit])
}

/// Nombre déjà formaté avec un point décimal (`format!("{x:.1}")`), écrit avec le
/// séparateur décimal de la langue : « 1,5 » en français, « 1.5 » en anglais.
pub fn decimal_point(number: String) -> String {
    number.replacen('.', text::DECIMAL_POINT.get(), 1)
}

/// Entier avec séparateur de milliers : « 1 234 567 » en français, « 1,234,567 » en anglais.
pub fn format_count(n: u64) -> String {
    let digits = n.to_string();
    let separator = text::THOUSANDS_SEPARATOR.get();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push_str(separator);
        }
        out.push(c);
    }
    out
}

/// Formate un écart de taille avec son signe : « +1,5 Gio », « −300,0 Mio », « 0 o ».
pub fn format_delta(delta: i128, system: UnitSystem) -> String {
    let magnitude = u64::try_from(delta.unsigned_abs()).unwrap_or(u64::MAX);
    let sign = match delta.signum() {
        1 => "+",
        -1 => "−",
        _ => "",
    };
    format!("{sign}{}", format_size(magnitude, system))
}

/// Formate un pourcentage avec une décimale : « 42,5 % », « 42.5% ».
pub fn format_percent(part: u64, whole: u64) -> String {
    let pct = if whole == 0 {
        0.0
    } else {
        part as f64 * 100.0 / whole as f64
    };
    format!(
        "{}{}",
        decimal_point(format!("{pct:.1}")),
        text::PERCENT_SIGN.get()
    )
}

/// Lit une taille saisie : nombre (virgule ou point) suivi d'une unité facultative.
/// `K`, `M`, `G`, `T` et `Kio`, `Mio`… sont binaires (1 Mio = 1 048 576 octets) ;
/// `Ko`, `Mo`, `Go`, `To` (et `KB`, `MB`…) sont décimaux, comme à l'affichage.
/// Sans unité : octets. `None` si la saisie est invalide.
pub fn parse_size(input: &str) -> Option<u64> {
    let input = input.trim().replace(',', ".").replace(' ', "");
    if input.is_empty() {
        return None;
    }
    let split = input
        .find(|c: char| !(c.is_ascii_digit() || c == '.'))
        .unwrap_or(input.len());
    let (number, unit) = input.split_at(split);
    let value: f64 = number.parse().ok()?;
    let unit = unit.to_lowercase();
    let multiplier: f64 = match unit.as_str() {
        "" | "o" | "b" => 1.0,
        "k" | "kio" | "kib" => 1024.0,
        "m" | "mio" | "mib" => 1024.0_f64.powi(2),
        "g" | "gio" | "gib" => 1024.0_f64.powi(3),
        "t" | "tio" | "tib" => 1024.0_f64.powi(4),
        "ko" | "kb" => 1e3,
        "mo" | "mb" => 1e6,
        "go" | "gb" => 1e9,
        "to" | "tb" => 1e12,
        _ => return None,
    };
    let bytes = value * multiplier;
    (bytes.is_finite() && bytes >= 0.0 && bytes < u64::MAX as f64).then_some(bytes.round() as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_follow_the_language() {
        let _en = crate::lang::scoped(crate::lang::Lang::En);
        assert_eq!(format_size(1536, UnitSystem::Binary), "1.5 KiB");
        assert_eq!(format_size(1_500_000, UnitSystem::Decimal), "1.5 MB");
        assert_eq!(format_size(512, UnitSystem::Binary), "512 B");
        assert_eq!(format_count(1_234_567), "1,234,567");
        assert_eq!(format_percent(1, 8), "12.5%");
        assert_eq!(format_delta(-1536, UnitSystem::Binary), "−1.5 KiB");
        let _fr = crate::lang::scoped(crate::lang::Lang::Fr);
        assert_eq!(format_size(1536, UnitSystem::Binary), "1,5 Kio");
        assert_eq!(format_count(1_234_567), "1 234 567");
        assert_eq!(format_percent(1, 8), "12,5 %");
    }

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
    fn size_input() {
        assert_eq!(parse_size("1500"), Some(1500));
        assert_eq!(parse_size("100 Mio"), Some(100 << 20));
        assert_eq!(parse_size("100M"), Some(100 << 20));
        assert_eq!(parse_size("1,5 G"), Some(3 << 29));
        assert_eq!(parse_size("2 Go"), Some(2_000_000_000));
        assert_eq!(parse_size("500kb"), Some(500_000));
        assert_eq!(parse_size(""), None);
        assert_eq!(parse_size("douze"), None);
        assert_eq!(parse_size("12 Xo"), None);
    }

    #[test]
    fn deltas() {
        assert_eq!(format_delta(1536, UnitSystem::Binary), "+1,5 Kio");
        assert_eq!(format_delta(-2048, UnitSystem::Binary), "−2,0 Kio");
        assert_eq!(format_delta(0, UnitSystem::Binary), "0 o");
    }

    #[test]
    fn percent() {
        assert_eq!(format_percent(1, 3), "33,3 %");
        assert_eq!(format_percent(5, 0), "0,0 %");
    }
}
