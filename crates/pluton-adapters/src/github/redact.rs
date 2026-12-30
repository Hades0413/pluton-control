//! Tapa las credenciales de un archivo y entrega solo las líneas de alrededor del secreto.
//!
//! Es la única puerta del contenido de un archivo (y del título de su commit) hacia el resto de la aplicación y
//! **falla cerrado**: ante la duda se tapa de más (la línea entera) o no hay fragmento. Trabaja sobre préstamos del
//! texto original: no hace copias del secreto. Tapa en cuatro pasos, sobre todo lo que se enseñe:
//!
//! 1. Lo que señala GitHub, por columnas. Comprobado con un caso real en ASCII: la primera columna empieza en 1 y la
//!    final queda fuera. Aun así se tapa un byte más, salvo que sea la comilla o el separador que cierra. En líneas no
//!    ASCII no se sabe qué cuenta una columna y se tapa la línea entera.
//! 2. Las repeticiones de ese texto en el fragmento y en el título.
//! 3. Lo que parece una credencial: prefijos conocidos, cadenas de aspecto aleatorio, lo asignado a un nombre como
//!    `password` o `token` y las credenciales de una dirección.
//! 4. En archivos de secretos (`.env`, claves…), todo valor.
//!
//! Los pasos 3 y 4 son reglas aproximadas: una contraseña corta, sin un nombre que la delate y fuera de esos archivos
//! puede quedar a la vista.

use std::ops::Range;

use pluton_domain::detail::{CodeLine, NoCode};
use pluton_domain::log::sanitize;
use pluton_domain::mask;
#[cfg(test)]
use pluton_domain::mask::MASK;
use pluton_domain::mask::{
    Cover, MAX_LINE, MIN_NEEDLE, MIN_WORD, cover_blocks, literals, looks_random, marker, render,
    widen, words,
};

/// Un nombre de clave o de secreto de Actions.
const MAX_NAME: usize = 100;
/// Líneas antes y después sin pedir más.
const CONTEXT: usize = 3;
/// Cuántas líneas más, por cada lado, trae cada tramo, y cuántos tramos se pueden pedir.
const STEP: usize = 20;
const MAX_STEPS: usize = 5;
/// Un secreto que ocupe más líneas que esto no se enseña.
const MAX_SECRET_LINES: usize = 80;
/// Más textos que buscar solo salen de un secreto en un archivo minificado: no se enseña.
const MAX_NEEDLES: usize = 500;

/// Dónde dice GitHub que está un secreto. Las líneas y las columnas empiezan en 1.
#[derive(Debug, Clone, Copy)]
pub(super) struct Span {
    pub(super) start_line: u32,
    pub(super) end_line: u32,
    pub(super) start_column: Option<u32>,
    pub(super) end_column: Option<u32>,
}

/// Lo que se quiere enseñar. Sin `Debug`: lleva el texto sin tapar.
pub(super) struct Source<'a> {
    pub(super) path: &'a str,
    pub(super) bytes: &'a [u8],
    pub(super) target: Span,
    /// Las demás ubicaciones en el mismo contenido.
    pub(super) others: &'a [Span],
    /// Primera línea del mensaje del commit.
    pub(super) title: Option<&'a str>,
    /// Tramos de contexto de más.
    pub(super) expand: u32,
}

/// Ya tapado.
#[derive(Debug)]
pub(super) struct Snippet {
    pub(super) lines: Vec<CodeLine>,
    pub(super) title: Option<String>,
    pub(super) more_lines: bool,
}

/// El fragmento tapado alrededor de `source.target`.
pub(super) fn snippet(source: &Source<'_>) -> Result<Snippet, NoCode> {
    if source.bytes.contains(&0) {
        return Err(NoCode::Binary);
    }
    let text = std::str::from_utf8(source.bytes).map_err(|_| NoCode::Binary)?;
    let mut lines: Vec<&str> = text
        .split('\n')
        .map(|line| line.strip_suffix('\r').unwrap_or(line))
        .collect();
    if text.ends_with('\n') {
        lines.pop();
    }
    // Con retornos sueltos las líneas de GitHub no serían estas.
    if lines.iter().any(|line| line.contains('\r')) {
        return Err(NoCode::Mismatch);
    }
    let target = line_range(source.target, lines.len())?;
    if target.len() > MAX_SECRET_LINES {
        return Err(NoCode::TooLarge);
    }
    let steps = usize::try_from(source.expand).map_or(MAX_STEPS, |steps| steps.min(MAX_STEPS));
    let context = CONTEXT + steps * STEP;
    let first = target.start.saturating_sub(context);
    let last = target.end.saturating_add(context).min(lines.len());

    let mut covers: Vec<Cover> = lines.iter().map(|_| Cover::default()).collect();
    let mut needles = Vec::new();
    for &span in std::iter::once(&source.target).chain(source.others) {
        let range = line_range(span, lines.len())?;
        let line = lines[range.start];
        if let Some((cover, secret)) = locate(line, span).filter(|_| range.len() == 1) {
            needles.extend(words(&line[cover.clone()]).filter(|word| word.len() >= MIN_WORD));
            if secret.len() >= MIN_NEEDLE {
                needles.push(secret);
            }
            covers[range.start].ranges.push(cover);
        } else {
            for index in range {
                let line = lines[index];
                covers[index].whole = true;
                needles.extend(
                    words(line).filter(|word| word.len() >= MIN_WORD && !word.starts_with("-----")),
                );
                // Lo que va entre comillas puede ser el secreto aunque sea corto.
                needles.extend(
                    literals(line)
                        .filter(|(range, name)| !name && range.len() >= MIN_NEEDLE)
                        .map(|(range, _)| &line[range]),
                );
            }
        }
    }
    needles.sort_unstable();
    needles.dedup();
    if needles.len() > MAX_NEEDLES {
        return Err(NoCode::TooLarge);
    }

    if secrets_file(source.path) {
        cover_values(source.path, &lines, &mut covers);
    }
    cover_blocks(&lines, &mut covers);

    let shown = lines[first..last]
        .iter()
        .zip(&mut covers[first..last])
        .enumerate()
        .map(|(offset, (line, cover))| {
            let index = first + offset;
            Ok(CodeLine {
                number: u32::try_from(index + 1).map_err(|_| NoCode::TooLarge)?,
                text: render(line, cover, &needles),
                flagged: target.contains(&index),
            })
        })
        .collect::<Result<_, NoCode>>()?;
    Ok(Snippet {
        lines: shown,
        title: source
            .title
            .map(|title| render(title.trim(), &mut Cover::default(), &needles))
            .filter(|title| !title.is_empty()),
        more_lines: steps < MAX_STEPS && (first > 0 || last < lines.len()),
    })
}

/// `clave: valor` de un flujo donde el valor es una palabra fija de Actions o solo el nombre de un secreto: taparlo
/// esconde lo que explica un fallo de permisos y no protege nada. La línea entera tiene que ser eso.
pub(super) fn harmless(line: &str) -> bool {
    let Some((key, value)) = line.trim().trim_start_matches("- ").split_once(':') else {
        return false;
    };
    let name = |text: &str| {
        !text.is_empty()
            && text.len() <= MAX_NAME
            // Pegar el token donde va su nombre es un error habitual.
            && mask::path(text) == text
            && text
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
    };
    let value = value.trim();
    let fixed = matches!(
        value,
        "read" | "write" | "none" | "inherit" | "true" | "false" | "read-all" | "write-all"
    );
    let reference = value
        .strip_prefix("${{")
        .and_then(|rest| rest.strip_suffix("}}"))
        .map(str::trim)
        .is_some_and(|inner| {
            inner == "github.token" || inner.strip_prefix("secrets.").is_some_and(name)
        });
    name(key.trim()) && (fixed || reference)
}

/// `value: …` justo debajo de un `name: DB_PASSWORD`: el nombre delator está en la otra línea.
pub(super) fn cover_named_values(lines: &[&str], covers: &mut [Cover]) {
    for (index, pair) in lines.windows(2).enumerate() {
        let entry = |line: &str| -> Option<(String, String)> {
            let (key, value) = line.trim().trim_start_matches("- ").split_once(':')?;
            Some((key.trim().to_owned(), value.trim().to_owned()))
        };
        let (Some((name, named)), Some((key, value))) = (entry(pair[0]), entry(pair[1])) else {
            continue;
        };
        if name == "name" && key == "value" && !value.is_empty() && mask::sensitive(&named) {
            covers[index + 1].whole = true;
        }
    }
}

/// Un archivo entero con las mismas protecciones que un fragmento, sin un secreto señalado.
pub(crate) fn whole(path: &str, bytes: &[u8]) -> Result<Vec<CodeLine>, NoCode> {
    if bytes.contains(&0) {
        return Err(NoCode::Binary);
    }
    let text = std::str::from_utf8(bytes).map_err(|_| NoCode::Binary)?;
    let lines: Vec<&str> = text.lines().collect();
    let mut covers: Vec<Cover> = lines.iter().map(|_| Cover::default()).collect();
    if secrets_file(path) {
        cover_values(path, &lines, &mut covers);
    }
    cover_blocks(&lines, &mut covers);
    cover_named_values(&lines, &mut covers);
    lines
        .iter()
        .zip(&mut covers)
        .enumerate()
        .map(|(index, (line, cover))| {
            if harmless(line) {
                *cover = Cover::default();
                return Ok(CodeLine {
                    number: u32::try_from(index + 1).map_err(|_| NoCode::TooLarge)?,
                    text: sanitize(line),
                    flagged: false,
                });
            }
            Ok(CodeLine {
                number: u32::try_from(index + 1).map_err(|_| NoCode::TooLarge)?,
                // Los retornos sueltos y demás controles los quita `render`.
                text: render(line, cover, &[]),
                flagged: false,
            })
        })
        .collect()
}

/// Los índices (desde 0) de las líneas de una ubicación.
fn line_range(span: Span, lines: usize) -> Result<Range<usize>, NoCode> {
    let start = usize::try_from(span.start_line).map_err(|_| NoCode::Mismatch)?;
    let end = usize::try_from(span.end_line).map_err(|_| NoCode::Mismatch)?;
    (start >= 1 && start <= end && end <= lines)
        .then(|| start - 1..end)
        .ok_or(NoCode::Mismatch)
}

/// Qué tapar de la línea y cuál es el secreto, o `None` si no se puede saber con seguridad (y se tapa entera).
fn locate(line: &str, span: Span) -> Option<(Range<usize>, &str)> {
    // Una línea no ASCII (o con la marca de orden de bytes) no dice qué cuenta una columna.
    if line.len() > MAX_LINE || !line.is_ascii() {
        return None;
    }
    let start = usize::try_from(span.start_column?).ok()?;
    let end = usize::try_from(span.end_column?).ok()?;
    if start < 1 || start >= end || start > line.len() || end > line.len() + 1 {
        return None;
    }
    let secret = start - 1..(end - 1).min(line.len());
    let mut cover = secret.clone();
    // Un byte de margen, sin comerse lo que cierra.
    if line
        .as_bytes()
        .get(cover.end)
        .is_some_and(|next| !matches!(next, b'"' | b'\'' | b'`' | b' ' | b',' | b';'))
    {
        cover.end += 1;
    }
    Some((widen(line, cover), &line[secret]))
}

fn file_name(path: &str) -> String {
    path.rsplit('/').next().unwrap_or(path).to_ascii_lowercase()
}

fn extension_in(name: &str, extensions: &[&str]) -> bool {
    name.rsplit_once('.')
        .is_some_and(|(_, extension)| extensions.contains(&extension))
}

/// En una clave no hay nombres: un cuerpo en base64 que acaba en `=` lo parecería.
fn key_file(name: &str) -> bool {
    name.starts_with("id_")
        || extension_in(name, &["pem", "key", "ppk", "asc", "crt", "p12", "pfx"])
}

/// Archivos hechos para guardar credenciales: se enseñan los nombres y ningún valor.
pub(super) fn secrets_file(path: &str) -> bool {
    let name = file_name(path);
    key_file(&name)
        || name.starts_with(".env")
        || matches!(
            name.as_str(),
            ".netrc" | ".npmrc" | ".pypirc" | ".pgpass" | ".htpasswd" | "credentials" | "secrets"
        )
        || extension_in(
            &name,
            &[
                "env",
                "envrc",
                "gpg",
                "properties",
                "ini",
                "tfvars",
                "tfstate",
                "secret",
                "secrets",
            ],
        )
}

/// Dónde empieza el valor de `NOMBRE=valor`; `None` si la línea no es eso.
fn env_value(line: &str) -> Option<usize> {
    let at = line.find(['=', ':'])?;
    let name = line[..at].trim();
    let name = name.strip_prefix("export ").unwrap_or(name).trim();
    let plain = !name.is_empty()
        && name.len() <= 64
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-'))
        && !looks_random(name);
    plain.then_some(at + 1)
}

fn cover_values(path: &str, lines: &[&str], covers: &mut [Cover]) {
    let key = key_file(&file_name(path));
    // La comilla de un valor que sigue en las líneas siguientes.
    let mut open = None;
    for (line, cover) in lines.iter().zip(covers) {
        let trimmed = line.trim();
        if let Some(quote) = open {
            cover.whole = true;
            if line.contains(quote) {
                open = None;
            }
            continue;
        }
        if trimmed.is_empty() || marker(trimmed) {
            continue;
        }
        match env_value(line).filter(|_| !key) {
            Some(at) if line[at..].trim().is_empty() => {}
            Some(at) => {
                cover.ranges.push(at..line.len());
                let value = line[at..].trim_start();
                open = value
                    .chars()
                    .next()
                    .filter(|&c| matches!(c, '"' | '\'') && !value[1..].contains(c));
            }
            None => cover.whole = true,
        }
    }
}

#[cfg(test)]
#[path = "redact_tests.rs"]
mod tests;
