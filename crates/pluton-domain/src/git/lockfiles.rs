//! Los archivos de versiones exactas, sin disco: de sus bytes salen los paquetes de registros **públicos**. Los de git,
//! ruta, espacio de trabajo o registro privado se cuentan y no salen de aquí, para no dar su nombre. La entrada es
//! hostil: tope de tamaño y de número, y los nombres se validan.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use super::review::{Package, PackageEcosystem};
use crate::mask;

/// Un archivo más grande no se lee.
pub const MAX_FILE: u64 = 8 * 1024 * 1024;
/// Paquetes como mucho, entre todos los archivos.
pub const MAX_PACKAGES: usize = 20_000;

const NPM_PUBLIC: [&str; 2] = [
    "https://registry.npmjs.org/",
    "https://registry.yarnpkg.com/",
];

/// De dónde salen los módulos públicos de Go. Los demás no se preguntan: su nombre puede ser el de un servidor propio.
const GO_HOSTS: [&str; 24] = [
    "github.com",
    "gitlab.com",
    "bitbucket.org",
    "codeberg.org",
    "golang.org",
    "google.golang.org",
    "go.uber.org",
    "go.etcd.io",
    "go.mongodb.org",
    "go.opentelemetry.io",
    "go.opencensus.io",
    "go.mozilla.org",
    "gopkg.in",
    "k8s.io",
    "cloud.google.com",
    "cel.dev",
    "dario.cat",
    "filippo.io",
    "gorm.io",
    "gonum.org",
    "gotest.tools",
    "honnef.co",
    "modernc.org",
    "helm.sh",
];

/// Lo que declara un repositorio, sumado de todos sus archivos.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Declared {
    /// Cada paquete público y en qué archivos está.
    pub packages: BTreeMap<Package, BTreeSet<String>>,
    /// Los que no se preguntan.
    pub skipped: u32,
    /// `false` si algún archivo no se ha leído entero.
    pub complete: bool,
}

/// Lo leído de un archivo.
#[derive(Debug, Default)]
pub struct Contents {
    pub ecosystem: Option<PackageEcosystem>,
    pub packages: BTreeSet<Package>,
    pub skipped: BTreeSet<(PackageEcosystem, String)>,
    /// Tiene líneas sin versión exacta o que no se entienden.
    pub partial: bool,
    /// Pasaba del tope de paquetes.
    pub truncated: bool,
}

impl Contents {
    fn of(ecosystem: PackageEcosystem) -> Self {
        Self {
            ecosystem: Some(ecosystem),
            ..Self::default()
        }
    }

    /// Si no es público o no es un nombre y una versión de verdad, solo se cuenta.
    fn add(&mut self, name: &str, version: &str, public: bool) {
        let Some(ecosystem) = self.ecosystem else {
            return;
        };
        if self.packages.len() + self.skipped.len() >= MAX_PACKAGES {
            self.truncated = true;
        } else if public && valid_name(ecosystem, name) && valid_version(version) {
            self.packages.insert(Package {
                ecosystem,
                name: name.to_owned(),
                version: version.to_owned(),
            });
        } else {
            // Público, pero sin una versión que se pueda preguntar (`dev-main`): falta por mirar.
            self.partial |= public && !version.contains([':', '/']);
            self.skip(name);
        }
    }

    fn skip(&mut self, name: &str) {
        if let Some(ecosystem) = self.ecosystem
            && self.skipped.len() < MAX_PACKAGES
        {
            self.skipped.insert((ecosystem, name.to_owned()));
        }
    }
}

fn valid_version(version: &str) -> bool {
    version.len() <= 64
        && version
            .strip_prefix('v')
            .unwrap_or(version)
            .starts_with(|c: char| c.is_ascii_digit())
        && version
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b".+-!_".contains(&b))
}

fn valid_name(ecosystem: PackageEcosystem, name: &str) -> bool {
    use PackageEcosystem as E;
    let plain = |part: &str, extra: &[u8]| {
        !part.is_empty()
            && !part.starts_with(['.', '-'])
            && part
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || extra.contains(&b))
    };
    let shape = match ecosystem {
        E::Npm => match name.strip_prefix('@') {
            Some(scoped) => scoped
                .split_once('/')
                .is_some_and(|(scope, rest)| plain(scope, b"-._~") && plain(rest, b"-._~")),
            None => plain(name, b"-._~"),
        },
        E::Rust => plain(name, b"-_"),
        E::Pub => plain(name, b"_"),
        E::Pip | E::Rubygems | E::Nuget => plain(name, b"-._"),
        E::Composer => name
            .split_once('/')
            .is_some_and(|(vendor, rest)| plain(vendor, b"-._") && plain(rest, b"-._")),
        E::Go => {
            name.split('/')
                .next()
                .is_some_and(|host| host.contains('.'))
                && name.split('/').all(|part| plain(part, b"-._~+"))
        }
    };
    // Un nombre con forma de credencial no se envía a ningún sitio.
    shape && name.len() <= 214 && !mask::known_credential(name)
}

/// Qué registros no son los públicos, según la configuración de cada gestor. Solo se leen las direcciones.
#[derive(Debug, Clone, Default)]
pub struct Registries {
    npm_default: bool,
    /// Con su `@`.
    npm_scopes: BTreeSet<String>,
    nuget: bool,
    pip: bool,
    /// Patrones de `GOPRIVATE` y compañía.
    go: Vec<String>,
}

impl Registries {
    fn npm_public_url(url: &str) -> bool {
        let url = format!(
            "{}/",
            url.trim().trim_matches(['"', '\'']).trim_end_matches('/')
        );
        NPM_PUBLIC.contains(&url.as_str())
    }

    /// `registry=` y `@ámbito:registry=` de un `.npmrc`.
    pub fn npmrc(&mut self, text: &str) {
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let key = key.trim();
            let scope = key.strip_suffix(":registry").filter(|s| s.starts_with('@'));
            if (key == "registry" || scope.is_some()) && !Self::npm_public_url(value) {
                match scope {
                    Some(scope) => {
                        self.npm_scopes.insert(scope.to_owned());
                    }
                    None => self.npm_default = true,
                }
            }
        }
    }

    /// `npmRegistryServer` de un `.yarnrc.yml` y las entradas de `registries` de `pnpm-workspace.yaml`.
    pub fn yarnrc(&mut self, text: &str) {
        // Bloques abiertos, por sangría.
        let mut open: Vec<(usize, String)> = Vec::new();
        for line in text.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            let indent = mask::indent(line);
            open.retain(|(at, _)| *at < indent);
            let Some((key, value)) = trimmed
                .split_once(": ")
                .or_else(|| trimmed.strip_suffix(':').map(|key| (key, "")))
            else {
                continue;
            };
            let key = key.trim_matches(['"', '\'']);
            // En una sola línea (`npmScopes: { … }`) no se entiende: se da todo por privado.
            if value.contains(['{', '[', '*', '&'])
                && (trimmed.to_ascii_lowercase().contains("regist")
                    || key == "npmScopes"
                    || open
                        .iter()
                        .any(|(_, key)| key == "npmScopes" || key == "registries"))
            {
                self.npm_default = true;
                continue;
            }
            if value.trim().is_empty() {
                open.push((indent, key.to_owned()));
                continue;
            }
            let parent = |name: &str| open.iter().any(|(_, key)| key == name);
            if key == "npmRegistryServer" && !Self::npm_public_url(value) {
                match open.last().filter(|_| parent("npmScopes")) {
                    Some((_, scope)) => {
                        self.npm_scopes.insert(format!("@{scope}"));
                    }
                    None => self.npm_default = true,
                }
            } else if key == "registry" && !Self::npm_public_url(value) {
                self.npm_default = true;
            } else if parent("registries") && !Self::npm_public_url(value) {
                if key.starts_with('@') {
                    self.npm_scopes.insert(key.to_owned());
                } else {
                    self.npm_default = true;
                }
            }
        }
    }

    /// Cualquier origen de `nuget.config` que no sea nuget.org: el archivo de versiones no dice de cuál vino cada uno.
    pub fn nuget_config(&mut self, text: &str) {
        let lower = text.to_ascii_lowercase();
        let Some(sources) = lower
            .split_once("<packagesources>")
            .map(|(_, rest)| rest.split("</packagesources>").next().unwrap_or(rest))
        else {
            return;
        };
        self.nuget |= sources.split("<add ").skip(1).any(|add| {
            let add = add.split('>').next().unwrap_or(add);
            !add.contains("api.nuget.org")
        });
    }

    /// El registro de una variable como `npm_config_registry`.
    pub fn npm_registry(&mut self, url: &str) {
        self.npm_default |= !Self::npm_public_url(url);
    }

    /// Un índice de pip que no sea el público, de una variable o de `pip.conf`.
    pub fn pip_index(&mut self, urls: &str) {
        self.pip |= urls.split_whitespace().any(|url| !pypi(unquoted(url)));
    }

    /// `index-url`, `extra-index-url` y `find-links` de un `pip.conf`; el valor puede seguir en las líneas de debajo.
    pub fn pip_conf(&mut self, text: &str) {
        let mut index = false;
        for line in text.lines() {
            let value = if mask::indent(line) > 0 {
                line
            } else if let Some((key, value)) = line.split_once(['=', ':']) {
                let key = key.trim().replace('_', "-").to_ascii_lowercase();
                index = matches!(key.as_str(), "index-url" | "extra-index-url" | "find-links");
                value
            } else {
                index = false;
                continue;
            };
            if index {
                self.pip_index(value);
            }
        }
    }

    /// Lo que un archivo de requisitos dice para todos: pueden incluirse unos a otros. Con su carpeta se comprueba que
    /// los incluidos sean de los que se leen: en otro podría haber un índice propio.
    pub fn requirements(&mut self, text: &str, folder: Option<&str>) {
        for line in text.lines() {
            let mut words = line
                .trim()
                .split([' ', '\t', '='])
                .filter(|word| !word.is_empty());
            match words.next() {
                Some("-i" | "--index-url" | "--extra-index-url" | "-f" | "--find-links") => {
                    self.pip |= !words.next().is_some_and(pypi);
                }
                // Uno que no se reconoce por su nombre no se lee: a saber qué índice pone.
                Some("-r" | "--requirement" | "-c" | "--constraint") => {
                    let known = |path: &str| {
                        let near = format!("{}/{path}", folder.unwrap_or_default());
                        [path, near.as_str()]
                            .iter()
                            .any(|path| kind_of(path) == Some(Kind::Lock(Format::Requirements)))
                    };
                    self.pip |= folder.is_some() && !words.next().is_some_and(known);
                }
                // `-rotro.txt`, `-ihttps://…`.
                Some(word) if word.starts_with('-') && !word.starts_with("--") => self.pip = true,
                _ => {}
            }
        }
    }

    /// El valor de `GOPRIVATE`, `GONOPROXY` o `GONOSUMDB`.
    pub fn go_private(&mut self, list: &str) {
        self.go.extend(
            list.split(',')
                .map(|item| item.trim().trim_matches(['"', '\'']).trim_end_matches('/'))
                .filter(|item| !item.is_empty())
                .take(100)
                .map(str::to_owned),
        );
    }

    fn npm(&self, name: &str) -> bool {
        !self.npm_default
            && !name
                .split_once('/')
                .is_some_and(|(scope, _)| self.npm_scopes.contains(scope))
    }

    /// Como `path.Match` sobre los primeros tramos; ante un comodín a medias se compara lo anterior, que oculta de más.
    fn go_hidden(&self, module: &str) -> bool {
        // Fuera de los alojamientos públicos conocidos puede ser el servidor de una empresa.
        let host = module.split('/').next().unwrap_or(module);
        let public = GO_HOSTS.iter().any(|known| {
            host == *known || host.strip_suffix(known).is_some_and(|h| h.ends_with('.'))
        });
        !public
            || self.go.iter().any(|pattern| {
                let mut parts = module.split('/');
                pattern.split('/').all(|wanted| {
                    parts
                        .next()
                        .is_some_and(|part| match wanted.split_once('*') {
                            Some((start, _)) => part.starts_with(start),
                            None => part == wanted,
                        })
                })
            })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Npm,
    Pnpm,
    Yarn,
    Cargo,
    Poetry,
    Uv,
    Pipfile,
    Requirements,
    GoMod,
    Composer,
    Gemfile,
    Nuget,
    Pub,
}

impl Format {
    #[must_use]
    pub const fn ecosystem(self) -> PackageEcosystem {
        use PackageEcosystem as E;
        match self {
            Self::Npm | Self::Pnpm | Self::Yarn => E::Npm,
            Self::Cargo => E::Rust,
            Self::Poetry | Self::Uv | Self::Pipfile | Self::Requirements => E::Pip,
            Self::GoMod => E::Go,
            Self::Composer => E::Composer,
            Self::Gemfile => E::Rubygems,
            Self::Nuget => E::Nuget,
            Self::Pub => E::Pub,
        }
    }
}

/// Lo que un archivo es por su ruta.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Versiones exactas que se saben leer.
    Lock(Format),
    /// Declara dependencias: sin un archivo de versiones al lado o más arriba, quedan sin mirar.
    Manifest(PackageEcosystem),
    /// Versiones exactas en un formato que no se lee.
    Unsupported,
}

/// Lo que hay en `node_modules` o `vendor` no es del repositorio aunque git lo siga.
#[must_use]
pub fn kind_of(path: &str) -> Option<Kind> {
    use PackageEcosystem as E;
    let (folders, name) = path.rsplit_once('/').unwrap_or(("", path));
    if folders
        .split('/')
        .any(|folder| matches!(folder, "node_modules" | "vendor"))
    {
        return None;
    }
    let lower = name.to_ascii_lowercase();
    let text = lower.strip_suffix(".txt");
    Some(match name {
        "package-lock.json" | "npm-shrinkwrap.json" => Kind::Lock(Format::Npm),
        "pnpm-lock.yaml" => Kind::Lock(Format::Pnpm),
        "yarn.lock" => Kind::Lock(Format::Yarn),
        "Cargo.lock" => Kind::Lock(Format::Cargo),
        "poetry.lock" => Kind::Lock(Format::Poetry),
        "uv.lock" => Kind::Lock(Format::Uv),
        "Pipfile.lock" => Kind::Lock(Format::Pipfile),
        "go.mod" => Kind::Lock(Format::GoMod),
        "composer.lock" => Kind::Lock(Format::Composer),
        "Gemfile.lock" => Kind::Lock(Format::Gemfile),
        "packages.lock.json" => Kind::Lock(Format::Nuget),
        "pubspec.lock" => Kind::Lock(Format::Pub),
        "package.json" => Kind::Manifest(E::Npm),
        "Cargo.toml" => Kind::Manifest(E::Rust),
        "pyproject.toml" | "Pipfile" | "setup.py" => Kind::Manifest(E::Pip),
        "composer.json" => Kind::Manifest(E::Composer),
        "Gemfile" => Kind::Manifest(E::Rubygems),
        "pubspec.yaml" => Kind::Manifest(E::Pub),
        "bun.lock" | "bun.lockb" | "pdm.lock" => Kind::Unsupported,
        _ if lower.ends_with(".csproj") || lower.ends_with(".fsproj") => Kind::Manifest(E::Nuget),
        _ if text.is_some_and(|stem| {
            stem.starts_with("requirements") || folders.rsplit('/').next() == Some("requirements")
        }) =>
        {
            Kind::Lock(Format::Requirements)
        }
        _ => return None,
    })
}

/// Si un manifiesto declara alguna dependencia; ante la duda, sí.
#[must_use]
pub fn declares_dependencies(path: &str, bytes: &[u8]) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    let Ok(text) = std::str::from_utf8(bytes) else {
        return true;
    };
    match name {
        "package.json" | "composer.json" => {
            let Ok(json) = serde_json::from_str::<Value>(text) else {
                return true;
            };
            [
                "dependencies",
                "devDependencies",
                "optionalDependencies",
                "peerDependencies",
                "require",
                "require-dev",
            ]
            .iter()
            .any(|key| {
                json.get(key).and_then(Value::as_object).is_some_and(|map| {
                    map.keys()
                        .any(|name| name != "php" && !name.starts_with("ext-"))
                })
            })
        }
        "Cargo.toml" | "pyproject.toml" | "pubspec.yaml" => text.contains("dependencies"),
        _ if name.ends_with("proj") => text.contains("PackageReference"),
        _ => true,
    }
}

/// `None` si no se entiende.
#[must_use]
pub fn read(format: Format, bytes: &[u8], registries: &Registries) -> Option<Contents> {
    if bytes.len() as u64 > MAX_FILE {
        return None;
    }
    let text = std::str::from_utf8(bytes).ok()?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut found = Contents::of(format.ecosystem());
    let done = match format {
        Format::Npm => npm(text, registries, &mut found),
        Format::Pnpm => pnpm(text, registries, &mut found),
        Format::Yarn => yarn(text, registries, &mut found),
        Format::Cargo | Format::Poetry | Format::Uv => toml(format, text, &mut found),
        Format::Pipfile => pipfile(text, &mut found),
        Format::Requirements => {
            requirements(text, registries, &mut found);
            Some(())
        }
        Format::GoMod => go_mod(text, registries, &mut found),
        Format::Composer => composer(text, &mut found),
        Format::Gemfile => gemfile(text, &mut found),
        Format::Nuget => nuget(text, registries, &mut found),
        Format::Pub => pub_lock(text, &mut found),
    };
    done.map(|()| found)
}

fn field<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value.get(key).and_then(Value::as_str)
}

fn npm_public(resolved: Option<&str>, name: &str, registries: &Registries) -> bool {
    match resolved {
        Some(url) => NPM_PUBLIC.iter().any(|public| url.starts_with(public)),
        None => registries.npm(name),
    }
}

/// `npm:otro@1.0.0` es un alias.
fn aliased<'a>(name: &'a str, version: &'a str) -> (&'a str, &'a str) {
    version
        .strip_prefix("npm:")
        .and_then(|real| real.rsplit_once('@'))
        .filter(|(real, _)| !real.is_empty())
        .unwrap_or((name, version))
}

fn npm(text: &str, registries: &Registries, found: &mut Contents) -> Option<()> {
    let json: Value = serde_json::from_str(text).ok()?;
    json.get("lockfileVersion")?.as_u64()?;
    if let Some(packages) = json.get("packages").and_then(Value::as_object) {
        for (key, entry) in packages {
            // La raíz y las carpetas del espacio de trabajo no tienen `node_modules/`.
            let Some((_, name)) = key.rsplit_once("node_modules/") else {
                if !key.is_empty() {
                    found.skip(field(entry, "name").unwrap_or(key));
                }
                continue;
            };
            let name = field(entry, "name").unwrap_or(name);
            match field(entry, "version") {
                Some(version) if entry.get("link").and_then(Value::as_bool) != Some(true) => {
                    let public = npm_public(field(entry, "resolved"), name, registries);
                    found.add(name, version, public);
                }
                _ => found.skip(name),
            }
        }
        return Some(());
    }
    // La versión 1: anidado.
    let mut pending = vec![json.get("dependencies").and_then(Value::as_object)];
    while let Some(group) = pending.pop() {
        for (name, entry) in group.into_iter().flatten() {
            let (name, version) = aliased(name, field(entry, "version").unwrap_or_default());
            let public = npm_public(field(entry, "resolved"), name, registries);
            found.add(name, version, public);
            if let Some(nested) = entry.get("dependencies").and_then(Value::as_object) {
                pending.push(Some(nested));
            }
        }
    }
    Some(())
}

/// Sin comillas.
fn unquoted(text: &str) -> &str {
    text.trim().trim_matches(['"', '\''])
}

/// `nombre@versión(pares)` (v6-v9) o `/nombre/versión_pares` (v5).
fn pnpm_key(key: &str, old: bool) -> (&str, &str) {
    let key = key.strip_prefix('/').unwrap_or(key);
    if old {
        let scoped = usize::from(key.starts_with('@'));
        let Some((at, _)) = key.match_indices('/').nth(scoped) else {
            return (key, "");
        };
        let version = &key[at + 1..];
        let end = version.find('_').unwrap_or(version.len());
        return (&key[..at], &version[..end]);
    }
    let key = key.split('(').next().unwrap_or(key);
    // El primer `@` puede ser del ámbito.
    let skip = usize::from(key.starts_with('@'));
    match key[skip..].find('@') {
        Some(at) => (&key[..at + skip], &key[at + skip + 1..]),
        None => (key, ""),
    }
}

/// `pubspec.lock`: solo lo que viene de pub.dev; lo de git, una ruta u otro servidor se cuenta y no se pregunta.
fn pub_lock(text: &str, found: &mut Contents) -> Option<()> {
    #[derive(Default)]
    struct Entry<'a> {
        name: &'a str,
        version: &'a str,
        hosted: bool,
        public: bool,
        sdk: bool,
    }
    let mut inside = false;
    let mut entry: Option<Entry<'_>> = None;
    let close = |entry: Option<Entry<'_>>, found: &mut Contents| {
        // Lo que trae el propio Flutter no es un paquete.
        if let Some(entry) = entry.filter(|entry| !entry.sdk) {
            found.add(entry.name, entry.version, entry.hosted && entry.public);
        }
    };
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let indent = mask::indent(line);
        if indent == 0 {
            close(entry.take(), found);
            if trimmed == "packages:" {
                inside = true;
            } else if inside {
                return Some(());
            }
        } else if inside && indent == 2 {
            close(entry.take(), found);
            entry = trimmed.strip_suffix(':').map(|name| Entry {
                name: unquoted(name),
                ..Entry::default()
            });
        } else if let Some(entry) = &mut entry
            && let Some((key, value)) = trimmed.split_once(':')
        {
            let value = unquoted(value);
            match key {
                "source" => {
                    entry.hosted = value == "hosted";
                    entry.sdk = value == "sdk";
                }
                "url" => {
                    entry.public = matches!(
                        value.trim_end_matches('/'),
                        "https://pub.dev" | "https://pub.dartlang.org"
                    );
                }
                "version" => entry.version = value,
                _ => {}
            }
        }
    }
    close(entry, found);
    inside.then_some(())
}

fn pnpm(text: &str, registries: &Registries, found: &mut Contents) -> Option<()> {
    let version = text
        .lines()
        .find_map(|line| line.strip_prefix("lockfileVersion:"))?;
    let old = unquoted(version).starts_with('5');
    let mut inside = false;
    // La entrada abierta y lo que se sabe de cómo se resolvió.
    let mut entry: Option<(&str, String)> = None;
    let mut resolving = false;
    let mut close = |entry: &mut Option<(&str, String)>| {
        let Some((key, resolution)) = entry.take() else {
            return;
        };
        let (name, version) = pnpm_key(key, old);
        let local = ["type:", "directory:", "repo:", "commit:"]
            .iter()
            .any(|mark| resolution.contains(mark));
        let tarball = resolution
            .split_once("tarball:")
            .map(|(_, rest)| unquoted(rest.split([',', '}']).next().unwrap_or(rest)));
        if local {
            // En las de git la clave no es `nombre@versión`: se cuenta entera.
            found.skip(key);
        } else {
            found.add(name, version, npm_public(tarball, name, registries));
        }
    };
    for line in text.lines() {
        if line.trim().is_empty() {
            continue;
        }
        let indent = mask::indent(line);
        if indent == 0 {
            close(&mut entry);
            inside = line.trim_end() == "packages:";
        } else if !inside {
        } else if indent == 2 {
            close(&mut entry);
            let key = line.trim();
            let key = key.strip_suffix(" {}").unwrap_or(key);
            entry = key
                .strip_suffix(':')
                .map(|key| (unquoted(key), String::new()));
            resolving = false;
        } else if let Some((_, resolution)) = &mut entry {
            let trimmed = line.trim();
            if indent == 4 {
                resolving = trimmed.starts_with("resolution:");
            }
            if resolving && resolution.len() < 4096 {
                resolution.push_str(trimmed);
                resolution.push(',');
            }
        }
    }
    close(&mut entry);
    Some(())
}

#[derive(Default)]
struct YarnEntry<'a> {
    name: &'a str,
    range: &'a str,
    version: &'a str,
    resolved: Option<&'a str>,
    resolution: Option<&'a str>,
}

/// v1 y *berry* comparten la forma: una cabecera sin sangrar y sus campos debajo.
fn yarn(text: &str, registries: &Registries, found: &mut Contents) -> Option<()> {
    let berry = text.lines().any(|line| line == "__metadata:");
    let mut entry: Option<YarnEntry<'_>> = None;
    let mut understood = berry || text.contains("# yarn lockfile v1");
    let mut close = |entry: &mut Option<YarnEntry<'_>>| {
        let Some(entry) = entry.take() else { return };
        let (mut name, _) = aliased(entry.name, entry.range);
        if berry {
            // `nombre@npm:1.0.0`; cualquier otro protocolo no es del registro.
            let resolution = entry.resolution.unwrap_or_default();
            let skip = usize::from(resolution.starts_with('@'));
            let split = resolution
                .get(skip..)
                .and_then(|rest| rest.find('@'))
                .map(|at| at + skip);
            let (real, from) = split.map_or((entry.name, ""), |at| {
                (&resolution[..at], &resolution[at + 1..])
            });
            name = real;
            let public = from.starts_with("npm:") && !from.contains("::") && registries.npm(name);
            found.add(name, entry.version, public);
        } else {
            // Siempre dice de dónde lo trajo, salvo si es una carpeta (`file:`, `link:`).
            let public = entry
                .resolved
                .is_some_and(|url| npm_public(Some(url), name, registries));
            found.add(name, entry.version, public);
        }
    };
    for line in text.lines() {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        if mask::indent(line) == 0 {
            close(&mut entry);
            let Some(header) = line.strip_suffix(':').filter(|h| *h != "__metadata") else {
                continue;
            };
            let spec = unquoted(header.split(", ").next().unwrap_or(header));
            let skip = usize::from(spec.starts_with('@'));
            let Some(at) = spec.get(skip..).and_then(|rest| rest.find('@')) else {
                continue;
            };
            understood = true;
            entry = Some(YarnEntry {
                name: &spec[..at + skip],
                range: &spec[at + skip + 1..],
                ..YarnEntry::default()
            });
        } else if mask::indent(line) == 2
            && let Some(entry) = &mut entry
            && let Some((key, value)) = line.trim().split_once(' ')
        {
            match key.trim_end_matches(':') {
                "version" => entry.version = unquoted(value),
                "resolved" => entry.resolved = Some(unquoted(value)),
                "resolution" => entry.resolution = Some(unquoted(value)),
                _ => {}
            }
        }
    }
    close(&mut entry);
    understood.then_some(())
}

/// Un `[[package]]` abierto.
#[derive(Default)]
struct TomlPackage<'a> {
    name: &'a str,
    version: &'a str,
    /// El valor de `source`, tal cual.
    source: Option<&'a str>,
    /// `type` y `url` de `[package.source]`.
    kind: Option<&'a str>,
    url: Option<&'a str>,
}

impl TomlPackage<'_> {
    fn public(&self, format: Format) -> bool {
        match format {
            Format::Cargo => self.source.is_some_and(|source| {
                matches!(
                    unquoted(source),
                    "registry+https://github.com/rust-lang/crates.io-index"
                        | "sparse+https://index.crates.io/"
                )
            }),
            Format::Uv => self
                .source
                .and_then(|source| source.split_once("registry = \""))
                .is_some_and(|(_, url)| pypi(url.split('"').next().unwrap_or(url))),
            // Sin `source` es PyPI.
            _ => match (self.source, self.kind, self.url) {
                (None, None, None) => true,
                (None, Some("legacy"), Some(url)) => pypi(url),
                _ => false,
            },
        }
    }
}

/// `Cargo.lock`, `poetry.lock` y `uv.lock`: una lista de `[[package]]`. Los escribe siempre su programa con la misma
/// forma, así que se leen línea a línea: el árbol entero de uno hostil ocuparía cien veces más que el archivo.
fn toml(format: Format, text: &str, found: &mut Contents) -> Option<()> {
    let mut understood = false;
    let mut package: Option<TomlPackage<'_>> = None;
    // La tabla abierta dentro del paquete; vacía, el propio paquete.
    let mut table = "";
    let mut inside_text = false;
    let mut close = |package: &mut Option<TomlPackage<'_>>| {
        if let Some(package) = package.take() {
            found.add(package.name, package.version, package.public(format));
        }
    };
    for line in text.lines() {
        let quotes = line.matches("\"\"\"").count() + line.matches("'''").count();
        if inside_text {
            inside_text = quotes % 2 == 0;
            continue;
        }
        inside_text = quotes % 2 == 1;
        let line = line.trim_end();
        if line == "[[package]]" {
            close(&mut package);
            (package, table, understood) = (Some(TomlPackage::default()), "", true);
        } else if let Some(name) = line
            .strip_prefix('[')
            .and_then(|rest| rest.strip_suffix(']'))
            .filter(|name| !name.is_empty())
        {
            if !name.trim_start_matches('[').starts_with("package.") {
                close(&mut package);
            }
            understood |= name == "metadata";
            table = name;
        } else if let Some((key, value)) = line.split_once(" = ")
            && key
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_.\"".contains(&b))
        {
            understood |= key == "version";
            match (&mut package, table, key) {
                (Some(package), "", "name") => package.name = unquoted(value),
                (Some(package), "", "version") => package.version = unquoted(value),
                (Some(package), "", "source") => package.source = Some(value),
                (Some(package), "package.source", "type") => package.kind = Some(unquoted(value)),
                (Some(package), "package.source", "url") => package.url = Some(unquoted(value)),
                _ => {}
            }
        } else if !line.is_empty() && !line.starts_with([' ', '\t', '#', ']', '}', '"', '{']) {
            // Otra cosa: a medio mezclar o estropeado.
            return None;
        }
    }
    close(&mut package);
    understood.then_some(())
}

fn pypi(url: &str) -> bool {
    matches!(
        url.trim_end_matches('/'),
        "https://pypi.org/simple" | "https://pypi.python.org/simple" | "https://pypi.org"
    )
}

fn pipfile(text: &str, found: &mut Contents) -> Option<()> {
    let json: Value = serde_json::from_str(text).ok()?;
    let sources = json.get("_meta")?.get("sources")?.as_array()?;
    let public = |source: &Value| field(source, "url").is_some_and(pypi);
    let all_public = sources.iter().all(public);
    for group in ["default", "develop"] {
        for (name, entry) in json
            .get(group)
            .and_then(Value::as_object)
            .into_iter()
            .flatten()
        {
            let version = field(entry, "version").and_then(|v| v.strip_prefix("=="));
            let elsewhere = ["git", "path", "file", "editable"]
                .iter()
                .any(|key| entry.get(key).is_some());
            let registry = match field(entry, "index") {
                Some(index) => sources
                    .iter()
                    .any(|source| field(source, "name") == Some(index) && public(source)),
                None => all_public,
            };
            match version {
                Some(version) => found.add(name, version, registry && !elsewhere),
                None => found.skip(name),
            }
        }
    }
    Some(())
}

/// Solo `==`; lo demás deja el archivo a medias.
fn requirements(text: &str, registries: &Registries, found: &mut Contents) {
    let joined = text.replace("\\\r\n", " ").replace("\\\n", " ");
    let mut registries = registries.clone();
    registries.requirements(&joined, None);
    let mut pinned = Vec::new();
    for line in joined.lines() {
        let line = match line.find('#') {
            Some(at) if at == 0 || line[..at].ends_with(char::is_whitespace) => &line[..at],
            _ => line,
        }
        .trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('-') {
            found.partial = true;
            continue;
        }
        let line = line.split(" --").next().unwrap_or(line);
        let line = line.split(';').next().unwrap_or(line).trim();
        let Some((name, version)) = line.split_once("==") else {
            if line.contains("://") {
                found.skip(line.split([' ', '@']).next().unwrap_or(line));
            }
            found.partial = true;
            continue;
        };
        let name = name.split('[').next().unwrap_or(name).trim();
        let version = version.trim();
        if valid_name(PackageEcosystem::Pip, name) && valid_version(version) {
            pinned.push((name, version));
        } else {
            found.partial = true;
        }
    }
    for (name, version) in pinned {
        found.add(name, version, !registries.pip);
    }
}

fn go_mod(text: &str, registries: &Registries, found: &mut Contents) -> Option<()> {
    let mut own = None;
    let mut block = "";
    let mut required = Vec::new();
    let mut replaced: BTreeMap<&str, Option<(&str, &str)>> = BTreeMap::new();
    for line in text.lines() {
        let line = line.split("//").next().unwrap_or(line).trim();
        if line == ")" {
            block = "";
            continue;
        }
        let (directive, rest) = if block.is_empty() {
            let Some((directive, rest)) = line.split_once(char::is_whitespace) else {
                continue;
            };
            if rest.trim() == "(" {
                block = directive;
                continue;
            }
            (directive, rest.trim())
        } else {
            (block, line)
        };
        let mut words = rest.split_whitespace().map(unquoted);
        match directive {
            "module" => own = words.next(),
            "require" => {
                if let (Some(name), Some(version)) = (words.next(), words.next()) {
                    required.push((name, version));
                }
            }
            "replace" => {
                if let Some((old, new)) = rest.split_once("=>") {
                    let old = old.split_whitespace().next().unwrap_or_default();
                    let mut new = new.split_whitespace();
                    // Una carpeta no lleva versión.
                    replaced.insert(old, new.next().zip(new.next()));
                }
            }
            _ => {}
        }
    }
    own?;
    // Los del mismo propietario que el propio módulo pueden ser privados.
    let owner = |module: &str| module.split('/').take(2).collect::<Vec<_>>().join("/");
    let own = own.filter(|own| own.contains('/')).map(owner);
    for (name, version) in required {
        let (name, version) = match replaced.get(name) {
            Some(&Some(new)) => new,
            Some(None) => {
                found.skip(name);
                continue;
            }
            None => (name, version),
        };
        let public = !registries.go_hidden(name) && own.as_deref() != Some(owner(name).as_str());
        // La base de avisos las escribe sin `v` ni `+incompatible`.
        let version = version.strip_prefix('v').unwrap_or(version);
        let version = version.strip_suffix("+incompatible").unwrap_or(version);
        found.add(name, version, public);
    }
    Some(())
}

fn composer(text: &str, found: &mut Contents) -> Option<()> {
    let json: Value = serde_json::from_str(text).ok()?;
    json.get("packages")?.as_array()?;
    for group in ["packages", "packages-dev"] {
        for package in json
            .get(group)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let name = field(package, "name").unwrap_or_default();
            let version = field(package, "version").unwrap_or_default();
            let version = version.strip_prefix('v').unwrap_or(version);
            // Solo Packagist lo pone; un repositorio propio o una carpeta, no.
            let public = field(package, "notification-url")
                .is_some_and(|url| url.starts_with("https://packagist.org/"));
            found.add(name, version, public);
        }
    }
    Some(())
}

fn gemfile(text: &str, found: &mut Contents) -> Option<()> {
    let mut section = "";
    let mut remotes = Vec::new();
    let mut understood = false;
    for line in text.lines() {
        if line.trim().is_empty() {
            continue;
        }
        match mask::indent(line) {
            0 => {
                section = line.trim();
                remotes.clear();
                understood |= matches!(section, "GEM" | "GIT" | "PATH");
            }
            2 => {
                if let Some(remote) = line.trim().strip_prefix("remote:") {
                    remotes.push(remote.trim());
                }
            }
            // Las de seis son las condiciones de cada una.
            4 => {
                let Some((name, version)) = line
                    .trim()
                    .strip_suffix(')')
                    .and_then(|line| line.split_once(" ("))
                else {
                    continue;
                };
                // Sin la plataforma (`-x86_64-linux`).
                let version = version.split('-').next().unwrap_or(version);
                let public = section == "GEM"
                    && !remotes.is_empty()
                    && remotes
                        .iter()
                        .all(|remote| remote.trim_end_matches('/') == "https://rubygems.org");
                found.add(name, version, public);
            }
            _ => {}
        }
    }
    understood.then_some(())
}

fn nuget(text: &str, registries: &Registries, found: &mut Contents) -> Option<()> {
    let json: Value = serde_json::from_str(text).ok()?;
    json.get("version")?.as_u64()?;
    for framework in json.get("dependencies")?.as_object()?.values() {
        for (name, entry) in framework.as_object().into_iter().flatten() {
            match field(entry, "resolved") {
                Some(version) if field(entry, "type") != Some("Project") => {
                    found.add(name, version, !registries.nuget);
                }
                _ => found.skip(name),
            }
        }
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use std::fmt::Write as _;

    use super::{
        Contents, Format, Kind, MAX_PACKAGES, Registries, declares_dependencies, kind_of, read,
    };
    use crate::git::review::PackageEcosystem as E;

    fn listed(found: &Contents) -> Vec<String> {
        found
            .packages
            .iter()
            .map(|p| format!("{}@{}", p.name, p.version))
            .collect()
    }

    fn skipped(found: &Contents) -> Vec<&str> {
        found
            .skipped
            .iter()
            .map(|(_, name)| name.as_str())
            .collect()
    }

    fn check(format: Format, text: &str, packages: &[&str], private: &[&str]) -> Contents {
        check_with(format, text, &Registries::default(), packages, private)
    }

    fn check_with(
        format: Format,
        text: &str,
        registries: &Registries,
        packages: &[&str],
        private: &[&str],
    ) -> Contents {
        let found = read(format, text.as_bytes(), registries).unwrap();
        assert_eq!(listed(&found), packages, "{format:?}");
        assert_eq!(skipped(&found), private, "{format:?}");
        found
    }

    #[test]
    fn npm_lockfiles_of_every_version() {
        let v3 = r#"{"lockfileVersion":3,"packages":{
            "":{"name":"app","version":"1.0.0"},
            "packages/own":{"name":"@example/own","version":"1.0.0"},
            "node_modules/@example/own":{"resolved":"packages/own","link":true},
            "node_modules/a":{"version":"1.0.0","resolved":"https://registry.npmjs.org/a/-/a-1.0.0.tgz"},
            "node_modules/a/node_modules/@s/b":{"version":"2.0.0","resolved":"https://registry.yarnpkg.com/x.tgz"},
            "node_modules/alias":{"name":"real","version":"3.0.0","resolved":"https://registry.npmjs.org/x.tgz"},
            "node_modules/secret":{"version":"1.0.0","resolved":"https://npm.example.test/secret.tgz"},
            "node_modules/fromgit":{"version":"1.0.0","resolved":"git+ssh://git@example.test/x.git"},
            "node_modules/noresolved":{"version":"4.0.0"}}}"#;
        check(
            Format::Npm,
            v3,
            &["@s/b@2.0.0", "a@1.0.0", "noresolved@4.0.0", "real@3.0.0"],
            &["@example/own", "fromgit", "secret"],
        );
        let v1 = r#"{"lockfileVersion":1,"dependencies":{
            "a":{"version":"1.0.0","resolved":"https://registry.npmjs.org/a.tgz",
                 "dependencies":{"b":{"version":"2.0.0"}}},
            "alias":{"version":"npm:@s/real@1.2.0"},
            "g":{"version":"git+https://example.test/g.git#abc"}}}"#;
        check(
            Format::Npm,
            v1,
            &["@s/real@1.2.0", "a@1.0.0", "b@2.0.0"],
            &["g"],
        );
        assert!(read(Format::Npm, b"{}", &Registries::default()).is_none());
    }

    #[test]
    fn pnpm_lockfiles_of_every_version() {
        let v9 = "lockfileVersion: '9.0'\n\nimporters:\n  .:\n    dependencies: {}\n\npackages:\n\n  '@s/a@1.0.0':\n    resolution: {integrity: sha512-x}\n\n  b@2.0.0(c@1.0.0):\n    resolution: {integrity: sha512-y}\n    engines: {node: '>=1'}\n\n  tar@1.0.0:\n    resolution: {tarball: https://npm.example.test/tar.tgz}\n\n  g@https://codeload.example.test/g/tar.gz/abc:\n    resolution: {tarball: https://codeload.example.test/g/tar.gz/abc}\n    version: 1.0.0\n\n  d@file:../d:\n    resolution: {directory: ../d, type: directory}\n\nsnapshots:\n\n  other@9.9.9: {}\n";
        check(
            Format::Pnpm,
            v9,
            &["@s/a@1.0.0", "b@2.0.0"],
            &["d@file:../d", "g", "tar"],
        );
        let v6 = "lockfileVersion: '6.0'\npackages:\n  /@s/a@1.0.0:\n    resolution: {integrity: sha512-x}\n    dev: false\n  /b@2.0.0(c@1.0.0):\n    resolution:\n      integrity: sha512-y\n";
        check(Format::Pnpm, v6, &["@s/a@1.0.0", "b@2.0.0"], &[]);
        let v5 = "lockfileVersion: 5.4\npackages:\n  /@s/a/1.0.0:\n    resolution: {integrity: sha512-x}\n  /b/2.0.0_c@1.0.0:\n    resolution: {integrity: sha512-y}\n  github.com/o/r/abc:\n    resolution: {type: git, repo: x, commit: abc}\n";
        check(
            Format::Pnpm,
            v5,
            &["@s/a@1.0.0", "b@2.0.0"],
            &["github.com/o/r/abc"],
        );
        assert!(read(Format::Pnpm, b"packages:\n", &Registries::default()).is_none());

        // Con el registro de un ámbito cambiado no se sabe de dónde salió.
        let mut registries = Registries::default();
        registries
            .npmrc("@s:registry=https://npm.example.test/\n//npm.example.test/:_authToken=x\n");
        check_with(Format::Pnpm, v6, &registries, &["b@2.0.0"], &["@s/a"]);
        let mut registries = Registries::default();
        registries.npmrc("registry=https://npm.example.test/");
        check_with(Format::Pnpm, v6, &registries, &[], &["@s/a", "b"]);
        let mut registries = Registries::default();
        registries.npmrc("registry=https://registry.npmjs.org");
        check_with(
            Format::Pnpm,
            v6,
            &registries,
            &["@s/a@1.0.0", "b@2.0.0"],
            &[],
        );
        let mut registries = Registries::default();
        registries.yarnrc("registries:\n  '@s': https://npm.example.test/\n");
        check_with(Format::Pnpm, v6, &registries, &["b@2.0.0"], &["@s/a"]);
    }

    #[test]
    fn yarn_lockfiles_of_both_kinds() {
        let v1 = "# yarn lockfile v1\n\n\n\"@s/a@^1.0.0\", \"@s/a@^1.1\":\n  version \"1.2.0\"\n  resolved \"https://registry.yarnpkg.com/a.tgz#abc\"\n\nb@^2:\n  version \"2.0.0\"\n  resolved \"https://npm.example.test/b.tgz\"\n\n\"alias@npm:real@^3\":\n  version \"3.0.0\"\n  resolved \"https://registry.npmjs.org/real.tgz\"\n";
        check(Format::Yarn, v1, &["@s/a@1.2.0", "real@3.0.0"], &["b"]);
        let berry = "__metadata:\n  version: 8\n\n\"@s/a@npm:^1.0.0\":\n  version: 1.2.0\n  resolution: \"@s/a@npm:1.2.0\"\n\n\"app@workspace:.\":\n  version: 0.0.0-use.local\n  resolution: \"app@workspace:.\"\n\n\"g@https://example.test/g.git\":\n  version: 1.0.0\n  resolution: \"g@https://example.test/g.git#commit=abc\"\n\n\"b@npm:^2\":\n  version: 2.0.0\n  resolution: \"b@npm:2.0.0\"\n";
        check(
            Format::Yarn,
            berry,
            &["@s/a@1.2.0", "b@2.0.0"],
            &["app", "g"],
        );
        let mut registries = Registries::default();
        registries
            .yarnrc("npmScopes:\n  s:\n    npmRegistryServer: \"https://npm.example.test\"\n");
        check_with(
            Format::Yarn,
            berry,
            &registries,
            &["b@2.0.0"],
            &["@s/a", "app", "g"],
        );
        assert!(read(Format::Yarn, b"nada", &Registries::default()).is_none());
    }

    #[test]
    fn cargo_poetry_uv_and_pipfile() {
        let cargo = "version = 4\n[[package]]\nname = \"a\"\nversion = \"1.0.0\"\nsource = \"registry+https://github.com/rust-lang/crates.io-index\"\n[[package]]\nname = \"own\"\nversion = \"0.1.0\"\n[[package]]\nname = \"g\"\nversion = \"1.0.0\"\nsource = \"git+https://example.test/g\"\n[[package]]\nname = \"p\"\nversion = \"1.0.0\"\nsource = \"registry+https://crates.example.test/index\"\n";
        check(Format::Cargo, cargo, &["a@1.0.0"], &["g", "own", "p"]);
        check(Format::Cargo, "version = 3\n", &[], &[]);
        let poetry = "[[package]]\nname = \"a\"\nversion = \"1.0\"\n[[package]]\nname = \"b\"\nversion = \"1.0\"\n[package.source]\ntype = \"legacy\"\nurl = \"https://pypi.example.test/simple\"\n[[package]]\nname = \"c\"\nversion = \"1.0\"\n[package.source]\ntype = \"git\"\nurl = \"https://example.test/c\"\n";
        check(Format::Poetry, poetry, &["a@1.0"], &["b", "c"]);
        let uv = "version = 1\n[[package]]\nname = \"a\"\nversion = \"1.0\"\nsource = { registry = \"https://pypi.org/simple\" }\n[[package]]\nname = \"b\"\nversion = \"1.0\"\nsource = { registry = \"https://pypi.example.test/simple\" }\n[[package]]\nname = \"own\"\nversion = \"0.1\"\nsource = { editable = \".\" }\n";
        check(Format::Uv, uv, &["a@1.0"], &["b", "own"]);
        let pipfile = r#"{"_meta":{"sources":[{"name":"pypi","url":"https://pypi.org/simple"},
            {"name":"own","url":"https://pypi.example.test/simple"}]},
            "default":{"a":{"version":"==1.0","index":"pypi"},"b":{"version":"==1.0","index":"own"},
            "c":{"version":"==1.0"},"d":{"git":"https://example.test/d"}},"develop":{}}"#;
        check(Format::Pipfile, pipfile, &["a@1.0"], &["b", "c", "d"]);
    }

    #[test]
    fn requirements_only_take_exact_versions() {
        let text =
            "# c\na==1.0\nb[extra]==2.0 ; python_version > '3'\nc==3.0 \\\n    --hash=sha256:abc\n";
        assert!(
            !check(
                Format::Requirements,
                text,
                &["a@1.0", "b@2.0", "c@3.0"],
                &[]
            )
            .partial
        );
        for loose in [
            "d>=1",
            "-r other.txt",
            "e",
            "f==1.*",
            "g @ https://example.test/g.tgz",
        ] {
            let found = read(
                Format::Requirements,
                format!("a==1.0\n{loose}\n").as_bytes(),
                &Registries::default(),
            )
            .unwrap();
            assert!(found.partial, "{loose}");
            assert_eq!(listed(&found), ["a@1.0"], "{loose}");
        }
        // Con otro índice no se sabe cuál es público.
        check(
            Format::Requirements,
            "--extra-index-url https://pypi.example.test/simple\nown==1.0\n",
            &[],
            &["own"],
        );
    }

    #[test]
    fn what_may_be_private_is_never_asked_about() {
        let yarn = "# yarn lockfile v1\n\n\"own@file:./libs/own\":\n  version \"1.0.0\"\n\n\"linked@link:../linked\":\n  version \"0.0.0\"\n";
        check(Format::Yarn, yarn, &[], &["linked", "own"]);

        let pnpm = "lockfileVersion: '9.0'\npackages:\n  '@own/a@1.0.0':\n    resolution: {integrity: x}\n";
        for inline in [
            "npmScopes: { own: { npmRegistryServer: \"https://npm.example.test\" } }\n",
            "npmScopes:\n  own: { npmRegistryServer: \"https://npm.example.test\" }\n",
            "registries: { default: https://npm.example.test/ }\n",
            "registry: https://npm.example.test/\n",
        ] {
            let mut registries = Registries::default();
            registries.yarnrc(inline);
            check_with(Format::Pnpm, pnpm, &registries, &[], &["@own/a"]);
        }

        let pip = |set: &dyn Fn(&mut Registries)| {
            let mut registries = Registries::default();
            set(&mut registries);
            let found = read(Format::Requirements, b"a==1.0\n", &registries).unwrap();
            found.packages.len()
        };
        assert_eq!(pip(&|r| r.pip_index("https://pypi.org/simple/")), 1);
        assert_eq!(pip(&|r| r.pip_conf("[global]\ntimeout = 5\n")), 1);
        assert_eq!(
            pip(&|r| r.pip_index("https://pypi.org/simple https://pypi.example.test/s")),
            0
        );
        assert_eq!(
            pip(&|r| r.pip_conf("[global]\nextra_index_url =\n    https://pypi.example.test/s\n")),
            0
        );
        assert_eq!(
            pip(&|r| r.requirements("-i https://pypi.example.test/s", None)),
            0
        );

        assert_eq!(
            pip(&|r| r.requirements("-r base.txt", Some("requirements"))),
            1
        );
        assert_eq!(pip(&|r| r.requirements("-r ../own.in", Some("web"))), 0);

        let go = "module app\nrequire (\n\tgit.example.test/team/own v1.0.0\n\tsigs.k8s.io/yaml v1.0.0\n)\n";
        check(
            Format::GoMod,
            go,
            &["sigs.k8s.io/yaml@1.0.0"],
            &["git.example.test/team/own"],
        );
    }

    #[test]
    fn go_composer_gems_and_nuget() {
        let go = "module github.com/example-org/app\n\ngo 1.22\n\nrequire (\n\tgolang.org/x/net v0.17.0 // indirect\n\tgithub.com/example-org/private-lib v1.0.0\n\tcorp.example.test/lib v1.0.0\n\tgithub.com/o/old v2.0.0+incompatible\n\tgithub.com/o/local v1.0.0\n)\nrequire github.com/o/one v1.2.3\nreplace github.com/o/local => ../local\n";
        let mut registries = Registries::default();
        registries.go_private("corp.example.test/*");
        check_with(
            Format::GoMod,
            go,
            &registries,
            &[
                "github.com/o/old@2.0.0",
                "github.com/o/one@1.2.3",
                "golang.org/x/net@0.17.0",
            ],
            &[
                "corp.example.test/lib",
                "github.com/example-org/private-lib",
                "github.com/o/local",
            ],
        );
        let composer = r#"{"packages":[{"name":"v/a","version":"v1.0.0","notification-url":"https://packagist.org/downloads/"},
            {"name":"v/own","version":"1.0.0"}],"packages-dev":[{"name":"v/d","version":"dev-main","notification-url":"https://packagist.org/downloads/"}]}"#;
        check(
            Format::Composer,
            composer,
            &["v/a@1.0.0"],
            &["v/d", "v/own"],
        );
        let gems = "GIT\n  remote: https://example.test/g.git\n  specs:\n    g (1.0.0)\n\nGEM\n  remote: https://rubygems.org/\n  specs:\n    a (1.0.0)\n      b (>= 1)\n    n (1.15.4-x86_64-linux)\n\nPLATFORMS\n  ruby\n";
        check(Format::Gemfile, gems, &["a@1.0.0", "n@1.15.4"], &["g"]);
        let nuget = r#"{"version":1,"dependencies":{"net8.0":{"A.B":{"type":"Direct","resolved":"1.0.0"},"own":{"type":"Project"}}}}"#;
        check(Format::Nuget, nuget, &["A.B@1.0.0"], &["own"]);
        let mut registries = Registries::default();
        registries.nuget_config("<configuration><packageSources><add key=\"own\" value=\"https://nuget.example.test/v3\" /></packageSources></configuration>");
        check_with(Format::Nuget, nuget, &registries, &[], &["A.B", "own"]);
    }

    #[test]
    fn hostile_input_is_bounded_and_names_are_checked() {
        let bad = r#"{"lockfileVersion":3,"packages":{
            "node_modules/a,b":{"version":"1.0.0"},
            "node_modules/x?y=1":{"version":"1.0.0"},
            "node_modules/ok":{"version":"1.0.0&type=x"}}}"#;
        let found = read(Format::Npm, bad.as_bytes(), &Registries::default()).unwrap();
        assert!(found.packages.is_empty());
        let deep = format!(
            "{{\"lockfileVersion\":3,\"packages\":{}{}}}",
            "[".repeat(100_000),
            "]".repeat(100_000)
        );
        assert!(read(Format::Npm, deep.as_bytes(), &Registries::default()).is_none());
        let deep = format!("a = {}{}", "[".repeat(100_000), "]".repeat(100_000));
        assert!(read(Format::Cargo, deep.as_bytes(), &Registries::default()).is_none());
        let conflicted = b"version = 4\n<<<<<<< HEAD\n[[package]]\nname = \"a\"\n";
        assert!(read(Format::Cargo, conflicted, &Registries::default()).is_none());
        // Un texto de varias líneas no abre paquetes.
        let text = b"[[package]]\nname = \"a\"\nversion = \"1.0\"\ndescription = \"\"\"\n[[package]]\nname = \"b\"\n\"\"\"\n";
        let found = read(Format::Poetry, text, &Registries::default()).unwrap();
        assert_eq!(listed(&found), ["a@1.0"]);
        let huge = vec![b' '; 9 * 1024 * 1024];
        assert!(read(Format::Requirements, &huge, &Registries::default()).is_none());
        let many = (0..=MAX_PACKAGES).fold(String::new(), |mut many, n| {
            writeln!(many, "p{n}==1.0").unwrap();
            many
        });
        let found = read(
            Format::Requirements,
            many.as_bytes(),
            &Registries::default(),
        )
        .unwrap();
        assert!(found.truncated && found.packages.len() == MAX_PACKAGES);
    }

    #[test]
    fn files_are_recognised_by_their_path() {
        assert_eq!(kind_of("a/Cargo.lock"), Some(Kind::Lock(Format::Cargo)));
        assert_eq!(
            kind_of("requirements-dev.txt"),
            Some(Kind::Lock(Format::Requirements))
        );
        assert_eq!(
            kind_of("requirements/base.txt"),
            Some(Kind::Lock(Format::Requirements))
        );
        assert_eq!(kind_of("a/App.csproj"), Some(Kind::Manifest(E::Nuget)));
        assert_eq!(kind_of("a/node_modules/x/package-lock.json"), None);
        assert_eq!(kind_of("vendor/composer.lock"), None);
        assert_eq!(kind_of("notes.txt"), None);
        assert!(declares_dependencies(
            "package.json",
            br#"{"dependencies":{"a":"1"}}"#
        ));
        assert!(!declares_dependencies("package.json", br#"{"scripts":{}}"#));
        assert!(!declares_dependencies(
            "composer.json",
            br#"{"require":{"php":">=8"}}"#
        ));
        assert!(!declares_dependencies(
            "Cargo.toml",
            b"[package]\nname = \"a\"\n"
        ));
    }

    #[test]
    fn pub_asks_only_for_what_comes_from_the_public_site() {
        let hosted = |name: &str, url: &str| {
            format!(
                "  {name}:\n    dependency: \"direct main\"\n    description:\n      name: {name}\n      sha256: abc\n      url: \"{url}\"\n    source: hosted\n    version: \"1.2.3\"\n"
            )
        };
        let text = [
            "# Generated by pub\npackages:\n".to_owned(),
            hosted("http", "https://pub.dev"),
            hosted("own_kit", "https://pub.example.test"),
            "  side:\n    dependency: \"direct main\"\n    description:\n      path: \"../side\"\n    source: path\n    version: \"0.0.1\"\n".to_owned(),
            "  flutter:\n    dependency: \"direct main\"\n    description: flutter\n    source: sdk\n    version: \"0.0.0\"\n".to_owned(),
            "sdks:\n  dart: \">=3.0.0\"\n".to_owned(),
        ]
        .concat();

        let found = read(Format::Pub, text.as_bytes(), &Registries::default()).unwrap();

        let names: Vec<_> = found.packages.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["http"]);
        assert_eq!(found.skipped.len(), 2);
        assert!(!found.partial);
        assert_eq!(kind_of("app/pubspec.lock"), Some(Kind::Lock(Format::Pub)));
        assert!(read(Format::Pub, b"nothing here", &Registries::default()).is_none());
    }
}
