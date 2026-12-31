//! Riesgos que se reconocen leyendo el código: contraseñas escritas a mano, comprobaciones apagadas, órdenes y consultas
//! montadas con texto, contenedores y flujos. Es una ayuda, no un compilador: mira línea a línea, prefiere callar a
//! molestar y **nunca devuelve lo que encuentra**, solo una marca fija que dice qué regla saltó.

use super::review::FindingKind;

/// Una línea más larga es código generado o datos.
const MAX_LINE: usize = 600;
/// Los riesgos de un archivo que se cuentan como mucho.
pub const MAX_PER_FILE: usize = 50;

/// Lo que se ha visto en una línea.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Risk {
    pub kind: FindingKind,
    /// `None` si es de todo el archivo.
    pub line: Option<u32>,
    /// La regla, con un texto fijo.
    pub mark: &'static str,
}

/// Cómo se lee un archivo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Language {
    Python,
    Script,
    Php,
    CSharp,
    Java,
    Go,
    Rust,
    Dart,
    Ruby,
    Markup,
    Terraform,
    /// Ajustes: los valores van sin comillas.
    Settings,
    Docker,
    Workflow,
}

/// Nada de esto es código propio que vaya a producción.
fn foreign(path: &str) -> bool {
    let (folders, name) = path.rsplit_once('/').unwrap_or(("", path));
    folders.split('/').any(|folder| {
        matches!(
            folder,
            "node_modules"
                | "vendor"
                | "third_party"
                | "pods"
                | "dist"
                | "build"
                | "target"
                | ".next"
                | "out"
                | "coverage"
                | "generated"
                | "migrations"
                | "test"
                | "tests"
                | "__tests__"
                | "spec"
                | "specs"
                | "e2e"
                | "fixtures"
                | "__mocks__"
                | "mocks"
                | "testdata"
                | "examples"
                | "example"
                | "docs"
                | "locales"
                | "i18n"
                | "l10n"
        ) || matches!(folder.rsplit_once('.'), Some((_, "test" | "tests")))
    }) || [
        ".min.",
        ".test.",
        ".spec.",
        "_test.",
        "_spec.",
        ".example",
        ".sample",
        ".template",
        ".dist",
        ".g.dart",
        ".designer.",
        "-lock.",
        ".lock",
        ".snap",
    ]
    .iter()
    .any(|part| name.contains(part))
        || name.starts_with("test_")
        || name.ends_with("tests.cs")
        || name.ends_with("test.java")
        || name.ends_with("test.kt")
}

fn language(path: &str) -> Option<Language> {
    if let Some(name) = path.strip_prefix(".github/workflows/") {
        let yaml = matches!(name.rsplit_once('.'), Some((_, "yml" | "yaml")));
        return (yaml && !name.contains('/')).then_some(Language::Workflow);
    }
    let name = path.rsplit('/').next().unwrap_or(path);
    if name.starts_with("dockerfile")
        || name.starts_with("containerfile")
        || name.ends_with(".dockerfile")
    {
        return Some(Language::Docker);
    }
    Some(match name.rsplit_once('.')?.1 {
        "py" => Language::Python,
        "js" | "jsx" | "mjs" | "cjs" | "ts" | "tsx" | "mts" | "cts" => Language::Script,
        "php" => Language::Php,
        "cs" => Language::CSharp,
        "java" | "kt" | "kts" | "groovy" | "gradle" => Language::Java,
        "go" => Language::Go,
        "rs" => Language::Rust,
        "dart" => Language::Dart,
        "rb" => Language::Ruby,
        "vue" | "svelte" | "html" | "cshtml" | "razor" | "erb" | "twig" => Language::Markup,
        "tf" | "hcl" => Language::Terraform,
        "yml" | "yaml" | "json" | "toml" | "ini" | "properties" | "conf" | "config" | "xml"
        | "plist" => Language::Settings,
        _ => return None,
    })
}

/// El lenguaje de lo que se revisa. Un flujo de GitHub se ejecuta siempre, se llame como se llame.
fn reviewed(path: &str) -> Option<Language> {
    language(path).filter(|language| *language == Language::Workflow || !foreign(path))
}

/// Si merece la pena leer el archivo.
#[must_use]
pub fn readable(path: &str) -> bool {
    let path = path.to_ascii_lowercase();
    reviewed(&path).is_some()
}

fn comment(line: &str, language: Language) -> bool {
    // En los demás, `#` abre código: un campo privado de JavaScript, un atributo de Rust.
    let hash = matches!(
        language,
        Language::Python
            | Language::Ruby
            | Language::Php
            | Language::Terraform
            | Language::Settings
            | Language::Docker
            | Language::Workflow
    );
    // `*` abre los bloques de documentación.
    ["//", "/*", "* ", "<!--", "--"]
        .iter()
        .any(|start| line.starts_with(start))
        || (hash && line.starts_with('#') && !line.starts_with("#["))
}

/// Quien escribe la marca ya ha revisado la línea.
fn marked(line: &str) -> bool {
    let lower = line.to_ascii_lowercase();
    let word = |at: usize, len: usize| {
        let edge = |c: Option<char>| c.is_none_or(|c| !c.is_alphanumeric() && c != '_');
        edge(lower[..at].chars().next_back()) && edge(lower[at + len..].chars().next())
    };
    lower.contains("pluton:ignore")
        || lower.contains("gitleaks:allow")
        || lower
            .match_indices("nosec")
            .any(|(at, found)| word(at, found.len()))
}

/// Vale en la propia línea o en un comentario justo encima: un `FROM` no admite comentarios detrás.
fn allowed(lines: &[&str], at: usize, language: Language) -> bool {
    marked(lines[at])
        || at
            .checked_sub(1)
            .map(|above| lines[above])
            .is_some_and(|above| comment(above.trim(), language) && marked(above))
}

fn any(text: &str, marks: &[&'static str]) -> Option<&'static str> {
    marks.iter().find(|mark| text.contains(**mark)).copied()
}

/// Lo que se ve en un archivo. `path`, relativa a la raíz del repositorio.
#[must_use]
pub fn risks(path: &str, text: &str) -> Vec<Risk> {
    let path = path.to_ascii_lowercase();
    let Some(language) = reviewed(&path) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    let lines: Vec<&str> = text.lines().collect();
    match language {
        Language::Docker => dockerfile(&lines, &mut found),
        Language::Workflow => workflow(&lines, &mut found),
        _ => {}
    }
    let mut outward = Outward::default();
    for ((at, line), number) in lines.iter().enumerate().zip(1_u32..) {
        if found.len() >= MAX_PER_FILE {
            break;
        }
        let line = line.trim();
        // También las líneas cortas: ahí se cierran los bloques.
        let leaving = language == Language::Terraform
            && !comment(line, language)
            && outward.inside(&line.to_ascii_lowercase());
        if line.len() < 6 || line.len() > MAX_LINE || comment(line, language) {
            continue;
        }
        let lower = line.to_ascii_lowercase();
        let hits = [
            password(line, &lower, language),
            unchecked(&lower, language),
            injection(&lower, language),
            markup(&lower, language),
            open(&lower, language).filter(|(_, mark)| !(leaving && *mark == ANYWHERE)),
            weak(&lower),
        ];
        if hits.iter().all(Option::is_none) || allowed(&lines, at, language) {
            continue;
        }
        found.extend(hits.into_iter().flatten().map(|(kind, mark)| Risk {
            kind,
            line: Some(number),
            mark,
        }));
    }
    found.truncate(MAX_PER_FILE);
    found
}

type Hit = Option<(FindingKind, &'static str)>;

const ANYWHERE: &str = "0.0.0.0/0";

/// Un bloque de Terraform que habla de salir a internet, no de quién puede entrar.
#[derive(Default)]
struct Outward {
    depth: usize,
}

impl Outward {
    fn inside(&mut self, lower: &str) -> bool {
        // Lo que da nombre al bloque o al ajuste: un nombre propio como `router` no cuenta.
        let mut words = lower
            .split(|c: char| c.is_whitespace() || matches!(c, '"' | '=' | '{'))
            .filter(|word| !word.is_empty());
        let subject = match words.next().unwrap_or_default() {
            "resource" | "data" | "dynamic" | "variable" | "module" => words.next(),
            word => Some(word),
        };
        let about = subject.is_some_and(|subject| {
            subject
                .split(['_', '-', '.'])
                .any(|part| matches!(part, "egress" | "route" | "routes"))
        });
        if self.depth == 0 && !about {
            return false;
        }
        let opened = lower.matches('{').count();
        self.depth = (self.depth + opened).saturating_sub(lower.matches('}').count());
        true
    }
}

/// Sin espacios, para comparar igual `verify = False` y `verify=False`.
fn squeezed(lower: &str) -> String {
    lower.chars().filter(|c| !c.is_whitespace()).collect()
}

const SECRET_NAMES: [(&str, &str); 13] = [
    ("password", "password"),
    ("passwd", "password"),
    ("contrasena", "password"),
    ("pwd", "password"),
    ("passphrase", "password"),
    ("client_secret", "secret"),
    ("clientsecret", "secret"),
    ("secret_key", "secret"),
    ("secretkey", "secret"),
    ("api_key", "api key"),
    ("apikey", "api key"),
    ("access_token", "token"),
    ("auth_token", "token"),
];

/// Una contraseña escrita en el código o en unos ajustes. Solo se dice el tipo de nombre que la delata.
fn password(line: &str, lower: &str, language: Language) -> Hit {
    if credentials_in_url(lower) {
        return Some((FindingKind::HardcodedPassword, "url"));
    }
    let bare = matches!(language, Language::Settings | Language::Docker);
    for (name, mark) in SECRET_NAMES {
        let mut from = 0;
        while let Some(at) = lower[from..].find(name) {
            let end = from + at + name.len();
            from = end;
            // `to_ascii_lowercase` no mueve bytes: las posiciones valen en el original.
            if value_after(&line[end..], bare).is_some_and(looks_secret) {
                return Some((FindingKind::HardcodedPassword, mark));
            }
        }
    }
    None
}

/// Lo que se asigna justo detrás de un nombre: `= "x"`, `: 'x'`, `=> "x"`, `: String = "x"`; sin comillas, si es un
/// archivo de ajustes o va dentro de una cadena de conexión (`password=x;`).
fn value_after(rest: &str, bare: bool) -> Option<&str> {
    let rest = rest.trim_start_matches(['"', '\'', ']']).trim_start();
    let typed = rest
        .strip_prefix(": String =")
        .or_else(|| rest.strip_prefix(": string ="))
        .or_else(|| rest.strip_prefix(": str ="))
        .or_else(|| rest.strip_prefix(": &str ="));
    let inside = rest.starts_with('=') && !rest.starts_with("= ") && rest.contains(';');
    let value = typed
        .or_else(|| rest.strip_prefix(":="))
        .or_else(|| rest.strip_prefix("=>"))
        .or_else(|| rest.strip_prefix('=').filter(|rest| !rest.starts_with('=')))
        .or_else(|| rest.strip_prefix(':').filter(|rest| !rest.starts_with(':')))?
        .trim_start();
    for quote in ['"', '\'', '`'] {
        if let Some(open) = value.strip_prefix(quote) {
            return open.split_once(quote).map(|(value, _)| value);
        }
    }
    if inside || bare {
        let end = value
            .find([';', '"', '\'', ' ', ',', '<'])
            .unwrap_or(value.len());
        return Some(&value[..end]);
    }
    None
}

/// Que parezca una contraseña y no un nombre, una ruta, un texto o un hueco por rellenar.
fn looks_secret(value: &str) -> bool {
    let lower = value.to_ascii_lowercase();
    let holes = [
        "${",
        "{{",
        "{",
        "<",
        "%",
        "$(",
        "...",
        "xxx",
        "***",
        "your",
        "example",
        "ejemplo",
        "placeholder",
        "dummy",
        "sample",
        "todo",
        "env(",
        "process.",
        "secrets.",
        "vault:",
        "ref+",
        "enc[",
    ];
    let digit = value.bytes().any(|b| b.is_ascii_digit());
    let letter = value.bytes().any(|b| b.is_ascii_alphabetic());
    let symbol = value.bytes().any(|b| b"!@#$^&*?+".contains(&b));
    let path = value.starts_with(['/', '.', '~', '$', '!', '&', '*']) || value.contains("://");
    (8..=200).contains(&value.len())
        && letter
        && (digit || symbol)
        && !path
        && !value.contains(char::is_whitespace)
        && !holes.iter().any(|hole| lower.contains(hole))
}

/// `esquema://usuario:clave@servidor`.
fn credentials_in_url(lower: &str) -> bool {
    let mut rest = lower;
    while let Some((_, after)) = rest.split_once("://") {
        let end = after
            .find(['/', '"', '\'', ' ', '`', '?'])
            .unwrap_or(after.len());
        if let Some((user, _)) = after[..end].rsplit_once('@')
            && let Some((_, pass)) = user.split_once(':')
            // En una dirección basta con que no sea un hueco ni el ejemplo de siempre.
            && pass.len() >= 6
            && !["{", "$", "<", "%s", "xxx", "***", "password", "example", "your"]
                .iter()
                .any(|hole| pass.contains(hole))
        {
            return true;
        }
        rest = after;
    }
    false
}

/// Comprobar con quién se habla, apagado.
fn unchecked(lower: &str, language: Language) -> Hit {
    // Casi ninguna línea pasa de aquí: se evita copiarla.
    any(
        lower,
        &["verif", "unauthorized", "certificate", "cert", "hostname"],
    )?;
    let text = squeezed(lower);
    if language == Language::Python && text.contains("verify=false") {
        return Some((FindingKind::InsecureTls, "verify=False"));
    }
    let mark = any(
        &text,
        &[
            "rejectunauthorized:false",
            "insecureskipverify:true",
            "insecureskipverify=true",
            "danger_accept_invalid_certs(true)",
            "danger_accept_invalid_hostnames(true)",
            "curlopt_ssl_verifypeer,false",
            "curlopt_ssl_verifypeer,0",
            "curlopt_ssl_verifyhost,false",
            "curlopt_ssl_verifyhost,0",
            "dangerousacceptanyservercertificatevalidator",
            "openssl::ssl::verify_none",
            "ssl.cert_none",
            "_create_unverified_context",
            "allowallhostnameverifier",
            "noophostnameverifier",
        ],
    )
    .or_else(|| {
        (text.contains("node_tls_reject_unauthorized")
            && any(&text, &["=0", "='0'", "=\"0\"", ":0", ":'0'", ":\"0\""]).is_some())
        .then_some("node_tls_reject_unauthorized=0")
    })
    .or_else(|| {
        (any(
            &text,
            &["certificatevalidationcallback", "badcertificatecallback"],
        )
        .is_some()
            && any(&text, &["=>true", "returntrue"]).is_some())
        .then_some("certificate callback => true")
    })?;
    Some((FindingKind::InsecureTls, mark))
}

/// Si una línea mete valores dentro de un texto.
fn builds_text(lower: &str, language: Language) -> bool {
    // Detrás del `+`, otro texto fijo o el fin de la línea es solo una consulta partida.
    let joined = lower.match_indices(['"', '\'']).any(|(at, _)| {
        lower[at + 1..]
            .trim_start()
            .strip_prefix('+')
            .map(str::trim_start)
            .is_some_and(|next| !next.is_empty() && !next.starts_with(['"', '\'', '/', '=']))
    });
    match language {
        Language::Python => {
            joined
                || (lower.contains('{') && any(lower, &["f\"", "f'"]).is_some())
                || any(
                    lower,
                    &[
                        "\".format(",
                        "'.format(",
                        "\" % ",
                        "' % ",
                        "\" %(",
                        "' %(",
                        "\"%(",
                        "'%(",
                    ],
                )
                .is_some()
        }
        Language::Script | Language::Markup => {
            joined || (lower.contains('`') && lower.contains("${"))
        }
        Language::CSharp => {
            joined || (lower.contains('{') && any(lower, &["$\"", "$@\"", "@$\""]).is_some())
        }
        Language::Php => {
            any(lower, &["\" .", "\".", "' .", "'."]).is_some()
                || lower
                    .split('"')
                    .nth(1)
                    .is_some_and(|text| text.contains('$'))
        }
        Language::Java | Language::Dart => {
            joined
                || lower.contains("string.format(")
                || (lower.contains('"') && lower.contains('$'))
        }
        Language::Go => joined || lower.contains("sprintf("),
        Language::Rust => lower.contains("format!("),
        Language::Ruby => lower.contains("#{"),
        _ => false,
    }
}

/// Una consulta de verdad: empieza el texto y tiene su forma, no una frase con «select» dentro.
fn query(lower: &str) -> bool {
    let starts = |verb: &str| {
        lower
            .match_indices(verb)
            .any(|(at, _)| lower[..at].trim_end().ends_with(['"', '\'', '`']))
    };
    (starts("select ")
        && lower.contains(" from ")
        && any(lower, &[" where ", "*", ",", " join ", " limit "]).is_some())
        || (starts("insert into ") && any(lower, &[" values", "("]).is_some())
        || (starts("update ") && lower.contains(" set "))
        || (starts("delete from ") && lower.contains(" where "))
}

/// Datos que acaban dentro de una consulta o de una orden.
fn injection(lower: &str, language: Language) -> Hit {
    const KIND: FindingKind = FindingKind::CodeInjection;
    // Estas formas separan los valores aunque parezcan texto montado.
    let safe = any(
        lower,
        &["sql`", "queryraw`", "executeraw`", "interpolated("],
    )
    .is_some();
    if !safe && query(lower) && builds_text(lower, language) {
        return Some((KIND, "SQL"));
    }
    let mark = match language {
        Language::Python => {
            let text = squeezed(lower);
            if (text.contains("shell=true") || text.contains("os.system("))
                && builds_text(lower, language)
            {
                "shell"
            } else if text.contains("yaml.load(") && !text.contains("safeloader") {
                "yaml.load"
            } else if any(
                &text,
                &["pickle.loads(request", "eval(request", "exec(request"],
            )
            .is_some()
            {
                "eval"
            } else {
                return None;
            }
        }
        Language::Script => {
            // `re.exec(…)` y `db.exec(…)` son otra cosa.
            let run = lower.contains("${")
                && ["exec(`", "execsync(`"].iter().any(|call| {
                    lower.match_indices(call).any(|(at, _)| {
                        let before = &lower[..at];
                        before.ends_with("child_process.")
                            || before.ends_with("cp.")
                            || !before.ends_with(|c: char| c.is_alphanumeric() || "._$".contains(c))
                    })
                });
            if run {
                "shell"
            } else if any(lower, &["eval(req.", "eval(request", "new function(req"]).is_some() {
                "eval"
            } else {
                return None;
            }
        }
        Language::Php => {
            let request = any(lower, &["$_get", "$_post", "$_request", "$_cookie"]).is_some();
            if !request {
                return None;
            }
            if any(lower, &["shell_exec(", "exec(", "system(", "passthru("]).is_some() {
                "shell"
            } else if any(lower, &["eval(", "unserialize(", "include(", "require("]).is_some() {
                "eval"
            } else {
                return None;
            }
        }
        _ => return None,
    };
    Some((KIND, mark))
}

/// HTML que entra sin limpiar.
fn markup(lower: &str, language: Language) -> Hit {
    if !matches!(
        language,
        Language::Script | Language::Markup | Language::Php | Language::CSharp
    ) {
        return None;
    }
    let mark = any(
        lower,
        &[
            "dangerouslysetinnerhtml",
            "v-html=",
            "{@html ",
            "bypasssecuritytrusthtml",
            "document.write(",
            "html.raw(",
        ],
    )
    .or_else(|| {
        let (_, value) = lower.split_once(".innerhtml")?;
        let value = value.trim_start();
        let value = value.strip_prefix('+').unwrap_or(value);
        let value = value.strip_prefix('=')?.trim_start();
        // Vaciarlo o ponerle un texto fijo no es un riesgo.
        let fixed = value.starts_with(['=', '"', '\'']) && !value.contains('+');
        (!fixed).then_some(".innerHTML")
    })?;
    Some((FindingKind::UnsafeHtml, mark))
}

/// Ajustes de desarrollo o puertas abiertas a cualquiera.
fn open(lower: &str, language: Language) -> Hit {
    any(
        lower,
        &[
            "debug",
            "traffic",
            "arbitrary",
            "origin",
            "0.0.0.0/0",
            "validate",
            "verify_signature",
            "algorithms",
            "requirehttps",
            "privileged",
            "docker.sock",
        ],
    )?;
    let text = squeezed(lower);
    let mark = any(
        &text,
        &[
            "android:usescleartexttraffic=\"true\"",
            "android:debuggable=\"true\"",
            "allowanyorigin()",
            "cors_origin_allow_all=true",
            "cors_allow_all_origins=true",
            "requirehttpsmetadata=false",
            "validateissuersigningkey=false",
            "validatelifetime=false",
            "\"verify_signature\":false",
            "algorithms:['none'",
            "algorithms:[\"none\"",
            "algorithms=[\"none\"",
        ],
    )
    .or_else(|| {
        (text.contains("access-control-allow-origin")
            && any(&text, &["'*'", "\"*\"", ":*"]).is_some())
        .then_some("access-control-allow-origin: *")
    })
    .or_else(|| {
        (language == Language::Python
            && (text.starts_with("debug=true")
                || (text.contains(".run(") && text.contains("debug=true"))))
        .then_some("DEBUG=True")
    })
    .or_else(|| {
        (language == Language::Terraform && text.contains("\"0.0.0.0/0\"")).then_some(ANYWHERE)
    });
    if let Some(mark) = mark {
        return Some((FindingKind::OpenSettings, mark));
    }
    // Un compose: el contenedor manda en el equipo.
    let settings = language == Language::Settings;
    let mark = any(&text, &["privileged:true", "/var/run/docker.sock"]).filter(|_| settings)?;
    Some((FindingKind::UnsafeContainer, mark))
}

/// Resúmenes y cifrados que ya no protegen, y azar que se adivina.
fn weak(lower: &str) -> Hit {
    let mark = any(
        lower,
        &[
            "hashlib.md5(",
            "hashlib.sha1(",
            "createhash('md5')",
            "createhash(\"md5\")",
            "createhash('sha1')",
            "createhash(\"sha1\")",
            "md5.create(",
            "sha1.create(",
            "getinstance(\"md5\")",
            "getinstance(\"sha-1\")",
            "getinstance(\"sha1\")",
            "/ecb/",
            "ciphermode.ecb",
            "mode_ecb",
            "descryptoserviceprovider",
            "digest::md5",
        ],
    )
    .or_else(|| {
        (lower.contains("md5(") && any(lower, &["pass", "clave"]).is_some())
            .then_some("md5(password)")
    })
    .or_else(|| {
        (any(
            lower,
            &["math.random()", "random.randint(", "random.choice("],
        )
        .is_some()
            && any(lower, &["token", "password", "secret", "otp"]).is_some())
        .then_some("predictable random")
    })?;
    Some((FindingKind::WeakCrypto, mark))
}

/// Lo que solo se sabe con el archivo entero: con quién se ejecuta y de qué imagen parte.
fn dockerfile(lines: &[&str], found: &mut Vec<Risk>) {
    // Cada etapa con nombre y el usuario con que acaba.
    let mut stages: Vec<(String, Option<String>)> = Vec::new();
    let mut named = false;
    let mut user: Option<String> = None;
    let mut last = None;
    for ((at, line), number) in lines.iter().enumerate().zip(1_u32..) {
        let lower = line.trim().to_ascii_lowercase();
        let mut words = lower.split_whitespace();
        match words.next() {
            Some("from") => {
                let Some(image) = words.find(|word| !word.starts_with("--")) else {
                    continue;
                };
                // Con etiqueta, detrás de la última `/`: antes puede ir el puerto del registro.
                let tag = image
                    .rsplit('/')
                    .next()
                    .and_then(|name| name.split_once(':'))
                    .map(|(_, tag)| tag);
                let known = image == "scratch"
                    || image.contains('$')
                    || image.contains('@')
                    || stages.iter().any(|(stage, _)| stage == image);
                let reviewed = allowed(lines, at, Language::Docker);
                if !known && !reviewed && matches!(tag, None | Some("latest")) {
                    found.push(Risk {
                        kind: FindingKind::UnpinnedImage,
                        line: Some(number),
                        mark: "FROM",
                    });
                }
                // Partir de otra etapa hereda su usuario. Una imagen sin administrador lo dice en su etiqueta.
                user = match stages.iter().rfind(|(stage, _)| stage == image) {
                    Some((_, user)) => user.clone(),
                    None => image.contains("nonroot").then(|| "nonroot".to_owned()),
                };
                named = words.next() == Some("as");
                if named {
                    let name = words.next().unwrap_or_default();
                    stages.push((name.to_owned(), user.clone()));
                }
                last = (!reviewed).then_some(number);
            }
            Some("user") => {
                user = words.next().map(str::to_owned);
                if named && let Some(stage) = stages.last_mut() {
                    stage.1.clone_from(&user);
                }
            }
            _ => {}
        }
    }
    let root = user
        .as_deref()
        .is_none_or(|user| matches!(user.split(':').next(), Some("root" | "0")));
    if root && let Some(line) = last {
        found.push(Risk {
            kind: FindingKind::UnsafeContainer,
            line: Some(line),
            mark: "root",
        });
    }
}

/// Texto que escribe cualquiera, metido en una orden de un flujo.
fn workflow(lines: &[&str], found: &mut Vec<Risk>) {
    const WRITTEN: [&str; 11] = [
        "github.event.issue.title",
        "github.event.issue.body",
        "github.event.pull_request.title",
        "github.event.pull_request.body",
        "github.event.pull_request.head.ref",
        "github.event.pull_request.head.label",
        "github.event.comment.body",
        "github.event.review.body",
        "github.event.head_commit.message",
        "github.event.discussion.body",
        "github.head_ref",
    ];
    // La sangría de la clave `run:` abierta.
    let mut block: Option<usize> = None;
    for ((at, line), number) in lines.iter().enumerate().zip(1_u32..) {
        let inner = line.trim_start().trim_start_matches("- ");
        if inner.is_empty() {
            continue;
        }
        let indent = line.len() - inner.len();
        if block.is_some_and(|open| indent <= open) {
            block = None;
        }
        if inner.starts_with("run:") || inner.starts_with("script:") {
            block = Some(indent);
        }
        if block.is_some()
            && inner.contains("${{")
            && let Some(mark) = any(inner, &WRITTEN)
            && !allowed(lines, at, Language::Workflow)
        {
            found.push(Risk {
                kind: FindingKind::ScriptInjection,
                line: Some(number),
                mark,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{FindingKind as K, readable, risks};

    fn kinds(path: &str, text: &str) -> Vec<K> {
        risks(path, text)
            .into_iter()
            .map(|risk| risk.kind)
            .collect()
    }

    /// Las contraseñas de prueba se montan: el repositorio no lleva cadenas con esa forma.
    fn made(end: &str) -> String {
        format!("Qw7{}rT9{end}", "z".repeat(4))
    }

    #[test]
    fn written_passwords_are_seen_and_never_returned() {
        let value = made("!");
        for (path, line) in [
            ("a/db.py", format!("DB_PASSWORD = \"{value}\"")),
            ("a/db.ts", format!("const cfg = {{ password: '{value}' }}")),
            (
                "a/Db.cs",
                format!("var c = \"Server=x;User Id=y;Password={value};\";"),
            ),
            ("a/Db.kt", format!("val apiKey: String = \"{value}\"")),
            ("config/app.yml", format!("  password: {value}")),
            ("appsettings.json", format!("\"ClientSecret\": \"{value}\"")),
            ("Dockerfile", format!("ENV DB_PASSWORD={value}")),
            ("a/x.go", format!("dsn := \"postgres://app:{value}@db/x\"")),
        ] {
            let found = risks(path, &line);
            assert!(
                found.iter().any(|risk| risk.kind == K::HardcodedPassword),
                "{path}"
            );
            assert!(!format!("{found:?}").contains(&value), "{path}");
        }
    }

    #[test]
    fn names_holes_and_labels_are_not_passwords() {
        for (path, line) in [
            ("a.py", "password = os.environ[\"DB_PASSWORD\"]"),
            ("a.ts", "password: 'Contraseña'"),
            ("a.ts", "if (password === \"abc12345\") {"),
            ("a.ts", "const password = `${user}1234567`"),
            ("a.yml", "password: ${DB_PASSWORD_1}"),
            ("a.yml", "password: your-password-1"),
            ("a.yml", "password_file: /run/secrets/db1"),
            ("a.cs", "string password = GetPassword(2);"),
            ("a.go", "url := \"https://example.test/a:b\""),
            ("a.go", "url := \"postgres://user:password@localhost/x\""),
            ("tests/a.py", "password = \"Abcd1234!\""),
            ("src/a.test.ts", "password: 'Abcd1234!'"),
        ] {
            assert_eq!(kinds(path, line), [], "{path}: {line}");
        }
    }

    #[test]
    fn checks_that_are_off_are_seen_however_they_are_spaced() {
        for (path, line) in [
            ("a.py", "requests.get(url, verify = False)"),
            ("a.js", "https.request({ rejectUnauthorized: false })"),
            ("a.js", "process.env.NODE_TLS_REJECT_UNAUTHORIZED = '0'"),
            ("a.go", "&tls.Config{InsecureSkipVerify: true}"),
            ("a.rs", ".danger_accept_invalid_certs(true)"),
            ("a.php", "curl_setopt($c, CURLOPT_SSL_VERIFYPEER, false);"),
            (
                "a.dart",
                "client.badCertificateCallback = (c, h, p) => true;",
            ),
        ] {
            assert_eq!(kinds(path, line), [K::InsecureTls], "{line}");
        }
        assert_eq!(kinds("a.py", "requests.get(url, verify=True)"), []);
        assert_eq!(kinds("a.py", "# verify=False no se usa"), []);
        assert_eq!(kinds("a.py", "requests.get(u, verify=False)  # nosec"), []);
    }

    #[test]
    fn queries_and_orders_built_with_text_are_seen() {
        for (path, line) in [
            (
                "a.py",
                "cur.execute(f\"SELECT * FROM users WHERE id = {uid}\")",
            ),
            ("a.js", "db.query(`SELECT * FROM users WHERE id = ${id}`)"),
            ("a.cs", "var q = \"SELECT a, b FROM t WHERE id = \" + id;"),
            ("a.php", "$q = \"SELECT * FROM users WHERE id = $id\";"),
            (
                "a.go",
                "q := fmt.Sprintf(\"DELETE FROM t WHERE id = %s\", id)",
            ),
            ("a.py", "subprocess.run(f\"ls {folder}\", shell=True)"),
            ("a.js", "exec(`ls ${folder}`)"),
            ("a.py", "data = yaml.load(text)"),
        ] {
            assert_eq!(kinds(path, line), [K::CodeInjection], "{line}");
        }
        for (path, line) in [
            (
                "a.py",
                "cur.execute(\"SELECT * FROM users WHERE id = %s\", (uid,))",
            ),
            (
                "a.js",
                "const rows = await sql`SELECT * FROM t WHERE id = ${id}`",
            ),
            ("a.js", "label = 'Select a file from ' + name"),
            ("a.py", "yaml.load(text, Loader=yaml.SafeLoader)"),
            ("a.py", "subprocess.run([\"ls\", folder])"),
        ] {
            assert_eq!(kinds(path, line), [], "{line}");
        }
    }

    #[test]
    fn markup_settings_and_weak_ciphers_are_seen() {
        for (path, line, kind) in [
            (
                "a.tsx",
                "<p dangerouslySetInnerHTML={{ __html: x }} />",
                K::UnsafeHtml,
            ),
            ("a.js", "box.innerHTML = name", K::UnsafeHtml),
            ("a.vue", "<p v-html=\"text\"></p>", K::UnsafeHtml),
            (
                "AndroidManifest.xml",
                "android:usesCleartextTraffic=\"true\"",
                K::OpenSettings,
            ),
            ("settings.py", "DEBUG = True", K::OpenSettings),
            (
                "Program.cs",
                "p.AllowAnyOrigin().AllowAnyHeader()",
                K::OpenSettings,
            ),
            ("main.tf", "cidr_blocks = [\"0.0.0.0/0\"]", K::OpenSettings),
            ("compose.yml", "privileged: true", K::UnsafeContainer),
            ("a.js", "crypto.createHash('md5')", K::WeakCrypto),
            (
                "a.js",
                "const token = Math.random().toString(36)",
                K::WeakCrypto,
            ),
        ] {
            assert_eq!(kinds(path, line), [kind], "{line}");
        }
        for (path, line) in [
            ("a.js", "box.innerHTML = ''"),
            ("a.js", "if (box.innerHTML === x) {"),
            ("a.js", "const x = Math.random() * 10"),
            ("settings.py", "DEBUG = env.bool(\"DEBUG\")"),
        ] {
            assert_eq!(kinds(path, line), [], "{line}");
        }
    }

    /// Lo que encontró la revisión independiente.
    #[test]
    fn usual_code_does_not_raise_false_alarms() {
        for (path, line) in [
            ("a.java", "String q = \"SELECT a, b FROM users \" +"),
            ("a.cs", "var q = \"SELECT a, b FROM t \" + \"WHERE a = 1\";"),
            ("a.py", "q = \"SELECT a, b FROM t WHERE a LIKE ' %x'\""),
            ("a.js", "const m = re.exec(`${a}-${b}`)"),
            ("a.js", "db.exec(`PRAGMA user_version = ${n}`)"),
            (
                "main.tf",
                "egress {\n  from_port = 0\n  cidr_blocks = [\"0.0.0.0/0\"]\n}",
            ),
            (
                "Dockerfile",
                "FROM node:26 AS base\nUSER app\nFROM sdk:9 AS build\nRUN x\nFROM base AS final\n",
            ),
            ("Dockerfile", "# pluton:ignore\nFROM node\nRUN x\n"),
            (
                "a.py",
                "# pluton:ignore: es de prueba\nrequests.get(u, verify=False)",
            ),
        ] {
            assert_eq!(kinds(path, line), [], "{path}: {line}");
        }
    }

    #[test]
    fn what_looks_safe_but_is_not_is_seen() {
        let value = made("!");
        for (path, line, kind) in [
            (
                "a.rs",
                "sqlx::query(&format!(\"SELECT * FROM t WHERE id = {id}\"))".to_owned(),
                K::CodeInjection,
            ),
            // Un flujo se ejecuta aunque parezca de pruebas.
            (
                ".github/workflows/docker_test.yml",
                "on: issues\njobs:\n  a:\n    steps:\n      - run: echo ${{ github.event.issue.title }}"
                    .to_owned(),
                K::ScriptInjection,
            ),
            // «router» no es una ruta.
            (
                "a.tf",
                "resource \"aws_security_group\" \"router\" {\n  ingress {\n    cidr_blocks = [\"0.0.0.0/0\"]\n  }\n}"
                    .to_owned(),
                K::OpenSettings,
            ),
            ("a.js", "box.innerHTML += name".to_owned(), K::UnsafeHtml),
            (
                "a.js",
                "child_process.exec(`ls ${folder}`)".to_owned(),
                K::CodeInjection,
            ),
            (
                "a.js",
                format!("#password = \"{value}\""),
                K::HardcodedPassword,
            ),
            (
                "a.py",
                format!("password = \"{value}\"  # NoSectionError"),
                K::HardcodedPassword,
            ),
            (
                "main.tf",
                "egress {\n  a = 1\n}\ningress {\n  cidr_blocks = [\"0.0.0.0/0\"]\n}".to_owned(),
                K::OpenSettings,
            ),
            (
                "Dockerfile",
                "FROM node:26 AS base\nRUN x\nFROM base\n".to_owned(),
                K::UnsafeContainer,
            ),
        ] {
            assert_eq!(kinds(path, &line), [kind], "{path}: {line}");
        }
    }

    #[test]
    fn containers_say_their_image_and_who_runs() {
        assert_eq!(
            kinds("Dockerfile", "FROM node\nRUN x\n"),
            [K::UnpinnedImage, K::UnsafeContainer]
        );
        assert_eq!(
            kinds(
                "api/Dockerfile",
                "FROM reg.example.test:5000/node:26 AS build\nRUN x\nFROM build\nUSER app\n"
            ),
            []
        );
        assert_eq!(
            kinds("Dockerfile", "FROM node:26\nUSER app\nUSER root\n"),
            [K::UnsafeContainer]
        );
        assert_eq!(kinds("Dockerfile", "FROM gcr.example/base:nonroot\n"), []);
    }

    #[test]
    fn text_from_anyone_inside_a_run_is_seen_and_in_env_is_not() {
        let bad = "jobs:\n  a:\n    steps:\n      - run: |\n          echo \"${{ github.event.issue.title }}\"\n";
        let good = "jobs:\n  a:\n    steps:\n      - env:\n          T: ${{ github.event.issue.title }}\n        run: echo \"$T\"\n";
        let path = ".github/workflows/a.yml";
        let found = risks(path, bad);
        assert_eq!(found.len(), 1);
        assert_eq!(
            (found[0].kind, found[0].line),
            (K::ScriptInjection, Some(5))
        );
        assert_eq!(kinds(path, good), []);
    }

    #[test]
    fn other_peoples_code_and_unknown_files_are_skipped() {
        for path in [
            "node_modules/a/b.js",
            "vendor/x.php",
            "a.min.js",
            "README.md",
            "a.png",
        ] {
            assert!(!readable(path), "{path}");
        }
        assert!(readable("src/App.tsx"));
        // Texto con letras de varios bytes: no se corta por medio.
        assert_eq!(kinds("a.py", "contraseña_password = \"ñññññññ\""), []);
        assert_eq!(kinds("a.js", &"x".repeat(5000)), []);
    }
}
