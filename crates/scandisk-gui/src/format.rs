//! Mise en forme des valeurs affichées (dates, nombres, durées).

use std::time::Duration;

use scandisk_core::text;

/// Date locale « JJ/MM/AAAA HH:MM » à partir de secondes Unix.
pub fn date(secs: Option<i64>) -> String {
    secs.and_then(|s| chrono::DateTime::from_timestamp(s, 0))
        .map(|utc| {
            utc.with_timezone(&chrono::Local)
                .format("%d/%m/%Y %H:%M")
                .to_string()
        })
        .unwrap_or_default()
}

/// Date relative à `now` (secondes Unix) : « aujourd'hui », « hier », « il y a 3 j »,
/// « il y a 2 sem. », « il y a 5 mois », puis la date seule au-delà d'un an
/// (« 18 avr. 2025 »). Une date dans le futur s'affiche en entier.
pub fn relative_date(secs: Option<i64>, now: i64) -> String {
    use chrono::{Datelike, TimeZone};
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
        2..=6 => format!(
            "{} {days} {}",
            text::GUI_DATE_AGO.get(),
            text::GUI_DATE_DAYS.get()
        ),
        7..=34 => format!(
            "{} {} {}",
            text::GUI_DATE_AGO.get(),
            days / 7,
            text::GUI_DATE_WEEKS.get()
        ),
        35..=364 => format!(
            "{} {} {}",
            text::GUI_DATE_AGO.get(),
            (days / 30).max(1),
            text::GUI_DATE_MONTHS.get()
        ),
        _ if days < 0 => date(secs),
        _ => format!(
            "{} {} {}",
            when.day(),
            text::GUI_MONTHS_SHORT.get()[when.month0() as usize],
            when.year()
        ),
    }
}

/// Entier avec séparateur de milliers français : « 1 234 567 ».
pub fn count(n: u64) -> String {
    scandisk_core::units::format_count(n)
}

/// Durée « 3,2 s » ou « 2 min 05 s ».
pub fn duration(d: Duration) -> String {
    let secs = d.as_secs_f64();
    if secs < 60.0 {
        format!("{secs:.1} s").replacen('.', ",", 1)
    } else {
        let total = d.as_secs();
        format!("{} min {:02} s", total / 60, total % 60)
    }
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
