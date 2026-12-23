//! Mise en forme des valeurs affichées (dates, nombres, durées).

use std::time::Duration;

use scandisk_core::text;

/// Date locale « JJ/MM/AAAA HH:MM » (« 13 Dec 2026 14:30 » en anglais) à partir de
/// secondes Unix.
pub fn date(secs: Option<i64>) -> String {
    secs.and_then(|s| chrono::DateTime::from_timestamp(s, 0))
        .map(|utc| {
            utc.with_timezone(&chrono::Local)
                .format(text::DATE_TIME_FORMAT.get())
                .to_string()
        })
        .unwrap_or_default()
}

/// Jour seul, en chiffres : « 24/08/2026 » (« 24 Aug 2026 » en anglais).
pub fn short_day(secs: Option<i64>) -> String {
    secs.and_then(|s| chrono::DateTime::from_timestamp(s, 0))
        .map(|utc| {
            utc.with_timezone(&chrono::Local)
                .format(text::DATE_FORMAT.get())
                .to_string()
        })
        .unwrap_or_default()
}

/// Date relative à `now` (secondes Unix) : « aujourd'hui », « hier », « il y a 3 j »,
/// « il y a 2 sem. », « il y a 5 mois », puis la date seule au-delà d'un an
/// (« 18 avr. 2025 »). Une date dans le futur s'affiche en entier.
pub fn relative_date(secs: Option<i64>, now: i64) -> String {
    use chrono::TimeZone;
    let Some(when) = secs.and_then(|s| chrono::Local.timestamp_opt(s, 0).single()) else {
        return String::new();
    };
    let Some(today) = chrono::Local.timestamp_opt(now, 0).single() else {
        return date(secs);
    };
    let days = (today.date_naive() - when.date_naive()).num_days();
    match days {
        0 => text::GUI_DATE_TODAY.get().to_owned(),
        1 => text::GUI_DATE_YESTERDAY.get().to_owned(),
        2..=6 => text::GUI_DATE_DAYS_AGO.fill(days),
        7..=34 => text::GUI_DATE_WEEKS_AGO.fill(days / 7),
        35..=364 => text::GUI_DATE_MONTHS_AGO.fill((days / 30).max(1)),
        _ if days < 0 => date(secs),
        _ => day(when.date_naive()),
    }
}

/// Jour seul : « 18 avr. 2025 ».
pub fn day(date: chrono::NaiveDate) -> String {
    use chrono::Datelike;
    format!(
        "{} {} {}",
        date.day(),
        text::GUI_MONTHS_SHORT.get()[date.month0() as usize],
        date.year()
    )
}

/// Entier avec séparateur de milliers : « 1 234 567 », « 1,234,567 ».
pub fn count(n: u64) -> String {
    scandisk_core::units::format_count(n)
}

/// Durée « 3,2 s » ou « 2 min 05 s ».
pub fn duration(d: Duration) -> String {
    let secs = d.as_secs_f64();
    if secs < 60.0 {
        format!(
            "{} s",
            scandisk_core::units::decimal_point(format!("{secs:.1}"))
        )
    } else {
        let total = d.as_secs();
        format!("{} min {:02} s", total / 60, total % 60)
    }
}

/// Nombre d'un champ de réglage, avec la virgule ou le point de la langue.
pub fn field(value: f64, decimals: std::ops::RangeInclusive<usize>) -> String {
    let number = eframe::egui::emath::format_with_decimals_in_range(value, decimals);
    scandisk_core::units::decimal_point(number)
}

/// Nombre saisi dans un champ de réglage, avec une virgule ou un point.
pub fn typed(text: &str) -> Option<f64> {
    text.trim().replace(',', ".").parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts() {
        assert_eq!(count(0), "0");
        assert_eq!(count(999), "999");
        assert_eq!(count(1000), "1 000");
        assert_eq!(count(1_234_567), "1 234 567");
    }

    #[test]
    fn setting_fields_use_the_decimal_mark_of_the_language() {
        assert_eq!(field(10.0, 1..=1), "10,0");
        assert_eq!(typed(" 2,5 "), Some(2.5));
        assert_eq!(typed("2.5"), Some(2.5));
        let _en = scandisk_core::lang::scoped(scandisk_core::lang::Lang::En);
        assert_eq!(field(10.0, 1..=1), "10.0");
    }

    #[test]
    fn durations() {
        assert_eq!(duration(Duration::from_millis(3240)), "3,2 s");
        assert_eq!(duration(Duration::from_secs(125)), "2 min 05 s");
    }

    #[test]
    fn relative_dates() {
        use chrono::TimeZone;
        let at = |y, m, d, h| {
            chrono::Local
                .with_ymd_and_hms(y, m, d, h, 0, 0)
                .single()
                .map(|t| t.timestamp())
        };
        let now = at(2026, 12, 2, 15).expect("date");
        let ago = |y, m, d, h| relative_date(at(y, m, d, h), now);
        assert_eq!(ago(2026, 12, 2, 1), "aujourd'hui");
        assert_eq!(ago(2026, 12, 1, 23), "hier");
        assert_eq!(ago(2026, 11, 28, 12), "il y a 4 j");
        assert_eq!(ago(2026, 11, 18, 12), "il y a 2 sem.");
        assert_eq!(ago(2026, 7, 2, 12), "il y a 5 mois");
        assert_eq!(ago(2025, 4, 18, 12), "18 avr. 2025");
        assert_eq!(relative_date(None, now), "");
        // Dans le futur (horloge d'un autre poste) : la date complète.
        assert_eq!(ago(2026, 12, 9, 12), date(at(2026, 12, 9, 12)));
    }

    #[test]
    fn unknown_date_is_empty() {
        assert_eq!(date(None), "");
        assert!(!date(Some(0)).is_empty());
    }
}
