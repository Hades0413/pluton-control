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

/// Siempre igual, para no revelar la longitud.
pub(super) const MASK: &str = "••••••••";
/// Líneas antes y después sin pedir más.
const CONTEXT: usize = 3;
/// Cuántas líneas más, por cada lado, trae cada tramo, y cuántos tramos se pueden pedir.
const STEP: usize = 20;
const MAX_STEPS: usize = 5;
/// Un secreto que ocupe más líneas que esto no se enseña.
const MAX_SECRET_LINES: usize = 80;
/// En bytes. Una línea más larga (archivos minificados) se tapa entera.
const MAX_LINE: usize = 400;
/// Por debajo, buscar repeticiones taparía medio archivo.
const MIN_NEEDLE: usize = 4;
/// Palabras sueltas que se buscan cuando no se sabe cuál es el secreto.
const MIN_WORD: usize = 8;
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

/// Lo que hay que tapar de una línea.
#[derive(Default)]
struct Cover {
    whole: bool,
    ranges: Vec<Range<usize>>,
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

fn is_delimiter(c: char) -> bool {
    c.is_whitespace()
        || matches!(
            c,
            '"' | '\''
                | '`'
                | ','
                | ';'
                | '('
                | ')'
                | '{'
                | '}'
                | '['
                | ']'
                | '<'
                | '>'
                | '='
                | ':'
        )
}

fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(is_delimiter).filter(|word| !word.is_empty())
}

/// Lo que toca una palabra la tapa entera.
fn widen(line: &str, mut range: Range<usize>) -> Range<usize> {
    let inside = &line[range.clone()];
    if inside.chars().next().is_some_and(|c| !is_delimiter(c)) {
        range.start = line[..range.start]
            .char_indices()
            .rev()
            .take_while(|&(_, c)| !is_delimiter(c))
            .last()
            .map_or(range.start, |(at, _)| at);
    }
    if inside.chars().next_back().is_some_and(|c| !is_delimiter(c)) {
        range.end += line[range.end..]
            .find(is_delimiter)
            .unwrap_or(line.len() - range.end);
    }
    range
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
fn secrets_file(path: &str) -> bool {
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

/// `-----BEGIN …-----` o `-----END …-----` a solas: solo dicen la clase de clave.
fn marker(trimmed: &str) -> bool {
    (trimmed.starts_with("-----BEGIN") || trimmed.starts_with("-----END"))
        && trimmed.ends_with("-----")
        && trimmed.len() <= 64
}

/// Lo que sigue abierto de una línea a otra.
enum Block<'a> {
    /// Entre `BEGIN` y `END`.
    Pem,
    /// Lo sangrado bajo `nombre: |`.
    Indent(usize),
    /// Una cadena sin cerrar.
    Quote(&'a str),
}

fn indent(line: &str) -> usize {
    line.len() - line.trim_start().len()
}

/// Claves privadas y valores de un nombre delator que ocupan varias líneas. Se mira el archivo desde el principio: el
/// bloque puede abrirse antes del fragmento.
fn cover_blocks(lines: &[&str], covers: &mut [Cover]) {
    let mut block = None;
    for (line, cover) in lines.iter().zip(covers) {
        match block {
            Some(Block::Pem) => {
                if line.contains("-----END") {
                    block = None;
                    cover.whole |= !marker(line.trim());
                } else {
                    cover.whole = true;
                }
                continue;
            }
            Some(Block::Indent(base)) => {
                if line.trim().is_empty() || indent(line) > base {
                    cover.whole |= !line.trim().is_empty();
                    continue;
                }
                block = None;
            }
            Some(Block::Quote(quote)) => {
                cover.whole = true;
                if line.contains(quote) {
                    block = None;
                }
                continue;
            }
            None => {}
        }
        if line.contains("-----BEGIN") {
            cover.whole |= !marker(line.trim());
            if !line.contains("-----END") {
                block = Some(Block::Pem);
            }
        } else if let Some(value) = assigned(line) {
            block = opens_block(line, &line[value..]);
        }
    }
}

fn opens_block<'a>(line: &str, value: &'a str) -> Option<Block<'a>> {
    let value = value.trim();
    if value.is_empty() || value.starts_with(['|', '>']) {
        return Some(Block::Indent(indent(line)));
    }
    let quote = ["\"\"\"", "'''", "\"", "'", "`"]
        .into_iter()
        .find(|quote| value.starts_with(quote))?;
    (!value[quote.len()..].contains(quote)).then(|| Block::Quote(&value[..quote.len()]))
}

/// Trozos de nombre que delatan una credencial. A propósito amplios: tapar `author` por `auth` no hace daño.
const SENSITIVE: [&str; 16] = [
    "pass",
    "pwd",
    "secret",
    "token",
    "key",
    "credential",
    "auth",
    "cookie",
    "session",
    "dsn",
    "salt",
    "signature",
    "connectionstring",
    "connection_string",
    "contrase",
    "clave",
];

fn sensitive(text: &str) -> bool {
    let text = text.to_lowercase();
    SENSITIVE.iter().any(|word| text.contains(word))
}

/// Dónde empieza lo asignado al primer nombre delator de la línea.
fn assigned(line: &str) -> Option<usize> {
    let name_char = |c: char| c.is_alphanumeric() || matches!(c, '_' | '-' | '.');
    let mut from = 0;
    while let Some(start) = line[from..].find(name_char).map(|at| from + at) {
        let end = line[start..]
            .find(|c| !name_char(c))
            .map_or(line.len(), |at| start + at);
        from = end;
        if !sensitive(&line[start..end]) {
            continue;
        }
        let rest = line[end..].trim_start_matches(['"', '\'', ']', ' ', '\t']);
        let value = rest.trim_start_matches(['=', ':', '>', ',', '(']);
        if value.len() < rest.len() {
            return Some(line.len() - value.trim_start().len());
        }
    }
    None
}

/// Lo que se tapa de un valor asignado: el interior de las comillas si el resto de la línea es una cadena, o todo.
fn value_range(line: &str, at: usize) -> Range<usize> {
    let value = line[at..].trim_end_matches([',', ';', ')', ']', '}', ' ', '\t']);
    let quote = value
        .chars()
        .next()
        .filter(|c| matches!(c, '"' | '\'' | '`'));
    match quote {
        Some(quote) if value.len() >= 2 && value.ends_with(quote) => at + 1..at + value.len() - 1,
        _ => at..line.len(),
    }
}

/// Prefijos con los que los servicios marcan sus credenciales.
const PREFIXES: [&str; 26] = [
    "AIza",
    "ya29.",
    "ghp_",
    "gho_",
    "ghu_",
    "ghs_",
    "ghr_",
    "github_pat_",
    "glpat-",
    "sk-",
    "sk_live_",
    "sk_test_",
    "rk_live_",
    "pk_live_",
    "AKIA",
    "ASIA",
    "xoxa-",
    "xoxb-",
    "xoxp-",
    "xoxr-",
    "xoxs-",
    "eyJ",
    "npm_",
    "pypi-",
    "shpat_",
    "AGE-SECRET-KEY-",
];

fn known_prefix(word: &str) -> bool {
    PREFIXES.iter().any(|prefix| {
        word.match_indices(prefix).any(|(at, _)| {
            !word[..at]
                .chars()
                .next_back()
                .is_some_and(char::is_alphanumeric)
        })
    })
}

/// Bits por byte.
fn entropy(word: &str) -> f64 {
    let mut counts = [0_u16; 256];
    for byte in word.bytes() {
        let count = &mut counts[usize::from(byte)];
        *count = count.saturating_add(1);
    }
    let total = f64::from(u16::try_from(word.len()).unwrap_or(u16::MAX));
    counts
        .iter()
        .filter(|&&count| count > 0)
        .map(|&count| {
            let share = f64::from(count) / total;
            -share * share.log2()
        })
        .sum()
}

fn looks_random(word: &str) -> bool {
    if word.len() < 16 {
        return false;
    }
    let count = |test: fn(&u8) -> bool| word.bytes().filter(test).count();
    let letters = count(u8::is_ascii_alphabetic);
    let mixed = count(u8::is_ascii_uppercase) >= 2 && count(u8::is_ascii_lowercase) >= 2;
    (letters > 0 && count(u8::is_ascii_digit) > 0)
        || (word.len() >= 20 && mixed && entropy(word) >= 4.0)
        || (word.len() >= 32 && !word.contains(['.', '_', '-', '/']) && entropy(word) >= 3.5)
}

/// Cadenas entre comillas de la línea y si hacen de nombre (`"x": …`).
fn literals(line: &str) -> impl Iterator<Item = (Range<usize>, bool)> {
    let mut from = 0;
    std::iter::from_fn(move || {
        let open = from + line[from..].find(['"', '\'', '`'])?;
        let quote = char::from(line.as_bytes()[open]);
        let start = open + 1;
        let end = line[start..]
            .find(quote)
            .map_or(line.len(), |at| start + at);
        from = (end + 1).min(line.len());
        let name = line[from..].trim_start().starts_with([':', '=']);
        Some((start..end, name))
    })
}

/// Lo que parece una credencial, sin saber nada del archivo.
fn suspects(line: &str, ranges: &mut Vec<Range<usize>>) {
    for word in words(line).filter(|word| known_prefix(word) || looks_random(word)) {
        // `word` es un préstamo de `line`: su posición sale de las direcciones.
        let start = word.as_ptr().addr() - line.as_ptr().addr();
        ranges.push(start..start + word.len());
    }
    if let Some(value) = assigned(line)
        && !matches!(line[value..].trim(), "" | "{" | "[" | "(" | "|" | ">")
    {
        ranges.push(value_range(line, value));
    }
    let named = sensitive(line);
    for (range, name) in literals(line) {
        let text = &line[range.clone()];
        let mixed = text.len() >= MIN_WORD
            && !text.contains(' ')
            && text.bytes().any(|b| b.is_ascii_alphabetic())
            && text.bytes().any(|b| b.is_ascii_digit());
        if !name && (mixed || (named && text.len() >= MIN_NEEDLE)) {
            ranges.push(range);
        }
    }
    // Usuario y contraseña dentro de una dirección.
    for (scheme, _) in line.match_indices("://") {
        let start = scheme + 3;
        let host = line[start..]
            .find(|c: char| c == '/' || c.is_whitespace() || c == '"')
            .map_or(line.len(), |at| start + at);
        if let Some(at) = line[start..host].rfind('@') {
            ranges.push(start..start + at);
        }
    }
}

fn render(line: &str, cover: &mut Cover, needles: &[&str]) -> String {
    if line.len() > MAX_LINE {
        return MASK.to_owned();
    }
    if cover.whole {
        // La sangría se conserva para que el código se siga leyendo.
        return sanitize(&format!("{}{MASK}", &line[..indent(line)]));
    }
    let ranges = &mut cover.ranges;
    suspects(line, ranges);
    for needle in needles {
        ranges.extend(
            line.match_indices(needle)
                .map(|(at, found)| widen(line, at..at + found.len())),
        );
    }
    ranges.retain(|range| !range.is_empty());
    ranges.sort_unstable_by_key(|range| range.start);
    let mut out = String::with_capacity(line.len());
    // Hasta dónde va copiado o tapado, y si lo último fue una marca.
    let mut done = 0;
    let mut masked = false;
    for range in ranges {
        if masked && range.start <= done {
            done = done.max(range.end);
            continue;
        }
        out.push_str(&line[done..range.start]);
        out.push_str(MASK);
        done = range.end;
        masked = true;
    }
    out.push_str(&line[done..]);
    sanitize(&out)
}

#[cfg(test)]
#[path = "redact_tests.rs"]
mod tests;
