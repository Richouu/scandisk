//! Mise en forme des valeurs affichées (dates, nombres, durées).

use std::time::Duration;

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

/// Entier avec séparateur de milliers français : « 1 234 567 ».
pub fn count(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(' ');
        }
        out.push(c);
    }
    out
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
    fn unknown_date_is_empty() {
        assert_eq!(date(None), "");
        assert!(!date(Some(0)).is_empty());
    }
}
