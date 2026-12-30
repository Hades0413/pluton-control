//! Las diferencias de un archivo a partir del `patch` de GitHub, ya tapadas. **Falla cerrado**: de un archivo de
//! secretos no sale nada, y ante la duda se tapa la línea entera.
//!
//! La versión anterior y la nueva se miran por separado, para que un bloque abierto en una (una clave, una cadena) no
//! confunda a la otra; y dos veces: cada trozo con la línea de contexto de su cabecera delante, y todos seguidos. Lo
//! tapado es la suma. Un trozo puede empezar dentro de un bloque que no se ve: por eso también se tapa lo que parece el
//! cuerpo de una clave y lo que precede a un `END` suelto.
//!
//! Son reglas aproximadas: una contraseña corta, sin un nombre que la delate, puede quedar a la vista.

use pluton_domain::diff::{Diff, DiffHunk, DiffLine, DiffLineKind, MAX_FILE_LINES, NoDiff};
use pluton_domain::log::sanitize;
use pluton_domain::mask::{self, Cover, MIN_WORD, cover_blocks, literals, render, words};

use super::redact;

/// Un `patch` más grande no se analiza.
const MAX_PATCH: usize = 256 * 1024;
/// Más textos que buscar en el resto del archivo no es un cambio que se pueda revisar con seguridad.
const MAX_NEEDLES: usize = 200;
/// Desde este largo, una línea en el alfabeto de base64 se toma por el cuerpo de una clave.
const KEY_BODY: usize = 40;

/// Lo que hace falta saber de un archivo cambiado. Sin `Debug`: lleva el texto sin tapar.
pub(crate) struct Changed<'a> {
    pub(crate) path: &'a str,
    pub(crate) previous_path: Option<&'a str>,
    pub(crate) changes: u32,
    pub(crate) patch: Option<&'a str>,
}

/// Lo que se añade al nombre de una copia o una plantilla sin cambiar lo que lleva dentro.
const COPIES: [&str; 16] = [
    "~",
    ".bak",
    ".old",
    ".backup",
    ".orig",
    ".save",
    ".local",
    ".example",
    ".sample",
    ".enc",
    ".erb",
    ".j2",
    ".tmpl",
    ".tpl",
    ".template",
    ".dist",
];

/// Carpetas que solo guardan credenciales.
const SECRET_FOLDERS: [&str; 9] = [
    "secrets",
    ".secrets",
    "credentials",
    ".aws",
    ".kube",
    ".ssh",
    ".gnupg",
    ".docker",
    ".env",
];

/// Además de los que no se enseñan en ningún sitio, los que aquí enseñarían el archivo entero.
pub(crate) fn secret_file(path: &str) -> bool {
    let lower = path.trim().to_ascii_lowercase();
    let mut plain = lower.as_str();
    while let Some(shorter) = COPIES.iter().find_map(|copy| plain.strip_suffix(copy)) {
        plain = shorter;
    }
    let (folders, name) = plain.rsplit_once('/').unwrap_or(("", plain));
    let (stem, extension) = name.rsplit_once('.').unwrap_or((name, ""));
    let data = matches!(
        extension,
        "json" | "yaml" | "yml" | "toml" | "xml" | "txt" | "conf" | "cfg" | "csv" | ""
    );
    let telling = ["secret", "credential", "password", "passwd"]
        .iter()
        .any(|word| stem.contains(word));
    let code = matches!(
        extension,
        "ts" | "tsx"
            | "js"
            | "mjs"
            | "cjs"
            | "jsx"
            | "rs"
            | "py"
            | "go"
            | "rb"
            | "java"
            | "kt"
            | "cs"
            | "php"
            | "md"
    );
    redact::secrets_file(path)
        || redact::secrets_file(plain)
        || matches!(
            name,
            ".git-credentials"
                | ".dockercfg"
                | ".dockerconfigjson"
                | "kubeconfig"
                | "htpasswd"
                | ".my.cnf"
                | ".s3cfg"
                | ".boto"
                | ".vault_pass"
                | "vault_pass"
                | "auth.json"
                | "token"
                | "token.txt"
                | "tokens.txt"
                | "pass.txt"
        )
        || matches!(extension, "jks" | "keystore" | "p8" | "kdbx")
        || name.contains(".tfvars")
        || name.contains(".tfstate")
        || (name.starts_with("env.") && !code)
        || (data && telling)
        || folders
            .split('/')
            .any(|folder| SECRET_FOLDERS.contains(&folder))
}

fn binary_name(path: &str) -> bool {
    path.rsplit_once('.').is_some_and(|(_, extension)| {
        [
            "png", "jpg", "jpeg", "gif", "webp", "ico", "bmp", "pdf", "zip", "gz", "tar", "7z",
            "exe", "dll", "so", "bin", "woff", "woff2", "ttf", "otf", "mp3", "mp4", "webm", "deb",
            "jar", "class", "wasm",
        ]
        .contains(&extension.to_ascii_lowercase().as_str())
    })
}

pub(crate) fn diff(file: &Changed<'_>) -> Diff {
    if secret_file(file.path) || file.previous_path.is_some_and(secret_file) {
        return Diff::Withheld(NoDiff::SecretsFile);
    }
    let Some(patch) = file.patch.filter(|patch| !patch.is_empty()) else {
        return Diff::Withheld(if binary_name(file.path) {
            NoDiff::Binary
        } else if file.changes > 0 {
            NoDiff::TooLarge
        } else {
            NoDiff::NotSent
        });
    };
    if patch.len() > MAX_PATCH {
        return Diff::Withheld(NoDiff::TooLarge);
    }
    if patch.contains('\0') {
        return Diff::Withheld(NoDiff::Binary);
    }
    match parse(patch) {
        Some(hunks) => masked(&hunks),
        None => Diff::Withheld(NoDiff::NotSent),
    }
}

struct Hunk {
    /// `@@ -a,b +c,d @@`, rehecha con sus números.
    range: String,
    /// La línea que git pone detrás como contexto.
    context: String,
    old: u32,
    new: u32,
    /// Sin el signo y ya sin controles.
    lines: Vec<(DiffLineKind, String)>,
}

/// `a` o `a,b`: el primer número y el texto, solo con cifras.
fn numbers(text: &str) -> Option<u32> {
    let mut parts = text.split(',');
    let first = parts.next()?;
    let digits = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
    let rest = parts.next();
    (digits(first) && rest.is_none_or(digits) && parts.next().is_none())
        .then(|| first.parse().ok())
        .flatten()
}

fn hunk_header(line: &str) -> Option<Hunk> {
    let rest = line.strip_prefix("@@ -")?;
    let (ranges, context) = rest.split_once(" @@")?;
    let (old, new) = ranges.split_once(" +")?;
    Some(Hunk {
        range: format!("@@ -{old} +{new} @@"),
        old: numbers(old)?,
        new: numbers(new)?,
        context: sanitize(context.trim()),
        lines: Vec::new(),
    })
}

/// `None` si algo no es un `patch` unificado.
fn parse(patch: &str) -> Option<Vec<Hunk>> {
    let mut hunks: Vec<Hunk> = Vec::new();
    let patch = patch.strip_suffix('\n').unwrap_or(patch);
    for line in patch.split('\n') {
        let line = line.strip_suffix('\r').unwrap_or(line);
        if line.starts_with('@') {
            hunks.push(hunk_header(line)?);
            continue;
        }
        let hunk = hunks.last_mut()?;
        let (kind, text) = match line.as_bytes().first() {
            Some(b'+') => (DiffLineKind::Added, &line[1..]),
            Some(b'-') => (DiffLineKind::Removed, &line[1..]),
            Some(b' ') => (DiffLineKind::Context, &line[1..]),
            None => (DiffLineKind::Context, ""),
            // «\ No newline at end of file».
            Some(b'\\') => continue,
            Some(_) => return None,
        };
        hunk.lines.push((kind, sanitize(text)));
    }
    Some(hunks)
}

/// La línea como cuerpo en base64, sin comillas, comas ni marcas de comentario.
fn base64_body(line: &str) -> Option<&str> {
    let mut text = line.trim();
    for marker in ["//", "#", "*"] {
        text = text.strip_prefix(marker).unwrap_or(text).trim_start();
    }
    let quoted = |c: char| matches!(c, '"' | '\'' | '`' | ',' | ';' | '\\' | ' ' | '\t');
    let mut text = text.trim_matches(quoted);
    while let Some(rest) = text.strip_suffix("\\n") {
        text = rest.trim_end_matches(quoted);
    }
    let alphabet = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'=');
    (!text.is_empty() && text.bytes().all(alphabet)).then_some(text)
}

/// El posible cuerpo de una clave y lo que lleva delante: un prefijo cualquiera de comentario o de cita.
fn body_of(line: &str) -> Option<(&str, &str)> {
    if let Some(body) = base64_body(line) {
        return Some(("", body));
    }
    let line = line.trim();
    let (before, last) = line.rsplit_once([' ', '\t'])?;
    base64_body(last).map(|body| (before.trim(), body))
}

/// El cuerpo de una clave cuyo principio no se ve: las líneas largas y las que las tocan con el mismo prefijo.
fn cover_key_bodies(lines: &[&str], covered: &mut [bool]) {
    let bodies: Vec<Option<(&str, &str)>> = lines.iter().map(|line| body_of(line)).collect();
    let long = |body: &str| {
        body.len() >= KEY_BODY
            && body.bytes().any(|b| b.is_ascii_uppercase())
            && body.bytes().any(|b| b.is_ascii_lowercase())
    };
    let follows = |at: usize, near: usize| {
        let (Some((prefix, body)), Some((other, _))) = (bodies[at], bodies[near]) else {
            return false;
        };
        prefix == other && (body.len() >= 4 || body.ends_with('='))
    };
    let mut found: Vec<bool> = bodies
        .iter()
        .map(|body| body.is_some_and(|(_, body)| long(body)))
        .collect();
    for at in 1..found.len() {
        found[at] |= found[at - 1] && follows(at, at - 1);
    }
    for at in (0..found.len().saturating_sub(1)).rev() {
        found[at] |= found[at + 1] && follows(at, at + 1);
    }
    for (covered, found) in covered.iter_mut().zip(found) {
        *covered |= found;
    }
}

/// Todo lo anterior a un `END` sin su `BEGIN` es el final de una clave.
fn cover_orphan_ends(lines: &[&str], covered: &mut [bool]) {
    let mut open = false;
    let mut done = 0;
    for (at, line) in lines.iter().enumerate() {
        open |= line.contains("-----BEGIN");
        if line.contains("-----END") {
            if !open {
                covered[done..at].fill(true);
                done = at;
            }
            open = false;
        }
    }
}

/// Cómo se cierra lo que una línea con un nombre delator deja abierto y [`cover_blocks`] no reconoce: una cadena con
/// prefijo (`r#"`, `f"""`, `@"`), un *heredoc* o una continuación con `\`.
enum Open {
    Until(String),
    Heredoc(String),
    Backslash,
}

fn opens(line: &str) -> Option<Open> {
    if !mask::sensitive(line) {
        return None;
    }
    for quote in ["\"\"\"", "'''", "`"] {
        if line.matches(quote).count() % 2 == 1 {
            return Some(Open::Until(quote.to_owned()));
        }
    }
    for (start, end) in [("r#\"", "\"#"), ("@\"", "\"")] {
        if let Some((_, rest)) = line.split_once(start)
            && !rest.contains(end)
        {
            return Some(Open::Until(end.to_owned()));
        }
    }
    if let Some((_, rest)) = line.split_once("<<") {
        let word: String = rest
            .trim_start_matches(['-', '~', '"', '\'', ' '])
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
            .collect();
        // En minúsculas solo si cierra la línea y va pegado: `a << b` es una cuenta.
        let glued = !rest.starts_with(' ') && line.trim_end().ends_with(['\'', '"'])
            || !rest.starts_with(' ') && line.trim_end().ends_with(word.as_str());
        if word.starts_with(|c: char| c.is_ascii_uppercase())
            || (glued && word.starts_with(|c: char| c.is_ascii_lowercase()))
        {
            return Some(Open::Heredoc(word));
        }
    }
    line.trim_end().ends_with('\\').then_some(Open::Backslash)
}

fn cover_open_values(lines: &[&str], covered: &mut [bool]) {
    let mut open = None;
    for (line, covered) in lines.iter().zip(covered) {
        match &open {
            None => open = opens(line),
            Some(found) => {
                *covered = true;
                let closed = match found {
                    Open::Until(end) => line.contains(end.as_str()),
                    Open::Heredoc(word) => line.trim() == word,
                    Open::Backslash => !line.trim_end().ends_with('\\'),
                };
                if closed {
                    open = None;
                }
            }
        }
    }
}

/// Hasta dónde se busca el cierre de una lista de valores o el resto de un elemento.
const NEAR: usize = 40;

/// Nombres que casi nunca son otra cosa que una contraseña.
fn is_password(text: &str) -> bool {
    let text = text.to_lowercase();
    ["pass", "pwd", "secret", "credential", "contrase"]
        .iter()
        .any(|word| text.contains(word))
}

fn unquoted(text: &str) -> &str {
    text.trim_matches(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '`' | ',' | ';'))
}

/// La siguiente línea con algo.
fn next_line(lines: &[&str], at: usize) -> Option<usize> {
    (at + 1..lines.len()).find(|&next| !lines[next].trim().is_empty())
}

/// El valor va en las líneas de debajo: `password = (`, `"passwords": [`, `password =` o `- --password`.
fn cover_values_below(lines: &[&str], covered: &mut [bool]) {
    for (at, line) in lines.iter().enumerate() {
        if !mask::sensitive(line) {
            continue;
        }
        let text = line.trim_end();
        let assigned = |rest: &str| rest.trim_end().ends_with(['=', ':', '>']);
        let close = match text.chars().next_back() {
            Some('(') if assigned(&text[..text.len() - 1]) => Some(')'),
            Some('[') if assigned(&text[..text.len() - 1]) => Some(']'),
            Some('{') if assigned(&text[..text.len() - 1]) && is_password(text) => Some('}'),
            _ => None,
        };
        if let Some(close) = close {
            for next in at + 1..lines.len().min(at + 1 + NEAR) {
                if lines[next].trim_start().starts_with(close) {
                    break;
                }
                covered[next] = true;
            }
            continue;
        }
        let option = unquoted(line.trim().trim_start_matches("- "));
        let alone = option.starts_with('-') && !option.contains([' ', '=']);
        if (alone || text.ends_with(['=', '+']))
            && let Some(next) = next_line(lines, at)
        {
            covered[next] = true;
        }
    }
}

/// `value` y el nombre delator en otra línea del mismo elemento, antes o después.
fn cover_paired_values(lines: &[&str], covered: &mut [bool]) {
    let entry = |line: &str| -> Option<(String, String)> {
        let text = line.trim().trim_start_matches("- ").trim_start_matches('{');
        let (key, value) = text.split_once([':', '='])?;
        Some((
            unquoted(key).to_ascii_lowercase(),
            unquoted(value).to_owned(),
        ))
    };
    let starts = |line: &str| line.trim_start().starts_with(['-', '{', '[']);
    let ends = |line: &str| line.trim_start().starts_with(['}', ']']);
    let value_of = |line: &str| {
        entry(line).is_some_and(|(key, _)| matches!(key.as_str(), "value" | "default" | "content"))
    };
    for (at, line) in lines.iter().enumerate() {
        let named = entry(line).is_some_and(|(key, value)| {
            matches!(key.as_str(), "name" | "key" | "id" | "variable") && mask::sensitive(&value)
        });
        if !named {
            continue;
        }
        for next in at + 1..lines.len().min(at + 1 + NEAR) {
            if starts(lines[next]) || ends(lines[next]) {
                break;
            }
            covered[next] |= value_of(lines[next]);
        }
        if starts(line) {
            continue;
        }
        for before in (at.saturating_sub(NEAR)..at).rev() {
            if ends(lines[before]) {
                break;
            }
            covered[before] |= value_of(lines[before]);
            if starts(lines[before]) {
                break;
            }
        }
    }
}

/// Órdenes en las que `-p` lleva una contraseña y no un puerto ni una carpeta.
const PASSWORD_COMMANDS: [&str; 6] = ["login", "sshpass", "mysql", "mariadb", "mongo", "ldap"];

/// Una contraseña separada de su nombre solo por un espacio, o dentro de una opción de una orden.
fn loose_password(line: &str) -> bool {
    let words: Vec<&str> = line.split_whitespace().map(unquoted).collect();
    let mut rest = words.as_slice();
    let declared = matches!(
        rest.first()
            .map(|word| word.to_ascii_lowercase())
            .as_deref(),
        Some("env" | "arg" | "export" | "set" | "setenv")
    );
    if declared {
        rest = &rest[1..];
    }
    let name = |word: &str| {
        word.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
    };
    if let [first, value, ..] = rest
        && name(first)
        && !value.is_empty()
        && ((declared && mask::sensitive(first)) || (rest.len() == 2 && is_password(first)))
    {
        return true;
    }
    // `.netrc` en cualquier archivo: `machine … login … password …`.
    if matches!(words.first(), Some(&("machine" | "login")))
        && words.iter().any(|word| is_password(word))
    {
        return true;
    }
    let command = PASSWORD_COMMANDS.iter().any(|each| line.contains(each));
    words.iter().enumerate().any(|(at, word)| {
        let user = word
            .strip_prefix("--user=")
            .or_else(|| word.strip_prefix("-u").filter(|_| !word.starts_with("--")));
        let port = |text: &str| text.bytes().all(|b| b.is_ascii_digit());
        user.is_some_and(|user| {
            user.split_once(':')
                .is_some_and(|(_, pass)| !pass.is_empty() && !port(pass))
        }) || (command
            && word
                .strip_prefix("-p")
                .is_some_and(|glued| !glued.is_empty() || at + 1 < words.len()))
    })
}

/// Qué líneas de una secuencia hay que tapar enteras.
fn covered(lines: &[&str]) -> Vec<bool> {
    let mut covers: Vec<Cover> = lines.iter().map(|_| Cover::default()).collect();
    cover_blocks(lines, &mut covers);
    redact::cover_named_values(lines, &mut covers);
    let mut covered: Vec<bool> = covers.iter().map(|cover| cover.whole).collect();
    cover_key_bodies(lines, &mut covered);
    cover_orphan_ends(lines, &mut covered);
    cover_open_values(lines, &mut covered);
    cover_values_below(lines, &mut covered);
    cover_paired_values(lines, &mut covered);
    for (covered, line) in covered.iter_mut().zip(lines) {
        *covered |= loose_password(line);
    }
    covered
}

/// Las líneas tapadas enteras de cada trozo y, aparte, las cabeceras de contexto que también.
fn whole_lines(hunks: &[Hunk]) -> (Vec<bool>, Vec<bool>) {
    let all: Vec<(DiffLineKind, &str)> = hunks
        .iter()
        .flat_map(|hunk| hunk.lines.iter().map(|(kind, text)| (*kind, text.as_str())))
        .collect();
    let mut whole = vec![false; all.len()];
    let mut contexts = vec![false; hunks.len()];
    // La versión anterior no tiene lo añadido; la nueva, lo quitado.
    for absent in [DiffLineKind::Added, DiffLineKind::Removed] {
        let side = |from: usize, lines: &[(DiffLineKind, &str)]| -> Vec<usize> {
            (from..from + lines.len())
                .filter(|&at| all[at].0 != absent)
                .collect()
        };
        let every = side(0, &all);
        let texts: Vec<&str> = every.iter().map(|&at| all[at].1).collect();
        for (&at, found) in every.iter().zip(covered(&texts)) {
            whole[at] |= found;
        }
        let mut from = 0;
        for (number, hunk) in hunks.iter().enumerate() {
            let here = side(from, &all[from..from + hunk.lines.len()]);
            from += hunk.lines.len();
            let texts: Vec<&str> = std::iter::once(hunk.context.as_str())
                .chain(here.iter().map(|&at| all[at].1))
                .collect();
            let found = covered(&texts);
            contexts[number] |= found[0];
            for (&at, found) in here.iter().zip(&found[1..]) {
                whole[at] |= found;
            }
        }
    }
    (whole, contexts)
}

/// Una línea tapada y lo que se ha encontrado en ella. Los correos se quitan al final.
fn shown(line: &str, whole: bool, needles: &[&str]) -> (String, Cover) {
    let mut cover = Cover {
        whole,
        ..Cover::default()
    };
    if !whole && needles.is_empty() && redact::harmless(line) {
        return (line.to_owned(), cover);
    }
    let text = render(line, &mut cover, needles);
    (mask::free_text(&text), cover)
}

/// Lo tapado en una línea, para taparlo también donde se repita sin nada que lo delate.
fn needles<'a>(line: &'a str, cover: &Cover, into: &mut Vec<&'a str>) {
    let telling = |word: &&str| word.len() >= MIN_WORD && word.bytes().any(|b| b.is_ascii_digit());
    if cover.whole {
        for (range, name) in literals(line) {
            if !name {
                into.extend(words(&line[range]).filter(telling));
            }
        }
    } else if mask::sensitive(line) {
        for range in &cover.ranges {
            if let Some(found) = line.get(range.clone()) {
                into.extend(words(found).filter(telling));
            }
        }
    }
}

fn masked(hunks: &[Hunk]) -> Diff {
    let (whole, contexts) = whole_lines(hunks);
    let mut found = Vec::new();
    let texts = hunks.iter().flat_map(|hunk| &hunk.lines);
    for ((_, text), &whole) in texts.zip(&whole) {
        let (_, cover) = shown(text, whole, &[]);
        needles(text, &cover, &mut found);
    }
    found.sort_unstable();
    found.dedup();
    if found.len() > MAX_NEEDLES {
        return Diff::Withheld(NoDiff::TooLarge);
    }

    let mut out = Vec::new();
    let mut whole = whole.into_iter();
    let mut left = MAX_FILE_LINES;
    let mut truncated = false;
    for (hunk, context_covered) in hunks.iter().zip(contexts) {
        let (mut old, mut new) = (hunk.old, hunk.new);
        let mut lines = Vec::new();
        for ((kind, text), whole) in hunk.lines.iter().zip(&mut whole) {
            if left == 0 {
                truncated = true;
                break;
            }
            left -= 1;
            let (text, _) = shown(text, whole, &found);
            let in_old = *kind != DiffLineKind::Added;
            let in_new = *kind != DiffLineKind::Removed;
            lines.push(DiffLine {
                kind: *kind,
                old: in_old.then_some(old),
                new: in_new.then_some(new),
                text,
            });
            old = old.saturating_add(u32::from(in_old));
            new = new.saturating_add(u32::from(in_new));
        }
        if lines.is_empty() && truncated {
            break;
        }
        // El contexto es código suelto: solo sale si no hay en él nada que tapar ni una cadena a medias.
        let context = hunk.context.as_str();
        let safe = !context.is_empty()
            && !context_covered
            && !context.contains(['"', '\'', '`'])
            && shown(context, false, &found).0 == context;
        let header = if safe {
            format!("{} {context}", hunk.range)
        } else {
            hunk.range.clone()
        };
        out.push(DiffHunk { header, lines });
    }
    Diff::Lines {
        hunks: out,
        truncated,
    }
}

#[cfg(test)]
#[path = "diff_tests.rs"]
mod tests;
