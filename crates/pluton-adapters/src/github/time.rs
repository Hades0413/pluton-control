//! Fechas de GitHub a segundos Unix. Sin dependencias: solo hacen falta dos formatos.

use pluton_domain::time::Timestamp;

/// Acepta `2026-12-27T10:00:00Z` (JSON, con o sin fracción) y `2027-03-27 20:09:32 UTC` o `… -0500` (cabecera de
/// caducidad).
pub(super) fn parse(text: &str) -> Option<Timestamp> {
    let text = text.trim();
    let (date_time, rest) = (text.get(..19)?, text.get(19..)?);
    let bytes = date_time.as_bytes();
    let separators = [(4, b'-'), (7, b'-'), (13, b':'), (16, b':')];
    if separators
        .iter()
        .any(|&(at, sep)| bytes.get(at) != Some(&sep))
        || !matches!(bytes.get(10), Some(b'T' | b' '))
    {
        return None;
    }
    let year = number(date_time.get(0..4)?)?;
    let month = number(date_time.get(5..7)?)?;
    let day = number(date_time.get(8..10)?)?;
    let hour = number(date_time.get(11..13)?)?;
    let minute = number(date_time.get(14..16)?)?;
    let second = number(date_time.get(17..19)?)?;
    if !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || hour > 23
        || minute > 59
        || second > 60
    {
        return None;
    }
    let local = days_from_civil(year, month, day) * 86_400 + hour * 3600 + minute * 60 + second;
    Some(Timestamp(local - offset(rest)?))
}

fn number(text: &str) -> Option<i64> {
    text.bytes()
        .all(|byte| byte.is_ascii_digit())
        .then(|| text.parse().ok())?
}

/// Desfase respecto a UTC en segundos.
fn offset(rest: &str) -> Option<i64> {
    let rest = match rest.strip_prefix('.') {
        Some(fraction) => fraction.trim_start_matches(|c: char| c.is_ascii_digit()),
        None => rest,
    }
    .trim();
    if matches!(rest, "Z" | "UTC") {
        return Some(0);
    }
    let sign = match rest.get(..1)? {
        "+" => 1,
        "-" => -1,
        _ => return None,
    };
    let digits: String = rest.get(1..)?.chars().filter(|&c| c != ':').collect();
    if digits.len() != 4 {
        return None;
    }
    let hours = number(digits.get(..2)?)?;
    let minutes = number(digits.get(2..)?)?;
    Some(sign * (hours * 3600 + minutes * 60))
}

/// Días desde 1970-01-01 en el calendario gregoriano (algoritmo `days_from_civil` de Howard Hinnant).
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year.rem_euclid(400);
    let day_of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

#[cfg(test)]
mod tests {
    use super::parse;
    use pluton_domain::time::Timestamp;

    #[test]
    fn reads_the_formats_github_sends() {
        for (text, expected) in [
            ("1970-01-01T00:00:00Z", 0),
            ("2000-03-01T00:00:00Z", 951_868_800),
            ("2024-02-29T12:30:15.123Z", 1_709_209_815),
            ("2027-03-27 20:09:32 UTC", 1_806_178_172),
            ("2027-03-27 15:09:32 -0500", 1_806_178_172),
            ("2027-03-28T01:39:32+05:30", 1_806_178_172),
        ] {
            assert_eq!(parse(text), Some(Timestamp(expected)), "{text}");
        }
    }

    #[test]
    fn rejects_anything_else() {
        for text in [
            "",
            "tomorrow",
            "2027-03-27",
            "2027-13-01T00:00:00Z",
            "2027-03-27T24:00:00Z",
            "2027/03/27 20:09:32 UTC",
            "2027-03-27 20:09:32",
            "2027-03-27 20:09:32 CET",
            "2027-03-27 20:09:32 +05",
            "+027-03-27 20:09:32 UTC",
            "2027-03-27 20:09:3é UTC",
        ] {
            assert_eq!(parse(text), None, "{text}");
        }
    }
}
