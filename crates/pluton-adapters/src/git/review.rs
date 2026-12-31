//! La revisión de seguridad antes de subir: claves y archivos que suelen guardarlas en los commits sin subir y en lo
//! que git sigue, flujos de riesgo y los archivos de versiones. Solo mira (nada del repositorio se ejecuta, sin red) y
//! **nunca devuelve una credencial**: se guardan en memoria lo justo para saber si sigue en el archivo.

use std::cmp::Reverse;
use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use pluton_domain::git::lockfiles::{
    self, Declared, Format, Kind, MAX_FILE, MAX_PACKAGES, Registries,
};
use pluton_domain::git::review::{
    Finding, FindingKind, Lockfile, MAX_FINDINGS, PackageEcosystem, Review, ReviewScope,
};
use pluton_domain::git::risks;
use pluton_domain::git::{GitProblem, GitResult};
use pluton_domain::mask;

use super::act::MAX_LISTED;
use super::guard::read_small;
use super::{Call, GitCli};
use crate::github::{secret_file, workflow_facts};

/// Commits sin subir que se miran como mucho.
const MAX_COMMITS: usize = 5000;
/// En cada tanda: así, si se acaba el tiempo, queda lo ya mirado.
const BATCH: usize = 200;
/// Lo que se lee de una vez de parches, coincidencias y archivos.
const MAX_REVIEW: usize = 32 * 1024 * 1024;
/// De parches, entre todas las tandas.
const MAX_PATCHES: usize = 512 * 1024 * 1024;
/// De archivos de versiones, entre todos.
const MAX_LOCKFILES: usize = 32 * 1024 * 1024;
/// Pasado esto no se empieza otra tanda.
const DEADLINE: Duration = Duration::from_secs(20);
/// Para recorrer lo ya subido, que puede ser toda la vida del repositorio.
const HISTORY_DEADLINE: Duration = Duration::from_mins(1);
/// De código propio: por archivo y entre todos.
const MAX_SOURCE: u64 = 1024 * 1024;
const MAX_SOURCES: usize = 256 * 1024 * 1024;
/// Hallazgos distintos que se guardan; los demás solo se cuentan.
const MAX_HITS: usize = 2000;
/// Bytes de rutas en una sola orden.
const ARGUMENTS: usize = 64 * 1024;
const MAX_WORKFLOW: u64 = 512 * 1024;
const MAX_SETTINGS: u64 = 64 * 1024;
const MAX_UNREAD: usize = 200;
/// Acciones sin fijar que se sacan como mucho de un flujo.
const MAX_ACTIONS: usize = 20;
/// En la lista de archivos con claves: queda algo sin mirar o sin decir.
pub(super) const UNSEEN: &str = "…";

/// Plantillas sin valores de verdad. Su contenido se mira igual.
const EXAMPLES: [&str; 6] = [".example", ".sample", ".template", ".dist", ".tmpl", ".tpl"];

fn is_workflow(path: &str) -> bool {
    // GitHub solo ejecuta los que acaban así, en minúsculas.
    path.strip_prefix(".github/workflows/").is_some_and(|name| {
        !name.contains('/') && matches!(name.rsplit_once('.'), Some((_, "yml" | "yaml")))
    })
}

/// Un archivo que, subido, suele llevar credenciales: ni plantillas ni flujos que solo se llaman así.
pub(super) fn committed_secret_file(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    secret_file(path)
        && !EXAMPLES.iter().any(|end| lower.ends_with(end))
        && !is_workflow(path)
        && !ordinary(&lower)
}

/// Lo que en pantalla se tapa por si acaso, pero es normal subir: ajustes, certificados y claves públicas, y código que
/// solo se llama `id_…`. Si el resto del nombre o su carpeta delatan (`secrets.ini`), no es de estos.
fn ordinary(path: &str) -> bool {
    let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
    let Some((stem, extension)) = name.rsplit_once('.').filter(|(stem, _)| !stem.is_empty()) else {
        return false;
    };
    let public = matches!(
        extension,
        "ini" | "properties" | "crt" | "asc" | "gpg" | "pub"
    );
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
            | "c"
            | "h"
            | "cpp"
            | "sql"
            | "md"
            | "css"
            | "html"
            | "svg"
            | "png"
    );
    let stem = if code || extension == "pub" {
        stem.strip_prefix("id_").unwrap_or(stem)
    } else {
        stem
    };
    (public || code) && !secret_file(&format!("{folder}/{stem}.txt"))
}

/// Lo que delata una línea. Sin los ceros, lo escrito en UTF-16 se reconoce igual.
pub(super) fn credentials(line: &[u8]) -> Option<Vec<String>> {
    let plain: Vec<u8> = line.iter().copied().filter(|&byte| byte != 0).collect();
    let text = String::from_utf8_lossy(&plain);
    if !mask::known_credential(&text) {
        return None;
    }
    let mut found: Vec<String> = mask::words(&text)
        .filter(|word| mask::known_credential(word))
        .map(str::to_owned)
        .collect();
    if found.is_empty() {
        // La cabecera de una clave privada.
        found.push(text.trim().to_owned());
    }
    Some(found)
}

/// Superconjunto de lo que reconoce [`mask::known_credential`]: cualquier línea que acepte contiene una de estas marcas.
fn marks() -> impl Iterator<Item = &'static str> {
    mask::PREFIXES.iter().copied().chain(["PRIVATE KEY"])
}

/// Con los ceros que caben entre letras en UTF-16 y UTF-32.
fn pattern() -> String {
    let spelled = |mark: &str| {
        mark.chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() {
                    c.to_string()
                } else {
                    format!("\\{c}")
                }
            })
            .collect::<Vec<_>>()
            .join("\\x00{0,3}")
    };
    marks().map(spelled).collect::<Vec<_>>().join("|")
}

/// El nombre tal como git lo escribe cuando lleva caracteres raros.
fn unquote(text: &[u8]) -> Vec<u8> {
    let Some(inner) = text
        .strip_prefix(b"\"")
        .and_then(|rest| rest.strip_suffix(b"\""))
    else {
        return text.to_vec();
    };
    let mut out = Vec::with_capacity(inner.len());
    let mut bytes = inner.iter().copied();
    while let Some(byte) = bytes.next() {
        if byte != b'\\' {
            out.push(byte);
            continue;
        }
        out.push(match bytes.next() {
            Some(b'a') => 7,
            Some(b'b') => 8,
            Some(b't') => b'\t',
            Some(b'n') => b'\n',
            Some(b'v') => 11,
            Some(b'f') => 12,
            Some(b'r') => b'\r',
            Some(first @ b'0'..=b'7') => bytes.by_ref().take(2).fold(first - b'0', |sum, digit| {
                sum.wrapping_mul(8).wrapping_add(digit.wrapping_sub(b'0'))
            }),
            Some(other) => other,
            None => break,
        });
    }
    out
}

struct Hit {
    kind: FindingKind,
    path: Vec<u8>,
    line: Option<u32>,
    commit: Option<String>,
    only_history: bool,
    detail: Option<String>,
}

/// Uno por clase, archivo y credencial.
#[derive(Default)]
struct Hits {
    found: BTreeMap<(FindingKind, Vec<u8>, Vec<String>), Hit>,
    more: u32,
}

impl Hits {
    fn add(&mut self, key: Vec<String>, hit: Hit) {
        let key = (hit.kind, hit.path.clone(), key);
        let room = self.found.len() < MAX_HITS;
        match self.found.entry(key) {
            Entry::Occupied(mut known) => {
                if hit.commit.is_some() {
                    // El historial llega de nuevo a viejo: se queda el que la añadió.
                    known.insert(hit);
                } else {
                    // En la carpeta: la línea donde está ahora.
                    known.get_mut().line = hit.line;
                }
            }
            Entry::Vacant(free) if room => {
                free.insert(hit);
            }
            Entry::Vacant(_) => self.more = self.more.saturating_add(1),
        }
    }
}

/// El resultado de una mezcla que git no enseña línea a línea (marcado como binario).
struct Mixed {
    commit: String,
    path: Vec<u8>,
    parents: Vec<Vec<u8>>,
    result: Vec<u8>,
}

struct Scan {
    commits: u32,
    hits: Hits,
    complete: bool,
    mixed: Vec<Mixed>,
    /// Lo que tocan esos commits.
    touched: HashSet<Vec<u8>>,
}

/// Lo que se sube y adónde.
#[derive(Clone, Copy)]
struct Outgoing<'a> {
    /// El commit o la etiqueta, por su identificador: `HEAD` puede moverse o ser también un archivo.
    from: &'a str,
    /// `None`, cualquier remoto.
    remote: Option<&'a str>,
    /// Al revés: lo que ya está en los remotos.
    published: bool,
    cancel: Option<&'a AtomicBool>,
}

impl Scan {
    fn new() -> Self {
        Self {
            commits: 0,
            hits: Hits::default(),
            complete: true,
            mixed: Vec::new(),
            touched: HashSet::new(),
        }
    }

    /// Una entrada de `log --raw`: `:modos… objetos… estado<TAB>ruta`.
    /// Con varios padres devuelve la ruta y los objetos: los de los padres y, al final, el que queda.
    fn entry(&mut self, line: &[u8], commit: &str) -> Option<(Vec<u8>, Vec<Vec<u8>>)> {
        let parents = line.iter().take_while(|&&byte| byte == b':').count();
        let tab = line.iter().position(|&byte| byte == b'\t')?;
        let mut fields = line[parents..tab].split(|&byte| byte == b' ');
        let mode = fields.clone().nth(parents);
        let objects: Vec<Vec<u8>> = fields
            .clone()
            .skip(parents + 1)
            .take(parents + 1)
            .map(<[u8]>::to_vec)
            .collect();
        let status = fields.next_back().unwrap_or_default();
        // Borrado o submódulo: no añade nada.
        if status.iter().all(|&letter| letter == b'D') || mode == Some(b"160000") {
            return None;
        }
        let path = unquote(&line[tab + 1..]);
        self.touched.insert(path.clone());
        if committed_secret_file(&String::from_utf8_lossy(&path)) {
            self.hits.add(
                Vec::new(),
                Hit {
                    kind: FindingKind::SensitiveFile,
                    path: path.clone(),
                    line: None,
                    commit: Some(commit.to_owned()),
                    only_history: false,
                    detail: None,
                },
            );
        }
        (parents > 1).then_some((path, objects))
    }

    /// La salida de `log --raw -p` con `\x01sha` delante de cada commit. En las mezclas (diferencia combinada) solo
    /// cuenta lo que no viene de ningún padre.
    fn log(&mut self, output: &[u8]) {
        let mut commit = String::new();
        let mut path: Option<Vec<u8>> = None;
        // Columnas de marcas del bloque abierto (una por padre); 0, en la cabecera.
        let mut columns = 0;
        let mut number = 0_u32;
        // De una mezcla: los objetos de cada ruta, y la del bloque abierto.
        let mut merged: HashMap<Vec<u8>, Vec<Vec<u8>>> = HashMap::new();
        let mut combined: Option<Vec<u8>> = None;
        for line in output.split(|&byte| byte == b'\n') {
            if let Some(sha) = line.strip_prefix(b"\x01") {
                commit = String::from_utf8_lossy(sha).into_owned();
                self.commits = self.commits.saturating_add(1);
                (path, columns, combined) = (None, 0, None);
                merged.clear();
            } else if line.starts_with(b"diff --") {
                (path, columns) = (None, 0);
                combined = [&b"diff --cc "[..], b"diff --combined "]
                    .iter()
                    .find_map(|start| line.strip_prefix(*start))
                    .map(unquote);
            } else if line.starts_with(b"@@") {
                columns = line.iter().take_while(|&&byte| byte == b'@').count() - 1;
                number = line
                    .split(|&byte| byte == b' ')
                    .find_map(|word| word.strip_prefix(b"+"))
                    .and_then(|range| {
                        let start = range.split(|&byte| byte == b',').next()?;
                        std::str::from_utf8(start).ok()?.parse().ok()
                    })
                    .unwrap_or(1);
            } else if columns == 0 {
                if line.starts_with(b":") {
                    merged.extend(self.entry(line, &commit));
                } else if line.starts_with(b"Binary files ") {
                    let objects = combined.as_ref().and_then(|path| merged.remove(path));
                    match (combined.take(), objects) {
                        (Some(path), Some(mut parents)) if self.mixed.len() < MAX_HITS => {
                            let result = parents.pop().unwrap_or_default();
                            self.mixed.push(Mixed {
                                commit: commit.clone(),
                                path,
                                parents,
                                result,
                            });
                        }
                        _ => self.complete = false,
                    }
                } else if let Some(name) = line.strip_prefix(b"+++ ") {
                    let name = unquote(name.strip_suffix(b"\t").unwrap_or(name));
                    path = name.strip_prefix(b"b/").map(<[u8]>::to_vec);
                }
            } else if let Some(marks) = line.get(..columns)
                && marks.iter().all(|&mark| matches!(mark, b'+' | b'-' | b' '))
                && !marks.contains(&b'-')
            {
                let added = marks.iter().all(|&mark| mark == b'+');
                if added
                    && let Some(path) = &path
                    && let Some(found) = credentials(&line[columns..])
                {
                    self.hits.add(
                        found,
                        Hit {
                            kind: FindingKind::Secret,
                            path: path.clone(),
                            line: Some(number),
                            commit: Some(commit.clone()),
                            only_history: false,
                            detail: None,
                        },
                    );
                }
                number = number.saturating_add(1);
            }
        }
    }
}

/// Lo que git sigue: modo y ruta.
struct Tracked {
    mode: Vec<u8>,
    path: Vec<u8>,
}

impl Tracked {
    fn is_file(&self) -> bool {
        self.mode.starts_with(b"100")
    }
}

impl GitCli {
    /// Los commits que el remoto aún no tiene. Lo que no se pueda mirar deja la revisión incompleta, pero no impide
    /// mirar el resto.
    fn outgoing(&self, repo: &Path, what: Outgoing<'_>) -> GitResult<Scan> {
        let mut scan = Scan::new();
        let started = Instant::now();
        let max = format!("--max-count={}", MAX_COMMITS + 1);
        let remotes = what.remote.map_or_else(
            || "--remotes".to_owned(),
            |name| format!("--remotes={name}"),
        );
        let mut args = vec!["--no-replace-objects", "rev-list", &max];
        if what.published {
            args.push(&remotes);
        } else {
            args.extend_from_slice(&[what.from, "--not", &remotes]);
        }
        args.push("--");
        let deadline = if what.published {
            HISTORY_DEADLINE
        } else {
            DEADLINE
        };
        let run = |call: Call<'_>| match what.cancel {
            Some(cancel) => self.read(call.cancel(cancel)),
            None => self.read(call),
        };
        let listed = match run(Call::new(repo, args)) {
            Ok(listed) => listed,
            Err(failure) if failure.problem == GitProblem::Cancelled => return Err(failure),
            Err(_) => {
                scan.complete = false;
                return Ok(scan);
            }
        };
        let mut shas: Vec<&[u8]> = listed
            .stdout
            .split(|&byte| byte == b'\n')
            .filter(|sha| !sha.is_empty())
            .collect();
        if shas.len() > MAX_COMMITS {
            shas.truncate(MAX_COMMITS);
            scan.complete = false;
        }
        let mut read = 0;
        let mut pending: Vec<&[&[u8]]> = shas.chunks(BATCH).rev().collect();
        while let Some(batch) = pending.pop() {
            if read > MAX_PATCHES || started.elapsed() > deadline {
                scan.complete = false;
                break;
            }
            let args = [
                "--no-replace-objects",
                "log",
                "--no-walk=unsorted",
                "--stdin",
                "--format=%x01%H",
                "--root",
                "--raw",
                "--no-abbrev",
                "-p",
                "-U0",
                "--diff-merges=combined",
                "--no-renames",
                "--no-relative",
                "--no-ext-diff",
                "--no-textconv",
                // También lo marcado como binario (`-diff`, UTF-16).
                "--text",
                "--submodule=short",
                "--no-color",
                "--src-prefix=a/",
                "--dst-prefix=b/",
            ];
            let mut input = batch.join(&b'\n');
            input.push(b'\n');
            let answer = run(Call::new(repo, args).input(input).cap(MAX_REVIEW));
            let whole = matches!(&answer, Ok(output) if !output.truncated);
            read += answer.as_ref().map_or(0, |output| output.stdout.len());
            match answer {
                Err(failure) if failure.problem == GitProblem::Cancelled => return Err(failure),
                Err(failure) if failure.problem == GitProblem::TimedOut => {
                    scan.complete = false;
                    break;
                }
                // Uno enorme, o al que le falta algo, no se lleva por delante a los demás.
                _ if !whole && batch.len() > 1 => {
                    let (newer, older) = batch.split_at(batch.len() / 2);
                    pending.extend([older, newer]);
                }
                Ok(output) => {
                    scan.log(&output.stdout);
                    scan.complete &= whole;
                }
                Err(_) => scan.complete = false,
            }
        }
        self.mixed(repo, &mut scan);
        Ok(scan)
    }

    /// Lo que una mezcla añade a un archivo marcado como binario: lo que lleva el resultado y ningún padre.
    fn mixed(&self, repo: &Path, scan: &mut Scan) {
        let mixed = std::mem::take(&mut scan.mixed);
        if mixed.is_empty() {
            return;
        }
        let absent = |object: &[u8]| object.iter().all(|&digit| digit == b'0');
        let wanted: BTreeSet<&[u8]> = mixed
            .iter()
            .flat_map(|each| each.parents.iter().chain([&each.result]))
            .map(Vec::as_slice)
            .filter(|object| !absent(object))
            .collect();
        let held = self.held(repo, &wanted);
        for each in mixed {
            let Some(result) = held.get(each.result.as_slice()) else {
                scan.complete = false;
                continue;
            };
            let parents = || {
                let known = each.parents.iter().filter(|object| !absent(object));
                known.filter_map(|object| held.get(object.as_slice()))
            };
            for token in result {
                if !parents().any(|parent| parent.contains(token)) {
                    scan.hits.add(
                        vec![token.clone()],
                        Hit {
                            kind: FindingKind::Secret,
                            path: each.path.clone(),
                            line: None,
                            commit: Some(each.commit.clone()),
                            only_history: false,
                            detail: None,
                        },
                    );
                }
            }
        }
    }

    /// Las credenciales que lleva cada objeto. Los que no se han podido leer enteros no salen.
    fn held(&self, repo: &Path, objects: &BTreeSet<&[u8]>) -> HashMap<Vec<u8>, HashSet<String>> {
        let mut held = HashMap::new();
        if objects.is_empty() {
            return held;
        }
        let mut input = Vec::new();
        for object in objects {
            input.extend_from_slice(object);
            input.push(b'\n');
        }
        let args = ["--no-replace-objects", "cat-file", "--batch"];
        // Aunque acabe mal por uno que falta, vale lo que dio de los demás.
        let Ok(output) = self.look(Call::new(repo, args).input(input).cap(MAX_REVIEW)) else {
            return held;
        };
        let mut rest = output.stdout.as_slice();
        // `<objeto> blob <tamaño>\n<contenido>\n`, o `<objeto> missing\n`.
        while let Some(end) = rest.iter().position(|&byte| byte == b'\n') {
            let header = String::from_utf8_lossy(&rest[..end]).into_owned();
            let mut words = header.split(' ');
            let object = words.next().unwrap_or_default().as_bytes().to_vec();
            let Some(size) = words.nth(1).and_then(|size| size.parse::<usize>().ok()) else {
                rest = &rest[end + 1..];
                continue;
            };
            let Some(body) = rest.get(end + 1..end + 1 + size) else {
                break;
            };
            let tokens = body
                .split(|&byte| byte == b'\n')
                .filter_map(credentials)
                .flatten()
                .collect();
            held.insert(object, tokens);
            rest = rest.get(end + 2 + size..).unwrap_or_default();
        }
        held
    }

    /// Lo que pararía la subida de `from` a `remote`: rutas tapadas, sin repetir, y [`UNSEEN`] si ha quedado algo por
    /// mirar.
    pub(super) fn unpushable(
        &self,
        repo: &Path,
        from: &str,
        remote: &str,
        cancel: &AtomicBool,
    ) -> GitResult<Vec<String>> {
        let scan = self.outgoing(
            repo,
            Outgoing {
                from,
                remote: Some(remote),
                published: false,
                cancel: Some(cancel),
            },
        )?;
        let paths: BTreeSet<String> = scan
            .hits
            .found
            .values()
            .filter(|hit| hit.kind.stops_push())
            .map(|hit| mask::path(&String::from_utf8_lossy(&hit.path)))
            .collect();
        let mut paths: Vec<String> = paths.into_iter().collect();
        let more = paths.len() > MAX_LISTED;
        paths.truncate(MAX_LISTED);
        if more || !scan.complete {
            paths.push(UNSEEN.to_owned());
        }
        Ok(paths)
    }

    /// Marca lo que ya no está en la versión de `HEAD` de su archivo.
    fn mark_history(&self, repo: &Path, hits: &mut Hits) -> GitResult<()> {
        if hits.found.values().all(|hit| hit.commit.is_none()) {
            return Ok(());
        }
        let paths: BTreeSet<&[u8]> = hits
            .found
            .values()
            .filter(|hit| hit.commit.is_some())
            .map(|hit| hit.path.as_slice())
            .collect();
        let paths: Vec<&[u8]> = paths.into_iter().collect();
        // Ruta → objeto en `HEAD`.
        let mut at_head: HashMap<Vec<u8>, Vec<u8>> = HashMap::new();
        let mut from = 0;
        while from < paths.len() {
            let mut size = 0;
            let mut args: Vec<OsString> = ["--literal-pathspecs", "ls-tree", "-z", "HEAD", "--"]
                .map(OsString::from)
                .to_vec();
            while from < paths.len() && size < ARGUMENTS {
                size += paths[from].len() + 1;
                args.push(OsString::from_vec(paths[from].to_vec()));
                from += 1;
            }
            let listed = self.read(Call::new(repo, args))?;
            for record in listed.stdout.split(|&byte| byte == 0) {
                let Some(tab) = record.iter().position(|&byte| byte == b'\t') else {
                    continue;
                };
                if let Some(object) = record[..tab].rsplit(|&byte| byte == b' ').next() {
                    at_head.insert(record[tab + 1..].to_vec(), object.to_vec());
                }
            }
        }
        let wanted: BTreeSet<&[u8]> = hits
            .found
            .values()
            .filter(|hit| hit.commit.is_some() && hit.kind == FindingKind::Secret)
            .filter_map(|hit| at_head.get(&hit.path))
            .map(Vec::as_slice)
            .collect();
        // Una vez por archivo, y no una por hallazgo.
        let contents = self.held(repo, &wanted);
        for ((kind, path, tokens), hit) in &mut hits.found {
            if hit.commit.is_none() {
                continue;
            }
            hit.only_history = match (at_head.get(path), kind) {
                (None, _) => true,
                (Some(object), FindingKind::Secret) => contents
                    .get(object)
                    .is_some_and(|held| !tokens.iter().any(|token| held.contains(token))),
                _ => false,
            };
        }
        Ok(())
    }

    fn tracked(&self, repo: &Path) -> GitResult<(Vec<Tracked>, bool)> {
        let output = self.read(Call::new(repo, ["ls-files", "-z", "-s"]))?;
        let mut files: Vec<Tracked> = output
            .stdout
            .split(|&byte| byte == 0)
            .filter_map(|record| {
                let tab = record.iter().position(|&byte| byte == b'\t')?;
                let mode = record[..tab].split(|&byte| byte == b' ').next()?;
                Some(Tracked {
                    mode: mode.to_vec(),
                    path: record[tab + 1..].to_vec(),
                })
            })
            .collect();
        // Con un conflicto, la misma ruta sale varias veces.
        files.dedup_by(|a, b| a.path == b.path);
        Ok((files, output.truncated))
    }

    /// Que git no tenga archivos que da por buenos sin mirar (`assume-unchanged`) o que no están en la carpeta
    /// (dispersa, `skip-worktree`): esos no se buscan.
    fn all_present(&self, repo: &Path) -> GitResult<bool> {
        let listed = self.read(Call::new(repo, ["ls-files", "-z", "-v"]))?;
        Ok(!listed.truncated
            && listed
                .stdout
                .split(|&byte| byte == 0)
                .filter_map(|record| record.first())
                .all(|tag| tag.is_ascii_uppercase() && *tag != b'S'))
    }

    /// Las credenciales de los archivos seguidos tal como están en la carpeta. `git grep` descarta deprisa; cada línea
    /// la confirma [`mask::known_credential`].
    fn folder_secrets(&self, repo: &Path, scan: &mut Scan) -> GitResult<()> {
        let pattern = pattern();
        let grep = |how: &[&str]| {
            let mut args = vec![
                "grep",
                "--no-color",
                "--no-column",
                "--no-textconv",
                "--no-recurse-submodules",
                "--full-name",
                "-n",
                "-z",
                "--text",
            ];
            args.extend_from_slice(how);
            // Byte a byte: los archivos no tienen por qué ser UTF-8.
            self.look(Call::new(repo, args).env("LC_ALL", "C").cap(MAX_REVIEW))
        };
        let mut output = grep(&["-P", "-e", &pattern])?;
        if !matches!(output.code, Some(0 | 1)) {
            // Un git sin PCRE: sin UTF-16, y se dice.
            let fixed: Vec<&str> = std::iter::once("-F")
                .chain(marks().flat_map(|mark| ["-e", mark]))
                .collect();
            output = grep(&fixed)?;
            scan.complete = false;
            if !matches!(output.code, Some(0 | 1)) {
                return Err(self.failure(&output));
            }
        }
        // Con quejas (sin permiso de lectura, por ejemplo) hay archivos sin mirar.
        scan.complete &= !output.truncated && output.stderr.is_empty();
        let mut rest = output.stdout.as_slice();
        // `ruta\0línea\0contenido\n`; el contenido puede llevar ceros.
        let take = |rest: &mut &[u8], end: u8| {
            let at = rest.iter().position(|&byte| byte == end)?;
            let taken = rest[..at].to_vec();
            *rest = &rest[at + 1..];
            Some(taken)
        };
        while let (Some(path), Some(number)) = (take(&mut rest, 0), take(&mut rest, 0)) {
            let content =
                take(&mut rest, b'\n').unwrap_or_else(|| std::mem::take(&mut rest).to_vec());
            if let Some(found) = credentials(&content) {
                scan.hits.add(
                    found,
                    Hit {
                        kind: FindingKind::Secret,
                        path,
                        line: std::str::from_utf8(&number)
                            .ok()
                            .and_then(|number| number.parse().ok()),
                        commit: None,
                        only_history: false,
                        detail: None,
                    },
                );
            }
        }
        Ok(())
    }

    /// Un archivo seguido de la carpeta, si es normal y no sale del repositorio.
    fn worktree_file(repo: &Path, path: &[u8], max: u64) -> Option<Vec<u8>> {
        let relative = Path::new(OsStr::from_bytes(path));
        let file = repo.join(relative);
        let plain = std::fs::symlink_metadata(&file).is_ok_and(|found| found.is_file());
        let text = String::from_utf8_lossy(path);
        (plain && Self::inside(repo, &text))
            .then(|| read_small(&file, max))
            .flatten()
    }

    /// Lo que se reconoce leyendo el código tal como está en la carpeta. Con `only`, solo esos archivos.
    fn sources(repo: &Path, files: &[Tracked], only: Option<&HashSet<Vec<u8>>>, scan: &mut Scan) {
        let started = Instant::now();
        let mut read = 0;
        for file in files.iter().filter(|file| file.is_file()) {
            let name = String::from_utf8_lossy(&file.path);
            if only.is_some_and(|only| !only.contains(&file.path)) || !risks::readable(&name) {
                continue;
            }
            if read > MAX_SOURCES || started.elapsed() > DEADLINE {
                scan.complete = false;
                return;
            }
            let Some(bytes) = Self::worktree_file(repo, &file.path, MAX_SOURCE) else {
                // Borrado o un enlace no cuenta; enorme o ilegible queda sin mirar.
                let there = std::fs::symlink_metadata(repo.join(OsStr::from_bytes(&file.path)));
                scan.complete &= !there.is_ok_and(|found| found.is_file());
                continue;
            };
            read += bytes.len();
            let found = risks::risks(&name, &String::from_utf8_lossy(&bytes));
            scan.complete &= found.len() < risks::MAX_PER_FILE;
            for risk in found {
                scan.hits.add(
                    vec![format!("{}:{}", risk.line.unwrap_or_default(), risk.mark)],
                    Hit {
                        kind: risk.kind,
                        path: file.path.clone(),
                        line: risk.line,
                        commit: None,
                        only_history: false,
                        detail: Some(risk.mark.to_owned()),
                    },
                );
            }
        }
    }

    /// Lo que ya se subió, aunque luego se borrara: quien clonó el repositorio lo tiene.
    fn published(&self, repo: &Path, scan: &mut Scan) -> GitResult<()> {
        let what = Outgoing {
            from: "",
            remote: None,
            published: true,
            cancel: None,
        };
        let mut old = self.outgoing(repo, what)?;
        if self.mark_history(repo, &mut old.hits).is_err() {
            old.complete = false;
        }
        scan.complete &= old.complete;
        scan.commits = scan.commits.saturating_add(old.commits);
        scan.hits.more = scan.hits.more.saturating_add(old.hits.more);
        for ((_, _, tokens), mut hit) in old.hits.found {
            hit.kind = match hit.kind {
                FindingKind::Secret => FindingKind::LeakedSecret,
                _ => FindingKind::LeakedFile,
            };
            scan.hits.add(tokens, hit);
        }
        Ok(())
    }

    fn workflows(repo: &Path, files: &[Tracked], only: Option<&HashSet<Vec<u8>>>, scan: &mut Scan) {
        for file in files.iter().filter(|file| file.is_file()) {
            if only.is_some_and(|only| !only.contains(&file.path)) {
                continue;
            }
            let name = String::from_utf8_lossy(&file.path);
            if !is_workflow(&name) || std::fs::symlink_metadata(repo.join(&*name)).is_err() {
                continue;
            }
            let bytes = Self::worktree_file(repo, &file.path, MAX_WORKFLOW);
            let facts = workflow_facts(&name, "", bytes.as_deref());
            if !facts.readable {
                scan.complete = false;
                continue;
            }
            scan.complete &= facts.unpinned.len() < MAX_ACTIONS;
            let mut add = |kind, detail: Option<String>| {
                scan.hits.add(
                    detail.clone().into_iter().collect(),
                    Hit {
                        kind,
                        path: file.path.clone(),
                        line: None,
                        commit: None,
                        only_history: false,
                        detail,
                    },
                );
            };
            if facts.runs_untrusted_code {
                add(FindingKind::UntrustedCode, None);
            }
            if !facts.limits_permissions {
                add(FindingKind::BroadPermissions, None);
            }
            for action in facts.unpinned {
                let shown = if mask::known_credential(&action) {
                    mask::MASK.to_owned()
                } else {
                    mask::path(&action)
                };
                add(FindingKind::UnpinnedAction, Some(shown));
            }
        }
    }

    /// Los registros que la persona y el repositorio tienen puestos. De esos archivos solo se leen las direcciones.
    fn own_registries(&self) -> Registries {
        let mut registries = Registries::default();
        for name in ["GOPRIVATE", "GONOPROXY", "GONOSUMDB"] {
            if let Some(value) = self.env.iter().find(|(key, _)| key == name) {
                registries.go_private(&value.1.to_string_lossy());
            }
        }
        for (name, value) in &self.env {
            let value = value.to_string_lossy();
            match name.to_string_lossy().to_ascii_lowercase().as_str() {
                "npm_config_registry" | "yarn_npm_registry_server" | "yarn_registry" => {
                    registries.npm_registry(&value);
                }
                "pip_index_url" | "pip_extra_index_url" | "pip_find_links" => {
                    registries.pip_index(&value);
                }
                _ => {}
            }
        }
        for (path, npm) in [("/etc/pip.conf", false), ("/etc/npmrc", true)] {
            if let Some(bytes) = read_small(Path::new(path), MAX_SETTINGS) {
                let text = String::from_utf8_lossy(&bytes);
                if npm {
                    registries.npmrc(&text);
                } else {
                    registries.pip_conf(&text);
                }
            }
        }
        let Some(home) = self.home.as_deref() else {
            return registries;
        };
        let read = |path: &str| {
            read_small(&home.join(path), MAX_SETTINGS)
                .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
        };
        if let Some(text) = read(".npmrc") {
            registries.npmrc(&text);
        }
        if let Some(text) = read(".yarnrc.yml") {
            registries.yarnrc(&text);
        }
        for path in [".pip/pip.conf", ".config/pip/pip.conf"] {
            if let Some(text) = read(path) {
                registries.pip_conf(&text);
            }
        }
        for path in [".nuget/NuGet/NuGet.Config", ".config/NuGet/NuGet.Config"] {
            if let Some(text) = read(path) {
                registries.nuget_config(&text);
            }
        }
        for line in read(".config/go/env").unwrap_or_default().lines() {
            if let Some(("GOPRIVATE" | "GONOPROXY" | "GONOSUMDB", value)) = line.split_once('=') {
                registries.go_private(value);
            }
        }
        registries
    }

    /// Los de la carpeta de un archivo y las de encima, hasta la raíz del repositorio.
    fn registries_for(repo: &Path, path: &str, mut registries: Registries) -> Registries {
        let mut folder = path.rsplit_once('/').map_or("", |(folder, _)| folder);
        loop {
            let read = |name: &str| {
                let relative = if folder.is_empty() {
                    name.to_owned()
                } else {
                    format!("{folder}/{name}")
                };
                Self::worktree_file(repo, relative.as_bytes(), MAX_SETTINGS)
                    .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
            };
            if let Some(text) = read(".npmrc") {
                registries.npmrc(&text);
            }
            for name in [".yarnrc.yml", "pnpm-workspace.yaml"] {
                if let Some(text) = read(name) {
                    registries.yarnrc(&text);
                }
            }
            for name in ["nuget.config", "NuGet.config", "NuGet.Config"] {
                if let Some(text) = read(name) {
                    registries.nuget_config(&text);
                }
            }
            if folder.is_empty() {
                return registries;
            }
            folder = folder.rsplit_once('/').map_or("", |(parent, _)| parent);
        }
    }

    /// Los archivos de versiones seguidos, lo que declaran y lo que se queda sin mirar.
    fn dependencies(
        &self,
        repo: &Path,
        files: &[Tracked],
    ) -> (Vec<Lockfile>, Vec<String>, Declared) {
        let mut lockfiles = Vec::new();
        let mut unread = BTreeSet::new();
        let mut declared = Declared {
            complete: true,
            ..Declared::default()
        };
        let mut skipped = BTreeSet::new();
        // Carpetas con versiones exactas de cada ecosistema.
        let mut covered: BTreeSet<(PackageEcosystem, String)> = BTreeSet::new();
        let mut manifests = Vec::new();
        let mut own = self.own_registries();
        let folder = |path: &str| {
            path.rsplit_once('/')
                .map_or(String::new(), |(folder, _)| folder.to_owned())
        };
        // Los de requisitos se incluyen unos a otros: un índice propio en uno vale para todos.
        for file in files.iter().filter(|file| file.is_file()) {
            if let Ok(path) = std::str::from_utf8(&file.path)
                && lockfiles::kind_of(path) == Some(Kind::Lock(Format::Requirements))
                && let Some(bytes) = Self::worktree_file(repo, &file.path, MAX_FILE)
            {
                own.requirements(&String::from_utf8_lossy(&bytes), Some(&folder(path)));
            }
        }
        let mut left = MAX_LOCKFILES;
        for file in files.iter().filter(|file| file.is_file()) {
            let Ok(path) = std::str::from_utf8(&file.path) else {
                continue;
            };
            let Some(kind) = lockfiles::kind_of(path) else {
                continue;
            };
            // Borrado en la carpeta: no está.
            if std::fs::symlink_metadata(repo.join(path)).is_err() {
                continue;
            }
            match kind {
                Kind::Unsupported => {
                    unread.insert(mask::path(path));
                    declared.complete = false;
                }
                Kind::Manifest(ecosystem) => manifests.push((ecosystem, path)),
                Kind::Lock(format) => {
                    let registries = Self::registries_for(repo, path, own.clone());
                    // Más grande que el tope: queda como no leído.
                    let max = MAX_FILE.min(left as u64);
                    let contents = Self::worktree_file(repo, &file.path, max).and_then(|bytes| {
                        left = left.saturating_sub(bytes.len());
                        lockfiles::read(format, &bytes, &registries)
                    });
                    let Some(contents) = contents else {
                        unread.insert(mask::path(path));
                        declared.complete = false;
                        continue;
                    };
                    covered.insert((format.ecosystem(), folder(path)));
                    // A medias: se cuenta lo leído y se dice que falta.
                    if contents.partial || contents.truncated {
                        declared.complete = false;
                        unread.insert(mask::path(path));
                    }
                    lockfiles.push(Lockfile {
                        path: mask::path(path),
                        ecosystem: format.ecosystem(),
                        packages: u32::try_from(contents.packages.len()).unwrap_or(u32::MAX),
                    });
                    skipped.extend(contents.skipped);
                    let shown = mask::path(path);
                    for package in contents.packages {
                        if declared.packages.len() >= MAX_PACKAGES
                            && !declared.packages.contains_key(&package)
                        {
                            declared.complete = false;
                            continue;
                        }
                        declared
                            .packages
                            .entry(package)
                            .or_default()
                            .insert(shown.clone());
                    }
                }
            }
        }
        for (ecosystem, path) in manifests {
            let mut at = folder(path);
            let found = loop {
                if covered.contains(&(ecosystem, at.clone())) {
                    break true;
                }
                if at.is_empty() {
                    break false;
                }
                at = folder(&at);
            };
            if !found
                && Self::worktree_file(repo, path.as_bytes(), MAX_FILE)
                    .is_none_or(|bytes| lockfiles::declares_dependencies(path, &bytes))
            {
                unread.insert(mask::path(path));
            }
        }
        declared.skipped = u32::try_from(skipped.len()).unwrap_or(u32::MAX);
        let unread = unread.into_iter().take(MAX_UNREAD).collect();
        (lockfiles, unread, declared)
    }

    pub(super) fn read_review(&self, repo: &Path, scope: ReviewScope) -> GitResult<Review> {
        let mut scan = match self.head(repo)? {
            Some(head) => {
                let config = self.config(repo)?;
                let branch = self.current_branch(repo)?;
                // Al que subiría el botón; sin remoto, cualquiera que se conozca.
                let remote = Self::push_remote(&config, branch.as_deref()).ok();
                let what = Outgoing {
                    from: &head,
                    remote: remote.as_deref(),
                    published: false,
                    cancel: None,
                };
                self.outgoing(repo, what)?
            }
            None => Scan::new(),
        };
        if self.mark_history(repo, &mut scan.hits).is_err() {
            scan.complete = false;
        }
        let (files, truncated) = self.tracked(repo)?;
        scan.complete &= !truncated;
        // Antes de subir, solo lo que tocan esos commits; si no, todo.
        let touched = std::mem::take(&mut scan.touched);
        let only = (scope == ReviewScope::Outgoing).then_some(&touched);
        // Las claves van antes que los avisos: si se llena la lista, no son lo que se queda fuera.
        if scope != ReviewScope::Outgoing {
            self.folder_secrets(repo, &mut scan)?;
            scan.complete &= self.all_present(repo)?;
            for file in files.iter().filter(|file| file.mode != b"160000") {
                if committed_secret_file(&String::from_utf8_lossy(&file.path)) {
                    scan.hits.add(
                        Vec::new(),
                        Hit {
                            kind: FindingKind::SensitiveFile,
                            path: file.path.clone(),
                            line: None,
                            commit: None,
                            only_history: false,
                            detail: None,
                        },
                    );
                }
            }
        }
        if scope == ReviewScope::History {
            self.published(repo, &mut scan)?;
        }
        Self::workflows(repo, &files, only, &mut scan);
        Self::sources(repo, &files, only, &mut scan);
        let (lockfiles, unread, _) = self.dependencies(repo, &files);
        let mut findings: Vec<Finding> = scan
            .hits
            .found
            .into_values()
            .map(|hit| Finding {
                kind: hit.kind,
                path: mask::path(&String::from_utf8_lossy(&hit.path)),
                line: hit.line,
                commit: hit.commit,
                only_history: hit.only_history,
                detail: hit.detail,
            })
            .collect();
        findings.sort_by(|a, b| {
            (
                Reverse(a.kind.severity()),
                !a.kind.is_credential(),
                &a.path,
                a.line,
                a.kind,
                &a.detail,
            )
                .cmp(&(
                    Reverse(b.kind.severity()),
                    !b.kind.is_credential(),
                    &b.path,
                    b.line,
                    b.kind,
                    &b.detail,
                ))
        });
        let extra = findings.len().saturating_sub(MAX_FINDINGS);
        findings.truncate(MAX_FINDINGS);
        Ok(Review {
            commits: scan.commits,
            findings,
            more: scan
                .hits
                .more
                .saturating_add(u32::try_from(extra).unwrap_or(u32::MAX)),
            complete: scan.complete,
            lockfiles,
            unread,
        })
    }

    pub(super) fn read_packages(&self, repo: &Path) -> GitResult<Declared> {
        let (files, truncated) = self.tracked(repo)?;
        let (_, _, mut declared) = self.dependencies(repo, &files);
        declared.complete &= !truncated;
        Ok(declared)
    }
}

#[cfg(test)]
mod tests {
    use super::{committed_secret_file, marks, pattern, unquote};

    #[test]
    fn quoted_names_are_read_back() {
        assert_eq!(
            unquote(br#""a\tb\n\"c\\\303\261""#),
            "a\tb\n\"c\\ñ".as_bytes()
        );
        assert_eq!(unquote(b"plain name"), b"plain name");
    }

    #[test]
    fn templates_and_workflows_are_not_secret_files() {
        for path in [
            ".env",
            "a/.env.production",
            "secrets/x",
            "config/secrets.yaml",
            "id_rsa",
            "server.pem",
            "secrets.ini",
            "secrets/app.properties",
            ".env.ini",
        ] {
            assert!(committed_secret_file(path), "{path}");
        }
        for path in [
            ".env.example",
            "a/.env.sample",
            ".env.template",
            "secrets.yaml.dist",
            ".github/workflows/secret-scan.yml",
            "php.ini",
            "gradle.properties",
            "certs/ca.crt",
            "id_ed25519.pub",
            "src/id_utils.py",
        ] {
            assert!(!committed_secret_file(path), "{path}");
        }
    }

    #[test]
    fn every_mark_is_part_of_the_prefilter() {
        let spelled = pattern().replace("\\x00{0,3}", "").replace('\\', "");
        assert_eq!(
            spelled.split('|').collect::<Vec<_>>(),
            marks().collect::<Vec<_>>()
        );
    }
}
