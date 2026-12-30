//! Caducidades: las que la persona apunta y las fechas del calendario. **Nunca se guarda el valor de una clave**: los
//! textos con forma de credencial se rechazan.

use crate::account::looks_like_token;
use crate::time::{Timestamp, day_number, year_month};

/// Entradas que se guardan como mucho.
pub const MAX_EXPIRATIONS: usize = 500;
pub const MAX_NAME: usize = 120;
pub const MAX_TEXT: usize = 500;
pub const MAX_NOTICE_DAYS: u16 = 365;
/// Aviso previo si no se dice otro.
pub const DEFAULT_NOTICE_DAYS: u16 = 14;

/// Un día del calendario gregoriano, sin hora ni zona: días desde 1970-01-01.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Date(pub i64);

impl Date {
    /// El día local de un instante; `offset` son los segundos que la zona lleva de adelanto sobre UTC.
    #[must_use]
    pub fn local(at: Timestamp, offset: i32) -> Self {
        Self(day_number(Timestamp(
            at.0.saturating_add(i64::from(offset)),
        )))
    }

    /// `AAAA-MM-DD`, entre 1970 y 9999. Una fecha que no existe (30 de febrero) no vale.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let bytes = text.as_bytes();
        let shape = bytes.len() == 10
            && bytes.iter().enumerate().all(|(index, byte)| match index {
                4 | 7 => *byte == b'-',
                _ => byte.is_ascii_digit(),
            });
        if !shape {
            return None;
        }
        let number = |from: usize, to: usize| text.get(from..to)?.parse::<i64>().ok();
        let (year, month, day) = (number(0, 4)?, number(5, 7)?, number(8, 10)?);
        if year < 1970 || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
            return None;
        }
        let date = Self(days_from_civil(year, month, day));
        // Un día que se pasa del mes cae en el siguiente.
        (year_month(date.0) == (year, month)).then_some(date)
    }

    /// Año, mes y día.
    #[must_use]
    pub fn civil(self) -> (i64, i64, i64) {
        let (year, month) = year_month(self.0);
        (year, month, self.0 - days_from_civil(year, month, 1) + 1)
    }

    /// Días que faltan desde `today`; negativo si ya pasó.
    #[must_use]
    pub fn days_from(self, today: Self) -> i64 {
        self.0.saturating_sub(today.0)
    }
}

impl std::fmt::Display for Date {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (year, month, day) = self.civil();
        write!(f, "{year:04}-{month:02}-{day:02}")
    }
}

/// «`days_from_civil`»: la inversa de [`year_month`].
const fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let yoe = year - era * 400;
    let month = if month > 2 { month - 3 } else { month + 9 };
    let doy = (153 * month + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Algo que caduca y que la persona ha apuntado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Expiration {
    pub id: u32,
    pub name: String,
    pub date: Date,
    /// Para qué sirve.
    pub purpose: String,
    /// Dónde se renueva.
    pub renew_at: String,
    /// Días antes en que empieza a avisar.
    pub notice_days: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ExpiryStatus {
    /// Ya pasó el día.
    Expired,
    /// Dentro del aviso previo (también el propio día).
    Soon,
    Later,
}

impl ExpiryStatus {
    #[must_use]
    pub fn of(days_left: i64, notice_days: u16) -> Self {
        if days_left < 0 {
            Self::Expired
        } else if days_left <= i64::from(notice_days) {
            Self::Soon
        } else {
            Self::Later
        }
    }
}

/// Por qué no se admite una entrada.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InvalidExpiration {
    /// Sin nombre, o un texto demasiado largo.
    Text,
    /// Algún texto parece una clave.
    Credential,
    Notice,
    Full,
}

impl Expiration {
    /// Recorta los textos y comprueba que se pueden guardar.
    ///
    /// # Errors
    ///
    /// Ver [`InvalidExpiration`].
    pub fn validated(mut self) -> Result<Self, InvalidExpiration> {
        for text in [&mut self.name, &mut self.purpose, &mut self.renew_at] {
            *text = text.trim().to_owned();
            if text.chars().any(|c| c.is_control() && c != '\n') {
                return Err(InvalidExpiration::Text);
            }
            if looks_like_credential(text) {
                return Err(InvalidExpiration::Credential);
            }
        }
        let fits = !self.name.is_empty()
            && self.name.chars().count() <= MAX_NAME
            && !self.name.contains('\n')
            && self.purpose.chars().count() <= MAX_TEXT
            && self.renew_at.chars().count() <= MAX_TEXT;
        if !fits {
            return Err(InvalidExpiration::Text);
        }
        if self.notice_days > MAX_NOTICE_DAYS {
            return Err(InvalidExpiration::Notice);
        }
        Ok(self)
    }
}

/// Prefijos con los que empiezan claves conocidas, aparte de las de GitHub.
const PREFIXES: [&str; 14] = [
    "sk-", "sk_live_", "sk_test_", "rk_live_", "AKIA", "ASIA", "AIza", "ya29.", "xoxb-", "xoxp-",
    "xapp-", "glpat-", "npm_", "eyJ",
];
/// Palabras tras las que un `:` o `=` anuncia el valor de una clave.
const LABELS: [&str; 9] = [
    "password",
    "contraseña",
    "passwd",
    "clave",
    "token",
    "secret",
    "secreto",
    "apikey",
    "api_key",
];
/// Tras estas, un valor de solo letras también es una clave si no le sigue nada: una frase sigue.
const PASSWORD_LABELS: [&str; 3] = ["password", "contraseña", "passwd"];

/// Algo con forma de clave. Puede equivocarse por exceso (un identificador largo y revuelto): se prefiere rechazar.
#[must_use]
pub fn looks_like_credential(text: &str) -> bool {
    if looks_like_token(text) || text.contains("-----BEGIN") {
        return true;
    }
    let words = || text.split(|c: char| c.is_whitespace() || "\"'`()[]{}<>,;".contains(c));
    // `usuario:clave@servidor` en una dirección.
    let userinfo = words().any(|word| {
        word.split_once("://")
            .and_then(|(_, rest)| rest.split(['/', '?', '#']).next())
            .and_then(|host| host.rsplit_once('@'))
            .is_some_and(|(user, _)| user.contains(':'))
    });
    let assigned = text.lines().any(|line| {
        let lower = line.to_lowercase();
        LABELS.iter().any(|label| {
            lower.match_indices(label).any(|(at, _)| {
                let rest = lower[at + label.len()..].trim_start();
                rest.strip_prefix([':', '=']).is_some_and(|value| {
                    let mut words = value.split_whitespace();
                    let value = words.next().unwrap_or_default();
                    let alone = words.next().is_none() && PASSWORD_LABELS.contains(label);
                    value.len() >= 6 && (alone || value.chars().any(|c| !c.is_alphabetic()))
                })
            })
        })
    });
    userinfo
        || assigned
        || words().any(|word| is_secret_shape(word.trim_matches('.')))
        || words()
            .flat_map(|word| word.split(['/', '?', '&', '=', '#', ':', '@']))
            .any(is_secret_word)
}

/// UUID o clave de 40 caracteres en base64. En una dirección, donde los identificadores son corrientes, solo cuenta el
/// UUID de un parámetro que se llame como una clave.
fn is_secret_shape(word: &str) -> bool {
    if word.contains("://") {
        let query = word.split_once('?').map_or("", |(_, query)| query);
        return query
            .split(['&', '#'])
            .filter_map(|pair| pair.split_once('='))
            .any(|(name, value)| {
                let name = name.to_ascii_lowercase();
                let secret =
                    name.ends_with("key") || LABELS.iter().any(|label| name.contains(label));
                secret && is_uuid(value)
            });
    }
    word.split(['=', ':', '?', '&'])
        .any(|piece| is_uuid(piece) || is_base64_key(piece))
}

fn is_uuid(word: &str) -> bool {
    word.split('-').map(str::len).eq([8, 4, 4, 4, 12])
        && word.bytes().all(|b| b == b'-' || b.is_ascii_hexdigit())
}

fn is_base64_key(word: &str) -> bool {
    let has = |test: fn(&u8) -> bool| word.bytes().any(|b| test(&b));
    word.len() == 40
        && !word.starts_with('/')
        && word.contains(['/', '+'])
        && word
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"/+".contains(&b))
        && has(u8::is_ascii_digit)
        && has(u8::is_ascii_lowercase)
        && has(u8::is_ascii_uppercase)
}

fn is_secret_word(word: &str) -> bool {
    let prefixed = PREFIXES
        .iter()
        .any(|prefix| word.starts_with(prefix) && word.len() >= prefix.len() + 12);
    if prefixed {
        return true;
    }
    if word.len() < 20
        || !word
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"+_-.".contains(&b))
    {
        return false;
    }
    let has = |test: fn(&u8) -> bool| word.bytes().any(|b| test(&b));
    let digits = has(u8::is_ascii_digit);
    let lower = has(u8::is_ascii_lowercase);
    let upper = has(u8::is_ascii_uppercase);
    // Un tramo largo sin separadores que mezcla mayúsculas, minúsculas y cifras, o una huella hexadecimal. Un nombre
    // como `copias-de-seguridad-2027` se parte por sus guiones y no llega.
    word.split(['-', '_', '.']).any(|run| {
        run.len() >= 20
            && digits
            && ((lower && upper) || (run.len() >= 32 && run.bytes().all(|b| b.is_ascii_hexdigit())))
    }) || (word.len() >= 32 && digits && lower && upper && !word.contains(['.', '_']))
}

#[cfg(test)]
mod tests {
    use super::{Date, Expiration, ExpiryStatus, InvalidExpiration, looks_like_credential};
    use crate::time::Timestamp;

    fn date(text: &str) -> Date {
        Date::parse(text).unwrap()
    }

    #[test]
    fn leap_years_and_dates_that_do_not_exist() {
        for good in [
            "2028-02-29",
            "2000-02-29",
            "2027-12-31",
            "1970-01-01",
            "2400-02-29",
        ] {
            assert_eq!(date(good).to_string(), good);
        }
        for bad in [
            "2027-02-29",
            "2100-02-29",
            "2027-04-31",
            "2027-13-01",
            "2027-00-10",
            "2027-1-01",
            "1969-12-31",
            "2027-01-00",
            "2027/01/01",
            "",
        ] {
            assert_eq!(Date::parse(bad), None, "{bad}");
        }
        assert_eq!(date("2028-03-01").days_from(date("2028-02-28")), 2);
        assert_eq!(date("2027-03-01").days_from(date("2027-02-28")), 1);
        assert_eq!(date("2029-01-01").days_from(date("2028-01-01")), 366);
    }

    #[test]
    fn the_local_day_depends_on_the_time_zone() {
        // 2027-12-31 23:30 UTC.
        let at = Timestamp(date("2027-12-31").0 * 86_400 + 23 * 3600 + 30 * 60);

        assert_eq!(Date::local(at, 0), date("2027-12-31"));
        assert_eq!(Date::local(at, 3600), date("2028-01-01"));
        assert_eq!(Date::local(at, -5 * 3600), date("2027-12-31"));
        // Justo tras medianoche UTC, al oeste aún es el día anterior.
        let midnight = Timestamp(date("2028-03-01").0 * 86_400);
        assert_eq!(Date::local(midnight, -3600), date("2028-02-29"));
    }

    #[test]
    fn warns_from_the_notice_day_and_expires_the_day_after() {
        assert_eq!(ExpiryStatus::of(15, 14), ExpiryStatus::Later);
        assert_eq!(ExpiryStatus::of(14, 14), ExpiryStatus::Soon);
        assert_eq!(ExpiryStatus::of(0, 0), ExpiryStatus::Soon);
        assert_eq!(ExpiryStatus::of(-1, 14), ExpiryStatus::Expired);
    }

    #[test]
    fn rejects_anything_shaped_like_a_credential() {
        // Se construye: el repositorio no lleva cadenas con forma de credencial.
        let hook = format!("https://example.test/hook?key={}", "9f86d081".repeat(5));
        let uuid = ["0b9f6c1e", "7d3a", "4c52", "9e1b", "5a8f7c2d4e60"].join("-");
        let base64 = ["wJalrXUtnFEMI", "K7MDENG", "bPxRfiCYEXAMPLEKEY"].join("/");
        let plus = base64.replace('/', "+");
        let in_query = format!("https://example.test/hook?api_key={uuid}");
        let after_name = format!("AWS_SECRET={base64}");
        let password = ["contraseña", "caballobateriagrapa"].join(": ");
        let english = ["password", "correcthorsebattery"].join(": ");
        for secret in [
            uuid.as_str(),
            base64.as_str(),
            plus.as_str(),
            in_query.as_str(),
            after_name.as_str(),
            password.as_str(),
            english.as_str(),
            "ghp_abcdefghijklmnop1234",
            "la clave es github_pat_11ABCDEFG0example",
            "sk-proj-AbCdEf0123456789xyz",
            "AKIAIOSFODNN7EXAMPLE",
            "AIzaSyA1234567890abcdefghij",
            "-----BEGIN PRIVATE KEY-----",
            "password: hunter2hunter2",
            "Contraseña=Abc123!x",
            "https://usuario:secreta@example.test/panel",
            hook.as_str(),
            "Zk3jd9QpLm2xVb7nRt5yWc8a",
        ] {
            assert!(looks_like_credential(secret), "{secret}");
        }
        let tenant = format!("https://example.test/tenants/{uuid}/overview");
        let record = format!("https://example.test/panel?id={uuid}");
        for plain in [
            tenant.as_str(),
            record.as_str(),
            "Contraseña: guardada en el gestor de la oficina",
            "Password: see the team vault",
            "Panel/Facturacion/Suscripciones/Renovar/2027",
            "https://example.test/Account/Billing2027/Renew+Plan",
            "Certificado del dominio example.test",
            "Token del runner de compilación",
            "Se renueva en https://example.test/account/settings/certificates-and-domains-2027",
            "Panel > Facturación > Suscripciones",
            "Clave de firma: la guarda el llavero",
            "copias-de-seguridad-del-servidor-2027",
            "",
        ] {
            assert!(!looks_like_credential(plain), "{plain}");
        }
    }

    #[test]
    fn validates_an_entry_before_keeping_it() {
        let entry = |name: &str, purpose: &str, notice_days: u16| Expiration {
            id: 1,
            name: name.to_owned(),
            date: date("2027-03-27"),
            purpose: purpose.to_owned(),
            renew_at: String::new(),
            notice_days,
        };

        assert_eq!(
            entry("  Dominio ", "", 14).validated().unwrap().name,
            "Dominio"
        );
        assert_eq!(entry(" ", "", 14).validated(), Err(InvalidExpiration::Text));
        assert_eq!(
            entry(&"a".repeat(121), "", 14).validated(),
            Err(InvalidExpiration::Text)
        );
        assert_eq!(
            entry("Dominio", "", 366).validated(),
            Err(InvalidExpiration::Notice)
        );
        assert_eq!(
            entry("Dominio", "ghp_abcdefghijklmnop", 14).validated(),
            Err(InvalidExpiration::Credential)
        );
    }
}
