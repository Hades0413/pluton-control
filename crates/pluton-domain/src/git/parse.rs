//! Analizadores de la salida de git. Trabajan sobre bytes: un contenido que no es UTF-8 no rompe nada.

use super::{FileState, GitFile, LocalBranch, RemoteBranch, Stash, Tag};

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// Una ruta o un nombre tal cual, salvo los controles (y lo que cambia el orden de lo que se ve), que salen como `\u{fffd}`:
/// así no engañan, y una acción sobre ese texto no encuentra el archivo en vez de tocar otro.
fn visible(bytes: &[u8]) -> String {
    text(bytes)
        .chars()
        .map(|c| {
            if c.is_control() || crate::log::is_direction_or_separator(c) {
                '\u{fffd}'
            } else {
                c
            }
        })
        .collect()
}

/// `status --porcelain=v2 -z --branch --show-stash`.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Status {
    pub head: Option<String>,
    pub branch: Option<String>,
    pub upstream: Option<String>,
    pub ahead: u32,
    pub behind: u32,
    pub staged: Vec<GitFile>,
    pub unstaged: Vec<GitFile>,
    pub conflicts: Vec<GitFile>,
    pub changed: u32,
    /// Cuántos cambios guardados aparte hay.
    pub stashes: u32,
    pub truncated: bool,
}

fn state_of(code: u8) -> Option<FileState> {
    match code {
        b'A' | b'C' => Some(FileState::Added),
        b'M' => Some(FileState::Modified),
        b'D' => Some(FileState::Deleted),
        b'R' => Some(FileState::Renamed),
        b'T' => Some(FileState::TypeChanged),
        _ => None,
    }
}

fn file(path: &[u8], previous: Option<&[u8]>, status: FileState) -> GitFile {
    GitFile {
        path: visible(path),
        previous_path: previous.map(visible),
        status,
        sensitive: false,
    }
}

/// `max` es cuántos archivos de cada lista se guardan; los contadores siguen.
#[must_use]
pub fn status(output: &[u8], max: usize) -> Status {
    let mut found = Status::default();
    let mut records = output.split(|&byte| byte == 0);
    while let Some(record) = records.next() {
        match record.first() {
            Some(b'#') => header(&visible(record), &mut found),
            Some(b'?') => {
                found.changed = found.changed.saturating_add(1);
                if let Some(path) = record.get(2..) {
                    let each = file(path, None, FileState::Untracked);
                    push(&mut found.unstaged, each, max, &mut found.truncated);
                }
            }
            Some(&kind @ (b'1' | b'2' | b'u')) => {
                let fields = match kind {
                    b'1' => 9,
                    b'2' => 10,
                    _ => 11,
                };
                let parts: Vec<&[u8]> = record.splitn(fields, |&byte| byte == b' ').collect();
                // El origen de un renombrado va en el registro siguiente.
                let previous = (kind == b'2').then(|| records.next()).flatten();
                let (Some(&xy), Some(&path)) = (parts.get(1), parts.get(fields - 1)) else {
                    continue;
                };
                found.changed = found.changed.saturating_add(1);
                if kind == b'u' {
                    let each = file(path, None, FileState::Conflicted);
                    push(&mut found.conflicts, each, max, &mut found.truncated);
                    continue;
                }
                if let Some(state) = xy.first().copied().and_then(state_of) {
                    let each = file(path, previous, state);
                    push(&mut found.staged, each, max, &mut found.truncated);
                }
                if let Some(state) = xy.get(1).copied().and_then(state_of) {
                    let previous = previous.filter(|_| matches!(state, FileState::Renamed));
                    let each = file(path, previous, state);
                    push(&mut found.unstaged, each, max, &mut found.truncated);
                }
            }
            _ => {}
        }
    }
    found
}

fn push(list: &mut Vec<GitFile>, file: GitFile, max: usize, truncated: &mut bool) {
    if list.len() < max {
        list.push(file);
    } else {
        *truncated = true;
    }
}

fn header(line: &str, found: &mut Status) {
    let Some((key, value)) = line
        .strip_prefix("# ")
        .and_then(|rest| rest.split_once(' '))
    else {
        return;
    };
    match key {
        "branch.oid" if value != "(initial)" => found.head = Some(value.to_owned()),
        "branch.head" if value != "(detached)" => found.branch = Some(value.to_owned()),
        "stash" => found.stashes = value.parse().unwrap_or(0),
        "branch.upstream" => found.upstream = Some(value.to_owned()),
        "branch.ab" => {
            let mut parts = value.split(' ');
            let mut number = || {
                parts
                    .next()
                    .and_then(|part| part.get(1..))
                    .and_then(|part| part.parse().ok())
                    .unwrap_or(0)
            };
            found.ahead = number();
            found.behind = number();
        }
        _ => {}
    }
}

/// El formato que hay que pedir a `for-each-ref` para [`refs`].
pub const REFS_FORMAT: &str = "--format=%(refname)%00%(objectname)%00%(*objectname)%00%(upstream:short)%00%(upstream:track,nobracket)%00%(creatordate:unix)%00%(HEAD)";
/// Lo mismo sin lo que obliga a recorrer la historia y a leer cada objeto: solo dice si algo ha cambiado. Los tres
/// primeros campos son los de [`same_refs`].
pub const REFS_MARK_FORMAT: &str = "--format=%(refname)%00%(objectname)%00%(HEAD)%00%(upstream)";

/// Si las dos salidas son del mismo momento: las mismas referencias, en los mismos commits y con la misma rama actual.
/// `mark` puede traer además las de sustitución.
#[must_use]
pub fn same_refs(mark: &[u8], full: &[u8]) -> bool {
    let read = |output: &[u8], head: usize| {
        let mut found: Vec<[Vec<u8>; 3]> = output
            .split(|&byte| byte == b'\n')
            .filter(|line| !line.is_empty() && !line.starts_with(b"refs/replace/"))
            .map(|line| {
                let fields: Vec<&[u8]> = line.split(|&byte| byte == 0).collect();
                [0, 1, head].map(|at| fields.get(at).copied().unwrap_or_default().to_vec())
            })
            .collect();
        found.sort_unstable();
        found
    };
    read(mark, 2) == read(full, 6)
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Refs {
    pub branches: Vec<LocalBranch>,
    pub remote_branches: Vec<RemoteBranch>,
    pub tags: Vec<Tag>,
}

/// La salida de `for-each-ref` con [`REFS_FORMAT`]. `merged` queda a falso.
#[must_use]
pub fn refs(output: &[u8], max: usize) -> Refs {
    let mut found = Refs::default();
    for line in output.split(|&byte| byte == b'\n') {
        let fields: Vec<String> = line.split(|&byte| byte == 0).map(visible).collect();
        let [name, sha, peeled, upstream, track, date, head] = fields.as_slice() else {
            continue;
        };
        if let Some(name) = name.strip_prefix("refs/heads/") {
            let count = |word: &str| {
                track
                    .split(", ")
                    .find_map(|part| part.strip_prefix(word))
                    .and_then(|number| number.trim().parse().ok())
                    .unwrap_or(0)
            };
            found.branches.push(LocalBranch {
                name: name.to_owned(),
                sha: sha.clone(),
                current: head == "*",
                upstream: (!upstream.is_empty()).then(|| upstream.clone()),
                upstream_gone: track == "gone",
                ahead: count("ahead"),
                behind: count("behind"),
                merged: false,
                updated_at: date.parse().ok(),
            });
        } else if let Some(name) = name.strip_prefix("refs/remotes/") {
            if !name.ends_with("/HEAD") && found.remote_branches.len() < max {
                found.remote_branches.push(RemoteBranch {
                    name: name.to_owned(),
                    sha: sha.clone(),
                });
            }
        } else if let Some(name) = name.strip_prefix("refs/tags/")
            && found.tags.len() < max
        {
            found.tags.push(Tag {
                name: name.to_owned(),
                sha: if peeled.is_empty() { sha } else { peeled }.clone(),
            });
        }
    }
    found
}

/// El formato de `stash list` para [`stashes`].
pub const STASH_FORMAT: &str = "--format=%H%x00%ct%x00%gs";
/// El prefijo de las copias que hace la aplicación.
pub const BACKUP_PREFIX: &str = "pluton: ";

/// Con `-z`: registros de tres campos.
#[must_use]
pub fn stashes(output: &[u8]) -> Vec<Stash> {
    let fields: Vec<String> = output.split(|&byte| byte == 0).map(text).collect();
    fields
        .as_chunks::<3>()
        .0
        .iter()
        .map(|entry| {
            let message = entry[2].clone();
            // `stash push` antepone «On rama: »; `stash store` no.
            let own = message
                .split_once(": ")
                .filter(|(head, _)| head.starts_with("On "))
                .map_or(message.as_str(), |(_, rest)| rest);
            Stash {
                sha: entry[0].trim().to_owned(),
                created_at: entry[1].parse().unwrap_or(0),
                backup: own.starts_with(BACKUP_PREFIX),
                message,
            }
        })
        .collect()
}

/// El formato de `log -z` para [`log`].
pub const LOG_FORMAT: &str = "--format=%H%x00%P%x00%an%x00%at%x00%B";

#[derive(Debug, PartialEq, Eq)]
pub struct LogEntry {
    pub sha: String,
    pub parents: Vec<String>,
    pub author: String,
    pub date: i64,
    pub message: String,
}

#[must_use]
pub fn log(output: &[u8]) -> Vec<LogEntry> {
    let fields: Vec<&[u8]> = output.split(|&byte| byte == 0).collect();
    fields
        .as_chunks::<5>()
        .0
        .iter()
        .map(|entry| LogEntry {
            sha: text(entry[0]).trim().to_owned(),
            parents: text(entry[1])
                .split_whitespace()
                .map(str::to_owned)
                .collect(),
            author: text(entry[2]),
            date: text(entry[3]).parse().unwrap_or(0),
            message: text(entry[4]).trim_end().to_owned(),
        })
        .collect()
}

/// Una entrada de `--raw -z`: la letra, la ruta y de dónde viene si se renombró.
#[derive(Debug, PartialEq, Eq)]
pub struct RawEntry {
    pub status: char,
    pub path: String,
    pub previous_path: Option<String>,
}

#[must_use]
pub fn raw(output: &[u8]) -> Vec<RawEntry> {
    let mut records = output.split(|&byte| byte == 0);
    let mut found = Vec::new();
    while let Some(record) = records.next() {
        let record = record.trim_ascii_start();
        if record.first() != Some(&b':') {
            continue;
        }
        let Some(status) = text(record)
            .rsplit(' ')
            .next()
            .and_then(|last| last.chars().next())
        else {
            continue;
        };
        let Some(first) = records.next() else { break };
        let entry = if matches!(status, 'R' | 'C') {
            let Some(second) = records.next() else { break };
            RawEntry {
                status,
                path: text(second),
                previous_path: Some(text(first)),
            }
        } else {
            RawEntry {
                status,
                path: text(first),
                previous_path: None,
            }
        };
        found.push(entry);
    }
    found
}

/// El parche de un archivo, en sus bytes originales.
#[derive(Debug, PartialEq, Eq)]
pub struct Patch<'a> {
    /// Desde `diff --git` hasta el primer bloque.
    pub header: &'a [u8],
    /// Cada bloque con su línea `@@`.
    pub hunks: Vec<&'a [u8]>,
    pub binary: bool,
}

impl<'a> Patch<'a> {
    /// Todos los bloques seguidos, como los manda GitHub.
    #[must_use]
    pub fn body(&self, whole: &'a [u8]) -> &'a [u8] {
        whole.get(self.header.len()..).unwrap_or_default()
    }

    /// Líneas añadidas y quitadas.
    #[must_use]
    pub fn counts(&self) -> (u32, u32) {
        let mut counts = (0_u32, 0_u32);
        for line in self.hunks.iter().flat_map(|hunk| lines(hunk)) {
            match line.first() {
                Some(b'+') => counts.0 = counts.0.saturating_add(1),
                Some(b'-') => counts.1 = counts.1.saturating_add(1),
                _ => {}
            }
        }
        counts
    }
}

/// Las líneas con su salto incluido.
fn lines(bytes: &[u8]) -> impl Iterator<Item = &[u8]> {
    bytes.split_inclusive(|&byte| byte == b'\n')
}

/// Parte una salida de `diff -p` en un trozo por archivo, en orden.
#[must_use]
pub fn files(output: &[u8]) -> Vec<&[u8]> {
    let mut starts = Vec::new();
    let mut at = 0;
    for line in lines(output) {
        if line.starts_with(b"diff --git ") {
            starts.push(at);
        }
        at += line.len();
    }
    let ends = starts.iter().skip(1).copied().chain([output.len()]);
    starts
        .iter()
        .zip(ends)
        .map(|(&from, to)| &output[from..to])
        .collect()
}

#[must_use]
pub fn patch(file: &[u8]) -> Patch<'_> {
    let mut starts = Vec::new();
    let mut binary = false;
    let mut at = 0;
    for line in lines(file) {
        if line.starts_with(b"@@ ") {
            starts.push(at);
        } else if starts.is_empty()
            && (line.starts_with(b"Binary files ") || line.starts_with(b"GIT binary patch"))
        {
            binary = true;
        }
        at += line.len();
    }
    let header = &file[..starts.first().copied().unwrap_or(file.len())];
    let ends = starts.iter().skip(1).copied().chain([file.len()]);
    let hunks = starts
        .iter()
        .zip(ends)
        .map(|(&from, to)| &file[from..to])
        .collect();
    Patch {
        header,
        hunks,
        binary,
    }
}

/// Las líneas añadidas de un parche, sin el `+`.
pub fn added<'a>(patch: &Patch<'a>) -> impl Iterator<Item = &'a [u8]> {
    patch
        .hunks
        .clone()
        .into_iter()
        .flat_map(lines)
        .filter_map(|line| line.strip_prefix(b"+"))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Blamed {
    pub line: u32,
    /// `None` en lo que aún no está en un commit.
    pub sha: Option<String>,
    pub author: String,
    pub date: Option<i64>,
    pub message: String,
    pub text: Vec<u8>,
}

/// `blame --porcelain`: los datos de cada commit solo vienen la primera vez.
#[must_use]
pub fn blame(output: &[u8], max: usize) -> (Vec<Blamed>, bool) {
    let mut known = std::collections::HashMap::<String, (String, Option<i64>, String)>::new();
    let mut found = Vec::new();
    let mut current: Option<(String, u32)> = None;
    for line in output.split(|&byte| byte == b'\n') {
        if let Some(content) = line.strip_prefix(b"\t") {
            let Some((sha, number)) = current.take() else {
                continue;
            };
            if found.len() == max {
                return (found, true);
            }
            let (author, date, message) = known.get(&sha).cloned().unwrap_or_default();
            let committed = sha.bytes().any(|byte| byte != b'0');
            found.push(Blamed {
                line: number,
                author: if committed { author } else { String::new() },
                date: date.filter(|_| committed),
                message: if committed { message } else { String::new() },
                sha: committed.then_some(sha),
                text: content.to_vec(),
            });
            continue;
        }
        let line = text(line);
        let (key, value) = line.split_once(' ').unwrap_or((&line, ""));
        if let Some((sha, _)) = &current {
            let entry = known.entry(sha.clone()).or_default();
            match key {
                "author" => value.clone_into(&mut entry.0),
                "author-time" => entry.1 = value.parse().ok(),
                "summary" => value.clone_into(&mut entry.2),
                _ => {}
            }
        } else if crate::commit::is_commit_sha(key) {
            let number = value.split(' ').nth(1).and_then(|part| part.parse().ok());
            current = number.map(|number| (key.to_owned(), number));
        }
    }
    (found, false)
}

/// `propietario/nombre` de un remoto de GitHub, por HTTPS o SSH.
#[must_use]
pub fn github_slug(url: &str) -> Option<String> {
    let url = url.trim();
    let path = if let Some((scheme, rest)) = url.split_once("://") {
        if !matches!(scheme, "https" | "http" | "ssh" | "git" | "git+ssh") {
            return None;
        }
        let (authority, path) = rest.split_once('/')?;
        let host = authority
            .rsplit_once('@')
            .map_or(authority, |(_, host)| host);
        let host = host.split_once(':').map_or(host, |(host, _)| host);
        matches!(
            host.to_ascii_lowercase().as_str(),
            "github.com" | "ssh.github.com"
        )
        .then_some(path)?
    } else {
        let (authority, path) = url.split_once(':')?;
        let host = authority
            .rsplit_once('@')
            .map_or(authority, |(_, host)| host);
        host.eq_ignore_ascii_case("github.com").then_some(path)?
    };
    let path = path.trim_matches('/');
    let path = path.strip_suffix(".git").unwrap_or(path);
    let (owner, name) = path.split_once('/')?;
    let part = |text: &str| {
        !matches!(text, "" | "." | "..")
            && text
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
    };
    (part(owner) && part(name)).then(|| format!("{owner}/{name}"))
}

/// Si conectar con esa dirección usa SSH: `ssh://…` o `[usuario@]equipo:ruta`.
#[must_use]
pub fn is_ssh_url(url: &str) -> bool {
    if let Some((scheme, _)) = url.split_once("://") {
        return ["ssh", "git+ssh", "ssh+git"]
            .iter()
            .any(|ssh| scheme.eq_ignore_ascii_case(ssh));
    }
    // Sin esquema, lo es si hay `:` antes de la primera `/`; `helper::` es de un ayudante de remotos.
    // `[usuario@equipo:puerto]:ruta` y las IPv6, que van entre corchetes y llevan sus propios `:`.
    let bracketed = url.split_once("]:").is_some_and(|(host, _)| {
        host.split_once('[')
            .is_some_and(|(user, _)| !user.contains('/'))
    });
    bracketed
        || url.split_once(':').is_some_and(|(host, path)| {
            !host.is_empty() && !host.contains('/') && !path.starts_with(':')
        })
}

#[cfg(test)]
mod tests {
    use super::{
        FileState, added, blame, files, github_slug, is_ssh_url, log, patch, raw, refs, stashes,
        status,
    };

    fn joined(records: &[&str]) -> Vec<u8> {
        records
            .iter()
            .flat_map(|record| record.bytes().chain([0]))
            .collect()
    }

    #[test]
    fn status_separates_staged_unstaged_and_conflicts() {
        let hash = "a".repeat(40);
        let output = joined(&[
            &format!("# branch.oid {hash}"),
            "# branch.head main",
            "# branch.upstream origin/main",
            "# branch.ab +2 -1",
            "# stash 1",
            &format!("1 MM N... 100644 100644 100644 {hash} {hash} with space.txt"),
            &format!("2 R. N... 100644 100644 100644 {hash} {hash} R100 new name"),
            "old name",
            &format!("u UU N... 100644 100644 100644 100644 {hash} {hash} {hash} both"),
            "? -x",
        ]);

        let found = status(&output, 10);

        assert_eq!(found.head.as_deref(), Some(hash.as_str()));
        assert_eq!(found.branch.as_deref(), Some("main"));
        assert_eq!((found.ahead, found.behind, found.changed), (2, 1, 4));
        assert_eq!(found.stashes, 1);
        assert_eq!(found.staged.len(), 2);
        assert_eq!(found.staged[0].path, "with space.txt");
        assert_eq!(found.staged[1].previous_path.as_deref(), Some("old name"));
        assert_eq!(found.staged[1].status, FileState::Renamed);
        assert_eq!(found.unstaged[0].status, FileState::Modified);
        assert_eq!(found.unstaged[1].path, "-x");
        assert_eq!(found.conflicts[0].path, "both");
        assert!(!found.truncated);
        assert!(status(&output, 1).truncated);
    }

    #[test]
    fn control_characters_in_a_path_never_reach_the_window() {
        let found = status(&joined(&["? a\u{1b}[31m\nb\u{202e}c"]), 10);

        assert_eq!(found.unstaged[0].path, "a\u{fffd}[31m\u{fffd}b\u{fffd}c");
    }

    #[test]
    fn an_empty_detached_repository_has_no_head_nor_branch() {
        let found = status(
            &joined(&["# branch.oid (initial)", "# branch.head (detached)"]),
            10,
        );

        assert_eq!((found.head, found.branch), (None, None));
    }

    #[test]
    fn refs_are_split_by_kind() {
        let line = |parts: [&str; 7]| parts.join("\0") + "\n";
        let output = [
            line([
                "refs/heads/main",
                "1",
                "",
                "origin/main",
                "ahead 1, behind 3",
                "5",
                "*",
            ]),
            line(["refs/heads/old", "2", "", "origin/old", "gone", "4", " "]),
            line(["refs/remotes/origin/HEAD", "1", "", "", "", "5", " "]),
            line(["refs/remotes/origin/main", "1", "", "", "", "5", " "]),
            line(["refs/tags/v1", "9", "1", "", "", "5", " "]),
        ]
        .concat();

        let found = refs(output.as_bytes(), 10);

        assert_eq!((found.branches[0].ahead, found.branches[0].behind), (1, 3));
        assert!(found.branches[0].current && found.branches[1].upstream_gone);
        assert_eq!(found.remote_branches.len(), 1);
        assert_eq!(found.tags[0].sha, "1");
    }

    #[test]
    fn stashes_know_the_copies_of_the_application() {
        let output = joined(&[
            "a",
            "1",
            "pluton: copia",
            "b",
            "2",
            "On main: pluton: x",
            "c",
            "3",
            "WIP",
        ]);

        let found = stashes(&output);

        assert_eq!(
            found.iter().map(|stash| stash.backup).collect::<Vec<_>>(),
            [true, true, false]
        );
    }

    #[test]
    fn log_records_keep_multiline_messages() {
        let output = joined(&[
            "a",
            "b c",
            "Ana",
            "7",
            "title\n\nbody\n",
            "b",
            "",
            "Bo",
            "6",
            "x",
        ]);

        let found = log(&output);

        assert_eq!(found.len(), 2);
        assert_eq!(found[0].parents, ["b", "c"]);
        assert_eq!(found[0].message, "title\n\nbody");
        assert_eq!(found[1].parents, Vec::<String>::new());
    }

    #[test]
    fn raw_entries_follow_renames() {
        let output = joined(&[
            ":100644 100644 a b M",
            "m",
            ":100644 100644 a b R090",
            "from",
            "to",
        ]);

        let found = raw(&output);

        assert_eq!(found[0].path, "m");
        assert_eq!(
            (found[1].path.as_str(), found[1].previous_path.as_deref()),
            ("to", Some("from"))
        );
    }

    #[test]
    fn patches_are_split_without_touching_bytes() {
        let output = b"diff --git a/x b/x\n--- a/x\n+++ b/x\n@@ -1 +1 @@\n-a\n+\xff\r\n@@ -9 +9 @@\n+b\n\\ No newline at end of file\ndiff --git a/y b/y\nBinary files differ\n";

        let parts = files(output);
        let first = patch(parts[0]);

        assert_eq!(parts.len(), 2);
        assert_eq!(first.hunks.len(), 2);
        assert_eq!(first.counts(), (2, 1));
        assert_eq!(added(&first).next(), Some(&b"\xff\r\n"[..]));
        assert_eq!(
            [first.header, first.hunks[0], first.hunks[1]].concat(),
            parts[0]
        );
        assert!(patch(parts[1]).binary);
    }

    #[test]
    fn blame_reuses_what_it_already_knows_of_a_commit() {
        let sha = "a".repeat(40);
        let zero = "0".repeat(40);
        let output = format!(
            "{sha} 1 1 2\nauthor Ana\nauthor-time 5\nsummary first\n\tone\n{sha} 2 2\n\ttwo\n{zero} 3 3 1\nauthor Not Committed Yet\n\tthree\n"
        );

        let (found, truncated) = blame(output.as_bytes(), 10);

        assert!(!truncated);
        assert_eq!(found[1].author, "Ana");
        assert_eq!(found[1].message, "first");
        assert_eq!((found[2].sha.clone(), found[2].author.as_str()), (None, ""));
        assert!(blame(output.as_bytes(), 1).1);
    }

    #[test]
    fn remotes_are_recognised() {
        for url in [
            "git@github.com:example-org/app.git",
            "ssh://git@github.com:22/example-org/app",
            "https://user:pass@github.com/example-org/app.git/",
        ] {
            assert_eq!(
                github_slug(url).as_deref(),
                Some("example-org/app"),
                "{url}"
            );
        }
        assert_eq!(github_slug("https://example.test/a/b"), None);
        assert_eq!(github_slug("/srv/git/a/b"), None);
        assert!(is_ssh_url("git@example.test:a/b"));
        assert!(is_ssh_url("alias:a/b"));
        assert!(is_ssh_url("git@[::1]:a/b"));
        assert!(is_ssh_url("[::1]:a/b"));
        assert!(is_ssh_url("[git@example.test:22]:a/b"));
        assert!(is_ssh_url("SSH://git@example.test/a"));
        assert!(is_ssh_url("ssh://example.test/a"));
        assert!(!is_ssh_url("https://example.test/a"));
        assert!(!is_ssh_url("/srv/a:b"));
        assert!(!is_ssh_url("ext::sh -c x"));
    }
}
