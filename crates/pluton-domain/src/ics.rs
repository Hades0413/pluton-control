//! Las caducidades en iCalendar (RFC 5545): eventos de día completo, sin zona horaria, con un aviso previo.

use std::fmt::Write as _;

use crate::expiry::Date;
use crate::time::Timestamp;

/// Un día que exportar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CalendarEntry {
    /// Estable entre exportaciones: al volver a importar se actualiza en vez de duplicarse.
    pub uid: String,
    pub date: Date,
    pub summary: String,
    pub description: String,
    pub notice_days: u16,
}

/// Bytes por línea como mucho, sin contar el salto.
const LINE: usize = 75;

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\\' | ';' | ',' => {
                out.push('\\');
                out.push(c);
            }
            '\n' => out.push_str("\\n"),
            // Un salto suelto partiría la línea y permitiría inventar propiedades.
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

/// Parte la línea en tramos de 75 bytes sin cortar un carácter; las siguientes empiezan con un espacio.
fn push_line(out: &mut String, line: &str) {
    let mut used = 0;
    for c in line.chars() {
        if used + c.len_utf8() > LINE {
            out.push_str("\r\n ");
            used = 1;
        }
        out.push(c);
        used += c.len_utf8();
    }
    out.push_str("\r\n");
}

fn compact(date: Date) -> String {
    let (year, month, day) = date.civil();
    format!("{year:04}{month:02}{day:02}")
}

fn stamp(at: Timestamp) -> String {
    let secs = at.0.rem_euclid(86_400);
    format!(
        "{}T{:02}{:02}{:02}Z",
        compact(Date::local(at, 0)),
        secs / 3600,
        secs / 60 % 60,
        secs % 60
    )
}

#[must_use]
pub fn calendar(entries: &[CalendarEntry], now: Timestamp) -> String {
    let mut out = String::new();
    for line in [
        "BEGIN:VCALENDAR",
        "VERSION:2.0",
        "PRODID:-//Pluton Control//Caducidades//ES",
        "CALSCALE:GREGORIAN",
    ] {
        push_line(&mut out, line);
    }
    let now = stamp(now);
    for entry in entries {
        let mut property = String::new();
        let mut add = |out: &mut String, name: &str, value: &str| {
            property.clear();
            // Escribir en una cadena no falla.
            write!(property, "{name}:{value}").ok();
            push_line(out, &property);
        };
        add(&mut out, "BEGIN", "VEVENT");
        add(&mut out, "UID", &escape(&entry.uid));
        add(&mut out, "DTSTAMP", &now);
        add(&mut out, "DTSTART;VALUE=DATE", &compact(entry.date));
        // El último día de 9999 no tiene siguiente con cuatro cifras; sin `DTEND` el evento dura ese día.
        let end = Date(entry.date.0 + 1);
        if end.civil().0 <= 9999 {
            add(&mut out, "DTEND;VALUE=DATE", &compact(end));
        }
        add(&mut out, "SUMMARY", &escape(&entry.summary));
        if !entry.description.is_empty() {
            add(&mut out, "DESCRIPTION", &escape(&entry.description));
        }
        add(&mut out, "TRANSP", "TRANSPARENT");
        if entry.notice_days > 0 {
            add(&mut out, "BEGIN", "VALARM");
            add(&mut out, "ACTION", "DISPLAY");
            add(&mut out, "DESCRIPTION", &escape(&entry.summary));
            add(&mut out, "TRIGGER", &format!("-P{}D", entry.notice_days));
            add(&mut out, "END", "VALARM");
        }
        add(&mut out, "END", "VEVENT");
    }
    push_line(&mut out, "END:VCALENDAR");
    out
}

#[cfg(test)]
mod tests {
    use super::{CalendarEntry, calendar};
    use crate::expiry::Date;
    use crate::time::Timestamp;

    fn entry(date: &str, summary: &str) -> CalendarEntry {
        CalendarEntry {
            uid: "expiry-1@pluton-control".to_owned(),
            date: Date::parse(date).unwrap(),
            summary: summary.to_owned(),
            description: "uno; dos, tres\\\ncuatro".to_owned(),
            notice_days: 14,
        }
    }

    #[test]
    fn an_all_day_event_ends_the_next_day_also_in_leap_years() {
        let text = calendar(
            &[
                entry("2028-02-28", "Dominio"),
                entry("2027-12-31", "Certificado"),
            ],
            Timestamp(86_400 + 3_661),
        );

        assert!(text.starts_with("BEGIN:VCALENDAR\r\nVERSION:2.0\r\n"));
        assert!(text.ends_with("END:VCALENDAR\r\n"));
        assert!(text.contains("DTSTART;VALUE=DATE:20280228\r\nDTEND;VALUE=DATE:20280229\r\n"));
        assert!(text.contains("DTSTART;VALUE=DATE:20271231\r\nDTEND;VALUE=DATE:20280101\r\n"));
        assert!(text.contains("DTSTAMP:19700102T010101Z\r\n"));
        assert!(text.contains("DESCRIPTION:uno\\; dos\\, tres\\\\\\ncuatro\r\n"));
        assert!(text.contains("TRIGGER:-P14D\r\n"));
    }

    #[test]
    fn the_last_day_of_9999_never_writes_a_five_digit_year() {
        let text = calendar(&[entry("9999-12-31", "Dominio")], Timestamp(0));

        assert!(text.contains("DTSTART;VALUE=DATE:99991231\r\n"));
        assert!(!text.contains("DTEND"), "{text}");
    }

    #[test]
    fn long_lines_are_folded_without_splitting_a_character() {
        let summary = "ñ".repeat(200);
        let text = calendar(&[entry("2027-01-01", &summary)], Timestamp(0));

        assert!(text.split("\r\n").all(|line| line.len() <= 75), "{text}");
        assert!(
            text.replace("\r\n ", "")
                .contains(&format!("SUMMARY:{summary}\r\n"))
        );
    }

    #[test]
    fn a_text_cannot_add_properties() {
        let text = calendar(&[entry("2027-01-01", "a\r\nATTENDEE:x")], Timestamp(0));

        assert!(!text.contains("\r\nATTENDEE"));
    }
}
