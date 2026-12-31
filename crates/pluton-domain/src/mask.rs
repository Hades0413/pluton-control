//! Tapa lo que parece una credencial. Lo comparten el fragmento de código de un secreto filtrado (adaptador de GitHub) y
//! todo texto de terceros que se envía al asistente de IA. Ante la duda tapa de más.

use std::ops::Range;

use crate::log::sanitize;

/// Siempre igual, para no revelar la longitud.
pub const MASK: &str = "••••••••";
/// En bytes. Una línea de código más larga (archivos minificados) se tapa entera.
pub const MAX_LINE: usize = 400;
/// Por debajo, buscar repeticiones taparía medio archivo.
pub const MIN_NEEDLE: usize = 4;
/// Palabras sueltas que se buscan cuando no se sabe cuál es el secreto.
pub const MIN_WORD: usize = 8;

/// Lo que hay que tapar de una línea.
#[derive(Debug, Default)]
pub struct Cover {
    pub whole: bool,
    pub ranges: Vec<Range<usize>>,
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

pub fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(is_delimiter).filter(|word| !word.is_empty())
}

/// Lo que toca una palabra la tapa entera.
#[must_use]
pub fn widen(line: &str, mut range: Range<usize>) -> Range<usize> {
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

/// `-----BEGIN …-----` o `-----END …-----` a solas: solo dicen la clase de clave.
#[must_use]
pub fn marker(trimmed: &str) -> bool {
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

#[must_use]
pub fn indent(line: &str) -> usize {
    line.len() - line.trim_start().len()
}

/// Claves privadas y valores de un nombre delator que ocupan varias líneas. Se mira el archivo desde el principio: el
/// bloque puede abrirse antes del fragmento.
pub fn cover_blocks(lines: &[&str], covers: &mut [Cover]) {
    let mut block = None;
    for (line, cover) in lines.iter().zip(covers) {
        match block {
            Some(Block::Pem) => {
                if line.contains("-----END") {
                    // Dos claves pegadas: tras el final de una empieza otra.
                    if !opens_key(line) {
                        block = None;
                    }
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
            if opens_key(line) {
                block = Some(Block::Pem);
            }
        } else if let Some(value) = assigned(line) {
            block = opens_block(line, &line[value..]);
        }
    }
}

/// Si lo último que hace la línea es empezar una clave.
fn opens_key(line: &str) -> bool {
    line.rfind("-----BEGIN") > line.rfind("-----END")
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

#[must_use]
pub fn sensitive(text: &str) -> bool {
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
pub const PREFIXES: [&str; 26] = [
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

/// Así llama Dependabot a npm en sus ramas (`dependabot/npm_and_yarn/…`): empieza como un token y no lo es.
const NPM_ECOSYSTEM: &str = "npm_and_yarn";

fn known_prefix(word: &str) -> bool {
    marks(word).next().is_some()
}

/// Dónde empieza cada marca de [`PREFIXES`].
fn marks(word: &str) -> impl Iterator<Item = usize> {
    PREFIXES.iter().flat_map(move |prefix| {
        word.match_indices(prefix)
            .map(|(at, _)| at)
            .filter(move |&at| {
                let ecosystem = word[at..].strip_prefix(NPM_ECOSYSTEM).is_some_and(|rest| {
                    !rest.starts_with(|c: char| c.is_alphanumeric() || c == '_' || c == '-')
                });
                !ecosystem
                    && !word[..at]
                        .chars()
                        .next_back()
                        .is_some_and(char::is_alphanumeric)
            })
    })
}

/// Más corta, una palabra con ese prefijo suele ser otra cosa (`sk-SK`, un nombre de rama).
const MIN_CREDENTIAL: usize = 20;

/// Una credencial inconfundible: con la marca de su servicio o la cabecera de una clave privada. Para avisar antes de
/// un commit, donde un falso positivo cansa; para tapar se usa todo lo demás de este módulo.
#[must_use]
pub fn known_credential(line: &str) -> bool {
    (line.contains("-----BEGIN") && line.contains("PRIVATE KEY"))
        || words(line).any(|word| {
            word.len() >= MIN_CREDENTIAL && marks(word).any(|at| written_out(&word[at..]))
        })
}

/// Desde la marca, seguido y con las letras de una credencial: en un binario la marca sale por azar, pero no el resto.
fn written_out(text: &str) -> bool {
    let end = text
        .bytes()
        .position(|byte| !(byte.is_ascii_alphanumeric() || b"_-.+/=~%".contains(&byte)))
        .unwrap_or(text.len());
    end >= MIN_CREDENTIAL && text.as_bytes()[..end].iter().any(u8::is_ascii_digit)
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

#[must_use]
pub fn looks_random(word: &str) -> bool {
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
pub fn literals(line: &str) -> impl Iterator<Item = (Range<usize>, bool)> {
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

/// Lo que va suelto detrás de una opción: `--password x`, `--token x` y la contraseña de `-u usuario:x`. Una variable
/// (`$TOKEN`, `${{ … }}`) no es un valor.
fn option_values(line: &str, ranges: &mut Vec<Range<usize>>) {
    let start = |word: &str| word.as_ptr().addr() - line.as_ptr().addr();
    let mut words = line.split_whitespace().peekable();
    while let Some(option) = words.next() {
        let Some(&value) = words.peek() else { break };
        if !option.starts_with('-') || value.starts_with(['-', '$']) {
            continue;
        }
        let at = start(value);
        if matches!(option, "-u" | "--user") {
            if let Some((user, _)) = value.split_once(':') {
                ranges.push(at + user.len() + 1..at + value.len());
            }
        } else if option.starts_with("--") && !option.contains('=') && sensitive(option) {
            ranges.push(at..at + value.len());
        }
    }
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
    option_values(line, ranges);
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

#[must_use]
pub fn render(line: &str, cover: &mut Cover, needles: &[&str]) -> String {
    if line.len() > MAX_LINE {
        return MASK.to_owned();
    }
    render_line(line, cover, needles)
}

/// Como [`render`] sin tope de longitud: la prosa de una descripción va en líneas largas.
fn render_line(line: &str, cover: &mut Cover, needles: &[&str]) -> String {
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

/// Un texto libre de terceros (título, descripción, registro) sin credenciales, correos ni secuencias de terminal.
#[must_use]
pub fn free_text(text: &str) -> String {
    let clean = sanitize(text);
    let lines: Vec<&str> = clean.split('\n').collect();
    let mut covers: Vec<Cover> = lines.iter().map(|_| Cover::default()).collect();
    cover_blocks(&lines, &mut covers);
    let masked: Vec<String> = lines
        .iter()
        .zip(&mut covers)
        .map(|(line, cover)| emails(&render_line(line, cover, &[])))
        .collect();
    masked.join("\n")
}

/// El mensaje de un commit: como [`free_text`], pero sin tomar por credenciales lo que escribe el propio git: las firmas
/// (`Co-authored-by:` lleva `auth`) y la rama de «Merge pull request #1 from persona/rama».
#[must_use]
pub fn commit_message(text: &str) -> String {
    let clean = sanitize(text);
    free_text(&clean)
        .split('\n')
        .zip(clean.split('\n'))
        .map(|(masked, line)| {
            written_by_git(line)
                .filter(|_| masked.contains(MASK) && !known_credential(line))
                .unwrap_or_else(|| masked.to_owned())
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Si un texto lleva algo que se taparía por ser una credencial; los correos no cuentan.
#[must_use]
pub fn has_credentials(text: &str) -> bool {
    let shown = commit_message(text);
    shown
        .split('\n')
        .zip(sanitize(text).split('\n'))
        .any(|(shown, line)| shown != emails(line) && written_by_git(line).is_none())
        || known_credential(text)
}

/// Una línea con la forma exacta de las que añade git, ya sin correos.
fn written_by_git(line: &str) -> Option<String> {
    if let Some(rest) = line.strip_prefix("Merge pull request #") {
        let (number, branch) = rest.split_once(" from ")?;
        let plain = number.bytes().all(|b| b.is_ascii_digit()) && !branch.contains([' ', '=', ':']);
        return plain.then(|| format!("Merge pull request #{number} from {}", path(branch)));
    }
    let (name, who) = line.split_once(": ")?;
    let person = who.strip_suffix('>')?.split_once(" <")?.0;
    let trailer = name.len() <= 32
        && name.to_ascii_lowercase().ends_with("-by")
        && name.bytes().all(|b| b.is_ascii_alphabetic() || b == b'-');
    // Un nombre de persona: palabras cortas, no una clave metida ahí.
    let named = person.split(' ').all(|word| word.len() < 20);
    // Entre los ángulos puede venir cualquier cosa, no solo un correo.
    let plain = named && !person.contains(['=', ':', '<']);
    (trailer && plain).then(|| format!("{name}: {} <{MASK}>", emails(person)))
}

/// Una ruta, rama o nombre: se mira tramo a tramo y solo se tapa lo que tiene prefijo de credencial o es una cadena
/// larga sin separadores; un nombre como `release-2026-12-28` se queda.
#[must_use]
pub fn path(path: &str) -> String {
    let segments: Vec<String> = sanitize(path)
        .replace(['\n', '\t'], " ")
        .split('/')
        .map(|segment| {
            let opaque = segment.len() >= 32 && !segment.contains(['.', '_', '-', ' ']);
            if known_prefix(segment) || (opaque && looks_random(segment)) {
                MASK.to_owned()
            } else {
                emails(segment)
            }
        })
        .collect();
    segments.join("/")
}

/// Tapa lo que tenga forma de dirección de correo.
fn emails(line: &str) -> String {
    let local = |c: char| c.is_alphanumeric() || matches!(c, '.' | '_' | '%' | '+' | '-');
    let domain = |c: char| c.is_alphanumeric() || matches!(c, '.' | '-');
    let mut out = String::with_capacity(line.len());
    let mut done = 0;
    for (at, _) in line.match_indices('@') {
        if at < done {
            continue;
        }
        let start = line[done..at]
            .char_indices()
            .rev()
            .take_while(|&(_, c)| local(c))
            .last()
            .map(|(offset, _)| done + offset);
        let end = line[at + 1..]
            .find(|c| !domain(c))
            .map_or(line.len(), |offset| at + 1 + offset);
        let host = line[at + 1..end].trim_end_matches(['.', '-']);
        // Con un último tramo de letras: `paquete@1.2.3` no es un correo.
        let is_email = host.rsplit_once('.').is_some_and(|(name, tld)| {
            !name.is_empty() && tld.chars().count() >= 2 && tld.chars().all(char::is_alphabetic)
        });
        if let Some(start) = start.filter(|_| is_email) {
            out.push_str(&line[done..start]);
            out.push_str(MASK);
            done = at + 1 + host.len();
        }
    }
    out.push_str(&line[done..]);
    out
}

/// Si un nombre de repositorio suelto se reconoce como tal. Los cortos y comunes (`api`, `web`, `docs`) no se tapan:
/// taparían medio texto.
fn is_distinctive(name: &str) -> bool {
    name.len() >= 8
        || name
            .bytes()
            .any(|byte| b"-_.".contains(&byte) || byte.is_ascii_digit())
}

/// Lo que no se puede nombrar dentro de un texto de terceros.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Unnamed {
    /// En minúsculas, los más largos primero.
    hidden: Vec<String>,
    /// Lo que sí se nombra: no se tapa lo que caiga dentro de ello.
    keep: Vec<String>,
}

impl Unnamed {
    /// `named` y `unnamed` son repositorios como `(propietario, nombre)`; `owners`, propietarios que no se nombran.
    #[must_use]
    pub fn new<'a>(
        named: impl IntoIterator<Item = (&'a str, &'a str)>,
        unnamed: impl IntoIterator<Item = (&'a str, &'a str)>,
        owners: impl IntoIterator<Item = &'a str>,
    ) -> Self {
        let mut keep = Vec::new();
        let mut shared = Vec::new();
        for (owner, name) in named {
            let (owner, name) = (owner.to_ascii_lowercase(), name.to_ascii_lowercase());
            keep.push(format!("{owner}/{name}"));
            keep.push(name.clone());
            shared.push(owner);
            shared.push(name);
        }
        let mut hidden: Vec<String> = owners.into_iter().map(str::to_ascii_lowercase).collect();
        for (owner, name) in unnamed {
            let name = name.to_ascii_lowercase();
            hidden.push(format!("{}/{name}", owner.to_ascii_lowercase()));
            // El nombre suelto, salvo que sea también el de algo que sí se nombra.
            if is_distinctive(&name) && !shared.contains(&name) {
                hidden.push(name);
            }
        }
        hidden.retain(|name| !name.is_empty());
        hidden.sort_by(|a, b| b.len().cmp(&a.len()).then_with(|| a.cmp(b)));
        hidden.dedup();
        // Los demás no protegen nada: no hace falta buscarlos en cada texto.
        keep.retain(|keep| {
            hidden
                .iter()
                .any(|name| keep.len() > name.len() && keep.contains(name.as_str()))
        });
        keep.sort();
        keep.dedup();
        Self { hidden, keep }
    }

    /// Si hay que rehacer lo preparado: ha cambiado qué se oculta.
    #[must_use]
    pub fn same_hidden(&self, other: &Self) -> bool {
        self.hidden == other.hidden
    }

    /// Tapa los nombres sin distinguir mayúsculas. Solo palabras enteras: letras, cifras y `-` forman palabra; `_`, `*`,
    /// `#`, `/`, `.` y lo demás la cortan. En un nombre distintivo también corta `-`: `fix-mi-repo` lo nombra.
    ///
    /// El texto se recorre una vez por nombre, sin rehacerlo en cada aparición: un registro puede ocupar un mega.
    pub fn scrub(&self, text: &mut String) {
        // Las posiciones valen en ambas: minusculizar ASCII no cambia longitudes.
        let lower = text.to_ascii_lowercase();
        let mut found: Vec<Range<usize>> = Vec::new();
        let mut kept = None;
        for name in &self.hidden {
            let loose = is_distinctive(name);
            let mut from = 0;
            while let Some(at) = lower[from..].find(name.as_str()).map(|at| from + at) {
                let end = at + name.len();
                if bounded(&lower, at..end, loose)
                    && !kept
                        .get_or_insert_with(|| self.kept(&lower))
                        .covers(at..end)
                {
                    found.push(at..end);
                    from = end;
                } else {
                    // El primer carácter puede ocupar más de un byte.
                    from = at + lower[at..].chars().next().map_or(1, char::len_utf8);
                }
            }
        }
        if found.is_empty() {
            return;
        }
        // A igual comienzo, el más largo; lo que se solapa queda bajo la misma marca.
        found.sort_by(|a, b| a.start.cmp(&b.start).then(b.end.cmp(&a.end)));
        let mut out = String::with_capacity(text.len());
        let mut done = 0;
        for range in found {
            if range.start >= done {
                out.push_str(&text[done..range.start]);
                out.push_str(MASK);
            }
            done = done.max(range.end);
        }
        out.push_str(&text[done..]);
        *text = out;
    }

    fn kept(&self, lower: &str) -> Kept {
        let mut ranges: Vec<Range<usize>> = self
            .keep
            .iter()
            .flat_map(|keep| {
                lower
                    .match_indices(keep.as_str())
                    .map(|(at, found)| at..at + found.len())
            })
            .filter(|range| bounded(lower, range.clone(), false))
            .collect();
        ranges.sort_by_key(|range| range.start);
        let mut furthest = 0;
        for range in &mut ranges {
            furthest = furthest.max(range.end);
            range.end = furthest;
        }
        Kept(ranges)
    }
}

/// Si lo encontrado no es un trozo de una palabra mayor.
fn bounded(text: &str, range: Range<usize>, loose: bool) -> bool {
    let word = |c: char| c.is_ascii_alphanumeric() || (c == '-' && !loose);
    !text[..range.start].ends_with(word) && !text[range.end..].starts_with(word)
}

/// Dónde se nombra algo permitido: por orden de comienzo, cada tramo con el final más lejano hasta ahí.
struct Kept(Vec<Range<usize>>);

impl Kept {
    /// Si `range` cae dentro de un nombre permitido más largo.
    fn covers(&self, range: Range<usize>) -> bool {
        let until = |before: usize| {
            let count = self.0.partition_point(|kept| kept.start < before);
            count.checked_sub(1).map_or(0, |last| self.0[last].end)
        };
        until(range.start) >= range.end || until(range.start + 1) > range.end
    }
}

#[cfg(test)]
mod tests {
    use super::{MASK, Unnamed, commit_message, free_text, path};

    /// Se construye: el repositorio no lleva cadenas con forma de credencial.
    fn fake(prefix: &str) -> String {
        format!("{prefix}{}", "a1B2".repeat(8))
    }

    #[test]
    fn free_text_hides_credentials_emails_and_keys() {
        let token = fake("ghp_");
        let key = fake("sk-ant-");
        let pem = format!(
            "-----BEGIN {k}-----\nabcdEFGH\n-----END {k}-----",
            k = "PRIVATE KEY"
        );
        let text = format!(
            "usa {token} y {key}\nescribe a someone@example.test.\npassword = hunter22\n{pem}"
        );

        let masked = free_text(&text);

        for hidden in [
            token.as_str(),
            key.as_str(),
            "someone",
            "hunter22",
            "abcdEFGH",
        ] {
            assert!(!masked.contains(hidden), "{hidden}: {masked}");
        }
        assert!(masked.contains(MASK));
    }

    #[test]
    fn a_commit_message_keeps_what_git_wrote() {
        let token = fake("ghp_");
        let text = format!(
            "Merge pull request #38 from Persona0413/develop\n\n\
             Co-Authored-By: Ada Ejemplo 5.6 <ada@example.org>\n\
             Signed-off-by: Persona0413 <1+persona@example.org>\n\
             Merge pull request #1 from x/{token}\n\
             Signed-off-by: {token} <a@example.org>\n\
             Approved-by: A <password=hunter22>\n\
             Signed-off-by: password=hunter22 <a@example.org>\n\
             auth: hunter22"
        );

        let shown = commit_message(&text);

        assert_eq!(
            shown,
            format!(
                "Merge pull request #38 from Persona0413/develop\n\n\
                 Co-Authored-By: Ada Ejemplo 5.6 <{MASK}>\n\
                 Signed-off-by: Persona0413 <{MASK}>\n\
                 Merge pull request #1 from {MASK}\n\
                 Signed-off-by: {MASK} <{MASK}>\n\
                 Approved-by: A <{MASK}>\n\
                 Signed-off-by: password={MASK}\n\
                 auth: {MASK}"
            )
        );
    }

    #[test]
    fn long_prose_and_versions_survive() {
        let prose =
            "This update fixes a problem in the parser and lodash@4.17.21 is fine. ".repeat(10);

        assert_eq!(free_text(&prose), prose);
    }

    #[test]
    fn a_path_is_read_segment_by_segment() {
        assert_eq!(
            path("src/config/settings2.json"),
            "src/config/settings2.json"
        );
        assert_eq!(path(&format!("a/{}", fake("ghp_"))), format!("a/{MASK}"));
        assert_eq!(path("org/release-2026-12-28"), "org/release-2026-12-28");
        let branch = "dependabot/npm_and_yarn/vite-8.4.6";
        assert_eq!(path(branch), branch);
        for token in [fake("npm_"), format!("npm_and_yarn{}", "a1".repeat(12))] {
            assert_eq!(path(&format!("a/{token}")), format!("a/{MASK}"));
        }
        assert_eq!(
            path(&format!("a/{}", "a1B2".repeat(10))),
            format!("a/{MASK}")
        );
    }

    #[test]
    fn names_are_cut_at_anything_but_letters_digits_and_dashes() {
        let unnamed = Unnamed::new(
            [("me", "web-app.docs"), ("me", "api")],
            [("o", "n"), ("other", "web-app"), ("other", "api")],
            ["acme"],
        );
        let scrub = |text: &str| {
            let mut text = text.to_owned();
            unnamed.scrub(&mut text);
            text
        };

        for (text, expected) in [
            (
                "_o/n_ o/n#3 *O/N* o/n.",
                "_••••••••_ ••••••••#3 *••••••••* ••••••••.",
            ),
            ("acme_x (acme) ñacme", "••••••••_x (••••••••) ñ••••••••"),
            // El nombre suelto, si es distintivo; los cortos, no.
            ("see web-app and n and api", "see •••••••• and n and api"),
            // Y nunca el de lo que sí se nombra.
            (
                "me/web-app.docs, web-app.docs",
                "me/web-app.docs, web-app.docs",
            ),
            ("o/n-extra so/n", "o/n-extra so/n"),
            // Un nombre distintivo se reconoce también dentro de una rama.
            (
                "fix/web-app-timeout fix-web-app webweb-app",
                "fix/••••••••-timeout fix-•••••••• webweb-app",
            ),
            ("other/web-app and OTHER/API", "•••••••• and ••••••••"),
        ] {
            assert_eq!(scrub(text), expected, "{text}");
        }
    }
    #[test]
    fn a_whole_log_is_scrubbed_in_linear_time() {
        let named: Vec<String> = (0..100).map(|n| format!("acme-tool-{n}")).collect();
        let unnamed = Unnamed::new(named.iter().map(|name| ("me", name.as_str())), [], ["acme"]);
        let line = "npm info fetch @acme/package from acme-tool-7\n";
        let mut text = line.repeat(1024 * 1024 / line.len());
        let started = std::time::Instant::now();

        unnamed.scrub(&mut text);

        // Con el recorrido cuadrático eran minutos; el margen es para equipos lentos y sin optimizar.
        assert!(started.elapsed() < std::time::Duration::from_secs(20));
        assert!(!text.contains("@acme/") && text.contains("acme-tool-7"));
    }

    #[test]
    fn a_mark_among_binary_noise_is_not_a_credential() {
        let noise = format!("\u{fffd}eyJ\u{fffd}{}9", "\u{fffd}x\u{1}".repeat(20));
        assert!(!super::known_credential(&noise));
        assert!(!super::known_credential("AKIA\u{fffd}a1B2a1B2a1B2a1B2a1B2"));
        assert!(super::known_credential(&format!(
            "\u{fffd}ghp_{}",
            "a1B2".repeat(9)
        )));
    }
}
