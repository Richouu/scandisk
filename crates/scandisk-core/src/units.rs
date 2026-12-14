//! Affichage des tailles en unités binaires (Kio, Mio…) ou décimales (Ko, Mo…).

use crate::lang::Lang;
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

/// Taille saisie dans la langue `from`, réécrite pour la langue courante avec la même
/// valeur en octets (« 1 Mio » devient « 1 MiB », « 1,000 M » en anglais devient
/// « 1000 Mio » en français). Une saisie vide ou non reconnue est rendue telle quelle.
pub fn localize_size_input(input: &str, from: Lang) -> String {
    parse_size_in(input, from).map_or_else(|| input.to_owned(), format_size_input)
}

/// Taille exacte à proposer dans un champ de saisie, dans la langue courante : la plus
/// grande unité qui la représente sans perte avec au plus une décimale (« 1 Mio »,
/// « 1,5 Go », « 1000 Mio »), sinon le nombre d'octets.
pub fn format_size_input(bytes: u64) -> String {
    let units = [&text::UNITS_BINARY, &text::UNITS_DECIMAL];
    for power in (1..=4).rev() {
        for (list, base) in units.iter().zip([1024u128, 1000]) {
            let unit = base.pow(power);
            let tenths = u128::from(bytes) * 10;
            if u128::from(bytes) >= unit && tenths % unit == 0 {
                let tenths = tenths / unit;
                let number = if tenths % 10 == 0 {
                    (tenths / 10).to_string()
                } else {
                    decimal_point(format!("{}.{}", tenths / 10, tenths % 10))
                };
                return format!("{number} {}", list.get()[power as usize]);
            }
        }
    }
    format!("{bytes} {}", text::UNITS_BINARY.get()[0])
}

/// Sépare le nombre (chiffres, points, virgules) de l'unité qui le suit.
fn split_number(compact: &str) -> (&str, &str) {
    let split = compact
        .find(|c: char| !(c.is_ascii_digit() || c == '.' || c == ','))
        .unwrap_or(compact.len());
    compact.split_at(split)
}

/// Nombre saisi dans la langue `lang`, ramené à un point décimal et sans séparateur de
/// milliers. En français, la virgule (ou le point) est décimale et les milliers se
/// séparent par des espaces, déjà retirées. En anglais, la virgule sépare les milliers
/// (« 1,000 », « 12,345.5 ») : une virgule qui ne précède pas exactement trois chiffres
/// rend la saisie ambiguë (« 1,5 ») et elle est refusée.
fn decimal_number(raw: &str, lang: Lang) -> Option<String> {
    if raw.is_empty() {
        return None;
    }
    let number = match lang {
        Lang::Fr => raw.replace(',', "."),
        Lang::En => {
            let (int, frac) = raw.split_once('.').unwrap_or((raw, ""));
            let mut groups = int.split(',');
            let first = groups.next().unwrap_or("");
            let grouped = int.contains(',');
            if frac.contains(',')
                || (grouped && (first.is_empty() || first.len() > 3))
                || groups.any(|group| group.len() != 3)
            {
                return None;
            }
            let int = int.replace(',', "");
            if raw.contains('.') {
                format!("{int}.{frac}")
            } else {
                int
            }
        }
    };
    (number.matches('.').count() <= 1).then_some(number)
}

/// Lit une taille saisie dans la langue courante : nombre suivi d'une unité facultative.
/// Virgule décimale en français (« 1,5 Go », milliers séparés par des espaces), virgule
/// des milliers en anglais (« 1,000 MB », « 1.5 GB ») ; le point décimal est accepté
/// dans les deux langues.
/// `K`, `M`, `G`, `T` et `Kio`, `Mio`… sont binaires (1 Mio = 1 048 576 octets) ;
/// `Ko`, `Mo`, `Go`, `To` (et `KB`, `MB`…) sont décimaux, comme à l'affichage.
/// Sans unité : octets. `None` si la saisie est invalide ou ambiguë.
pub fn parse_size(input: &str) -> Option<u64> {
    parse_size_in(input, crate::lang::current())
}

/// [`parse_size`] avec les règles de nombre de la langue `lang`.
pub fn parse_size_in(input: &str, lang: Lang) -> Option<u64> {
    let compact: String = input.chars().filter(|c| !c.is_whitespace()).collect();
    let (number, unit) = split_number(&compact);
    let value: f64 = decimal_number(number, lang)?.parse().ok()?;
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
    fn size_inputs_follow_the_language() {
        let _en = crate::lang::scoped(Lang::En);
        assert_eq!(localize_size_input("1 Mio", Lang::Fr), "1 MiB");
        assert_eq!(localize_size_input("1,5 Go", Lang::Fr), "1.5 GB");
        assert_eq!(localize_size_input("10ko", Lang::Fr), "10 kB");
        assert_eq!(localize_size_input("1 000", Lang::Fr), "1 kB");
        assert_eq!(localize_size_input("douze", Lang::Fr), "douze");
        assert_eq!(localize_size_input("", Lang::Fr), "");
        assert_eq!(
            parse_size(&localize_size_input("1 Mio", Lang::Fr)),
            Some(1 << 20)
        );
        let _fr = crate::lang::scoped(Lang::Fr);
        assert_eq!(localize_size_input("1 MiB", Lang::En), "1 Mio");
        assert_eq!(localize_size_input("2.5 kB", Lang::En), "2,5 Ko");
        assert_eq!(localize_size_input("1,000 MB", Lang::En), "1 Go");
        assert_eq!(localize_size_input("3 B", Lang::En), "3 o");
        assert_eq!(
            localize_size_input("1,5 MB", Lang::En),
            "1,5 MB",
            "ambigu : inchangé"
        );
    }

    #[test]
    fn switching_language_keeps_the_same_bytes() {
        let inputs = [
            "1,000 M",
            "1,5 G",
            "1,5G",
            "1 Mio",
            "1.5 GB",
            "100M",
            "2 Go",
            "500kb",
            "1 000",
            "7",
            "12 o",
            "1,000.5 KB",
            "3 T",
        ];
        for (from, to) in [(Lang::En, Lang::Fr), (Lang::Fr, Lang::En)] {
            for input in inputs {
                let Some(bytes) = parse_size_in(input, from) else {
                    continue;
                };
                let converted = {
                    let _to = crate::lang::scoped(to);
                    localize_size_input(input, from)
                };
                assert_eq!(
                    parse_size_in(&converted, to),
                    Some(bytes),
                    "{input:?} ({from:?}) devenu {converted:?} ({to:?})"
                );
            }
        }
        let _fr = crate::lang::scoped(Lang::Fr);
        assert_eq!(localize_size_input("1,000 M", Lang::En), "1000 Mio");
        assert_eq!(localize_size_input("1,5 G", Lang::Fr), "1,5 Gio");
        assert_eq!(format_size_input(1 << 20), "1 Mio");
        assert_eq!(format_size_input(1_500_000_000), "1,5 Go");
        assert_eq!(format_size_input(1_234_567), "1234567 o");
        let _en = crate::lang::scoped(Lang::En);
        assert_eq!(localize_size_input("1,5 G", Lang::Fr), "1.5 GiB");
        assert_eq!(localize_size_input("1,5G", Lang::Fr), "1.5 GiB");
        assert_eq!(format_size_input(1_000), "1 kB");
    }

    #[test]
    fn typed_sizes_follow_the_language() {
        let _en = crate::lang::scoped(Lang::En);
        assert_eq!(parse_size("1,000 MB"), Some(1_000_000_000));
        assert_eq!(parse_size("12,345.5 kB"), Some(12_345_500));
        assert_eq!(parse_size("1.5 GB"), Some(1_500_000_000));
        assert_eq!(parse_size("1,000,000"), Some(1_000_000));
        assert_eq!(parse_size("1,5 GB"), None, "virgule ambiguë");
        assert_eq!(parse_size("1,0000 MB"), None);
        assert_eq!(parse_size(",500 MB"), None);
        assert_eq!(parse_size("1234,567 kB"), None);
        assert_eq!(parse_size("1.5.2 MB"), None);
        let _fr = crate::lang::scoped(Lang::Fr);
        assert_eq!(parse_size("1,5 Go"), Some(1_500_000_000));
        assert_eq!(parse_size("1 000 Mo"), Some(1_000_000_000));
        assert_eq!(parse_size("1\u{202f}000 Mo"), Some(1_000_000_000));
        assert_eq!(parse_size("1.5 Go"), Some(1_500_000_000));
        assert_eq!(parse_size("1,000 Mo"), Some(1_000_000), "virgule décimale");
        assert_eq!(parse_size("1,5,2 Mo"), None);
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
