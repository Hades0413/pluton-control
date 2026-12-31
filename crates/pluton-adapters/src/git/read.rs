//! Mirar un repositorio.

use std::collections::{BTreeSet, HashMap};
use std::fmt::Write as _;
use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;
use std::sync::{Arc, PoisonError};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

use pluton_domain::detail::{ChangedFile, FileStatus};
use pluton_domain::diff::{Diff, NoDiff, cap_response};
use pluton_domain::git::parse::{self, Status};
use pluton_domain::git::{
    Area, Blame, BlameLine, FileDiff, FileState, GitFile, GitProblem, GitResult, History,
    LocalCommit, LocalCommitDetail, MAX_FILES, RepoProblem, RepoState, RepoSummary,
};
use pluton_domain::link::GitHubUrl;
use pluton_domain::log::sanitize;
use pluton_domain::mask;
use sha2::{Digest, Sha256};

use super::run::Output;
use super::{Call, GitCli, MAX_OUTPUT, RepoConfig};
use crate::github::{Changed, masked_file, masked_patch, secret_file};

/// Ramas del remoto y etiquetas que se listan como mucho.
const MAX_REFS: usize = 500;
/// Archivos de un commit.
const MAX_COMMIT_FILES: usize = 100;
/// Un parche más grande no se enseña.
const MAX_PATCH: usize = 1024 * 1024;
pub(super) const MAX_COMMIT_PATCH: usize = 4 * 1024 * 1024;
/// Para «quién cambió cada línea».
const MAX_BLAME_FILE: u64 = 1024 * 1024;
const MAX_BLAME_LINES: usize = 5000;

/// Una línea de texto ajeno: tapada y sin saltos.
pub(super) fn one_line(text: &str) -> String {
    mask::free_text(text).replace(['\n', '\t'], " ")
}

fn shown_name(text: &str) -> String {
    sanitize(text).replace(['\n', '\t'], " ")
}

/// El parche de un archivo tal como lo ve git, sin tapar.
pub(super) struct RawDiff {
    pub(super) bytes: Vec<u8>,
    truncated: bool,
}

fn status_args() -> [&'static str; 8] {
    [
        "status",
        "--porcelain=v2",
        "-z",
        "--branch",
        "--show-stash",
        "--untracked-files=all",
        "--ignore-submodules=dirty",
        "--renames",
    ]
}

/// Repositorios de los que se recuerdan [`Tip`] y [`Listed`].
const MAX_TIPS: usize = 8;

/// Lo que dice la historia de la rama actual.
#[derive(Clone)]
pub(super) struct Tip {
    /// De qué `HEAD` y de qué referencias es.
    key: u64,
    /// Las ramas que ya están en la actual: `<sha> refs/heads/<nombre>`.
    merged: BTreeSet<String>,
    message: Option<String>,
    pushed: bool,
}

/// Las referencias con su distancia al remoto.
#[derive(Clone)]
pub(super) struct Listed {
    key: u64,
    output: Arc<Output>,
}

impl GitCli {
    /// Con las rutas tal cual, sin marcar ni limpiar: son las que luego vuelven.
    pub(super) fn status(&self, repo: &Path, config: &RepoConfig) -> GitResult<(Status, bool)> {
        let output = self.read(Call::new(repo, status_args()).with(&config.neutral))?;
        let mut status = parse::status(&output.stdout, MAX_FILES);
        status.truncated |= output.truncated;
        Ok((status, output.truncated))
    }

    pub(super) fn read_summary(&self, repo: &Path) -> RepoSummary {
        let broken = |problem| RepoSummary {
            problem: Some(problem),
            ..RepoSummary::default()
        };
        match fs::metadata(repo) {
            Ok(found) if found.is_dir() => {}
            Ok(_) => return broken(RepoProblem::NotARepo),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return broken(RepoProblem::Missing);
            }
            Err(_) => return broken(RepoProblem::Unreadable),
        }
        if !repo.join(".git").exists() {
            return broken(RepoProblem::NotARepo);
        }
        let read = self
            .config(repo)
            .and_then(|config| Ok((self.status(repo, &config)?.0, config)));
        match read {
            Ok((status, config)) => summary_of(&status, &config),
            Err(failure) => {
                let text = failure.output.unwrap_or_default();
                broken(if text.contains("dubious ownership") {
                    RepoProblem::NotTrusted
                } else if text.contains("not a git repository") {
                    RepoProblem::NotARepo
                } else {
                    RepoProblem::Unreadable
                })
            }
        }
    }

    /// Las consultas van de cuatro en cuatro como mucho.
    pub(super) fn read_state(&self, repo: &Path) -> GitResult<RepoState> {
        let config = self.config(repo)?;
        let (status, refs, author) = thread::scope(|scope| {
            let status = scope.spawn(|| {
                let (status, _) = self.status(repo, &config)?;
                // Casi nunca hay nada guardado aparte: se pregunta solo si git dice que sí.
                let stashes = if status.stashes > 0 || !self.counts_stashes() {
                    let args = ["stash", "list", "-z", parse::STASH_FORMAT];
                    parse::stashes(&self.read(Call::new(repo, args))?.stdout)
                } else {
                    Vec::new()
                };
                Ok((status, stashes))
            });
            let refs = scope.spawn(|| self.refs(repo));
            let author = self.author(repo, &config);
            (joined(status), joined(refs), author)
        });
        let (status, stashes) = status?;
        let listed = refs?;
        let mut refs = parse::refs(&listed.stdout, MAX_REFS);

        let (last_message, last_pushed) = match &status.head {
            Some(head) => {
                let tip = self.tip(repo, head, &listed)?;
                for branch in &mut refs.branches {
                    branch.merged = !branch.current
                        && tip
                            .merged
                            .contains(&format!("{} refs/heads/{}", branch.sha, branch.name));
                }
                (tip.message, tip.pushed)
            }
            None => (None, false),
        };
        refs.branches.sort_by_key(|branch| !branch.current);

        let dir = Self::git_dir(repo);
        let fetched_at = dir
            .and_then(|dir| fs::metadata(dir.join("FETCH_HEAD")).ok())
            .and_then(|found| found.modified().ok())
            .and_then(|at| at.duration_since(UNIX_EPOCH).ok())
            .and_then(|at| i64::try_from(at.as_secs()).ok());
        let summary = summary_of(&status, &config);
        let mark = |mut files: Vec<GitFile>| {
            for file in &mut files {
                file.sensitive = secret_file(&file.path);
            }
            files
        };
        Ok(RepoState {
            summary,
            head: status.head,
            upstream: status.upstream,
            operation: Self::operation(repo),
            staged: mark(status.staged),
            unstaged: mark(status.unstaged),
            conflicts: mark(status.conflicts),
            truncated: status.truncated,
            branches: refs.branches,
            remote_branches: refs.remote_branches,
            remotes: config.remotes(),
            tags: refs.tags,
            stashes: stashes
                .into_iter()
                .map(|mut stash| {
                    stash.message = one_line(&stash.message);
                    stash
                })
                .collect(),
            author: author?,
            signs: config.is_true("commit.gpgsign"),
            last_message,
            last_pushed,
            // Si la lista no se puede leer, el resto del estado sigue valiendo.
            worktrees: self.worktrees(repo).unwrap_or_default(),
            fetched_at,
        })
    }

    /// Con qué nombre se firmarían los commits, sin el correo, como todo texto que sale.
    fn author(&self, repo: &Path, config: &RepoConfig) -> GitResult<Option<String>> {
        let set = |field: &str| {
            config
                .get(&format!("author.{field}"))
                .or_else(|| config.get(&format!("user.{field}")))
        };
        let inherited = self.env.iter().any(|(name, _)| {
            ["GIT_AUTHOR_NAME", "GIT_AUTHOR_EMAIL", "EMAIL"]
                .iter()
                .any(|known| name == known)
        });
        // Lo normal: está en los ajustes ya leídos. Lo demás (variables, nombres que git recorta) lo sabe git.
        if !inherited
            && let (Some(name), Some(mail)) = (set("name"), set("email"))
            && !mail.trim().is_empty()
            && name.starts_with(char::is_alphanumeric)
            && name.ends_with(char::is_alphanumeric)
            && !name.contains(|c: char| c.is_control() || matches!(c, '<' | '>'))
        {
            return Ok(Some(shown_name(name)));
        }
        let output = self.look(Call::new(repo, ["var", "GIT_AUTHOR_IDENT"]))?;
        let line = output.ok().then(|| output.line());
        Ok(line.and_then(|line| line.split_once(" <").map(|(name, _)| shown_name(name))))
    }

    /// Las referencias. La distancia de cada rama a la suya del remoto recorre la historia: mientras no se mueva
    /// ninguna, ni cambie a cuál sigue, vale lo de la última vez.
    fn refs(&self, repo: &Path) -> GitResult<Arc<Output>> {
        let mark = self.read(Call::new(
            repo,
            [
                "for-each-ref",
                parse::REFS_MARK_FORMAT,
                "refs/heads",
                "refs/remotes",
                "refs/tags",
                "refs/replace",
            ],
        ))?;
        let mut hasher = DefaultHasher::new();
        mark.stdout.hash(&mut hasher);
        Self::shallow_since(repo).hash(&mut hasher);
        let key = hasher.finish();
        let known = self
            .refs
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(repo)
            .filter(|listed| listed.key == key && !mark.truncated)
            .map(|listed| Arc::clone(&listed.output));
        if let Some(output) = known {
            return Ok(output);
        }
        let output = Arc::new(self.read(Call::new(
            repo,
            [
                "for-each-ref",
                "--sort=-creatordate",
                parse::REFS_FORMAT,
                "refs/heads",
                "refs/remotes",
                "refs/tags",
            ],
        ))?);
        // Si algo se movió entre las dos órdenes, no se guarda: quedaría apuntado como lo de antes.
        let whole = !mark.truncated && !output.truncated;
        if whole && parse::same_refs(&mark.stdout, &output.stdout) {
            let mut refs = self.refs.lock().unwrap_or_else(PoisonError::into_inner);
            if refs.len() >= MAX_TIPS {
                refs.clear();
            }
            let output = Arc::clone(&output);
            refs.insert(repo.to_owned(), Listed { key, output });
        }
        Ok(output)
    }

    /// Traer la historia que le falta a un clon parcial la cambia sin mover ninguna referencia.
    fn shallow_since(repo: &Path) -> Option<SystemTime> {
        let dir = Self::common_dir(repo)?;
        fs::metadata(dir.join("shallow")).ok()?.modified().ok()
    }

    /// Lo que depende de que haya commits. Recorre la historia, y solo cambia si lo hacen `HEAD` o las referencias:
    /// mientras sigan igual vale lo de la última vez.
    fn tip(&self, repo: &Path, head: &str, refs: &Output) -> GitResult<Tip> {
        let mut hasher = DefaultHasher::new();
        head.hash(&mut hasher);
        refs.stdout.hash(&mut hasher);
        Self::shallow_since(repo).hash(&mut hasher);
        let key = hasher.finish();
        let known = self
            .tips
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(repo)
            .filter(|tip| tip.key == key)
            .cloned();
        if let Some(tip) = known {
            return Ok(tip);
        }
        let tip = self.read_tip(repo, head, key)?;
        // Cortada, la lista no dice si lo de más allá ha cambiado.
        if !refs.truncated {
            let mut tips = self.tips.lock().unwrap_or_else(PoisonError::into_inner);
            if tips.len() >= MAX_TIPS {
                tips.clear();
            }
            tips.insert(repo.to_owned(), tip.clone());
        }
        Ok(tip)
    }

    /// Pregunta por el commit y no por `HEAD`, que puede moverse entre una orden y otra.
    fn read_tip(&self, repo: &Path, head: &str, key: u64) -> GitResult<Tip> {
        let merged_into = format!("--merged={head}");
        let (merged, last, pushed) = thread::scope(|scope| {
            let merged = scope.spawn(|| {
                self.read(Call::new(
                    repo,
                    [
                        "for-each-ref",
                        &merged_into,
                        "--format=%(objectname) %(refname)",
                        "refs/heads",
                    ],
                ))
            });
            let last = scope
                .spawn(|| self.read(Call::new(repo, ["log", "-1", "--format=%B", head, "--"])));
            let pushed = self.pushed(repo, head);
            (joined(merged), joined(last), pushed)
        });
        Ok(Tip {
            key,
            merged: String::from_utf8_lossy(&merged?.stdout)
                .lines()
                .map(str::to_owned)
                .collect(),
            // Solo sirve para corregirlo: si habría que tapar algo, no se ofrece, para no escribir la marca en el
            // commit.
            message: Some(sanitize(&last?.line()))
                .filter(|message| !message.lines().any(mask::known_credential)),
            pushed: pushed?,
        })
    }

    /// Si el commit está ya en alguna rama del remoto.
    pub(super) fn pushed(&self, repo: &Path, revision: &str) -> GitResult<bool> {
        let contains = format!("--contains={revision}");
        let args = [
            "for-each-ref",
            "--count=1",
            &contains,
            "--format=%(refname)",
            "refs/remotes",
        ];
        Ok(!self.read(Call::new(repo, args))?.stdout.is_empty())
    }

    /// La suya del remoto y la principal: lo que rodea a la rama actual.
    fn nearby(&self, repo: &Path) -> GitResult<Vec<String>> {
        let config = self.config(repo)?;
        let branch = self.current_branch(repo)?;
        let mut wanted = Vec::new();
        if let Some(branch) = &branch {
            let merge = config.get(&format!("branch.{branch}.merge"));
            let remote = config.get(&format!("branch.{branch}.remote"));
            if let (Some(merge), Some(remote)) = (merge, remote) {
                // Lo escribe el repositorio y acaba en una orden: tal cual podría ser una opción de git.
                if let Some(short) = merge.strip_prefix("refs/heads/") {
                    wanted.push(if remote == "." {
                        merge.to_owned()
                    } else {
                        format!("refs/remotes/{remote}/{short}")
                    });
                }
            }
        }
        if let Some(remote) = config.remote_of(branch.as_deref()) {
            wanted.push(format!("refs/remotes/{remote}/HEAD"));
        }
        wanted.extend(["main", "master", "develop"].map(|name| format!("refs/heads/{name}")));
        let mut found = Vec::new();
        for name in wanted {
            if self.exists(repo, &name)? {
                found.push(name);
            }
        }
        Ok(found)
    }

    pub(super) fn read_history(
        &self,
        repo: &Path,
        limit: u32,
        path: Option<&str>,
        focused: bool,
    ) -> GitResult<History> {
        let head = self.head(repo)?;
        let count = format!("-n{}", u64::from(limit) + 1);
        let mut args = vec!["log", "--topo-order", "-z", parse::LOG_FORMAT, &count];
        let nearby = if focused && head.is_some() {
            self.nearby(repo)?
        } else {
            Vec::new()
        };
        if path.is_some() {
            // Que los padres sean los de los commits que se enseñan.
            args.push("--parents");
        }
        if !(focused && head.is_some()) {
            args.extend_from_slice(&["--branches", "--remotes", "--tags"]);
        }
        args.push("--end-of-options");
        args.extend(nearby.iter().map(String::as_str));
        if head.is_some() {
            args.push("HEAD");
        }
        let call = if let Some(path) = path {
            Call::new(repo, args).paths([path])
        } else {
            args.push("--");
            Call::new(repo, args)
        };
        let (log, listed) = thread::scope(|scope| {
            let log = scope.spawn(|| self.read(call));
            let listed = self.read(Call::new(
                repo,
                [
                    "for-each-ref",
                    "--format=%(objectname) %(*objectname) %(refname)",
                    "refs/heads",
                    "refs/remotes",
                    "refs/tags",
                ],
            ));
            (joined(log), listed)
        });
        let log = log?;
        let listed = String::from_utf8_lossy(&listed?.stdout).into_owned();
        let mut refs: HashMap<&str, Vec<&str>> = HashMap::new();
        for line in listed.lines() {
            let mut parts = line.splitn(3, ' ');
            let (Some(sha), Some(peeled), Some(name)) = (parts.next(), parts.next(), parts.next())
            else {
                continue;
            };
            let target = if peeled.is_empty() { sha } else { peeled };
            refs.entry(target).or_default().push(name);
        }
        let mut entries = parse::log(&log.stdout);
        let truncated = entries.len() > limit as usize || log.truncated;
        entries.truncate(limit as usize);
        let commits = entries
            .into_iter()
            .map(|entry| {
                let here = refs.get(entry.sha.as_str()).map_or(&[][..], Vec::as_slice);
                let named = |prefix: &str| -> Vec<String> {
                    here.iter()
                        .filter_map(|name| name.strip_prefix(prefix))
                        .filter(|name| !name.ends_with("/HEAD"))
                        .map(str::to_owned)
                        .collect()
                };
                LocalCommit {
                    branches: named("refs/heads/"),
                    remote_branches: named("refs/remotes/"),
                    tags: named("refs/tags/"),
                    message: mask::commit_message(&entry.message),
                    author: one_line(&entry.author),
                    sha: entry.sha,
                    parents: entry.parents,
                    date: entry.date,
                }
            })
            .collect();
        Ok(History { commits, truncated })
    }

    pub(super) fn read_commit(&self, repo: &Path, sha: &str) -> GitResult<LocalCommitDetail> {
        if !self.exists(repo, sha)? {
            return Err(GitProblem::Changed.into());
        }
        let show = |extra: &[&str], format: &str| {
            let mut args = vec!["show", format, "--diff-merges=first-parent"];
            args.extend_from_slice(extra);
            args.extend_from_slice(&[sha, "--"]);
            Call::new(repo, args)
        };
        let meta = self.read(show(&["-s"], parse::LOG_FORMAT))?;
        let Some(entry) = parse::log(&meta.stdout).into_iter().next() else {
            return Err(GitProblem::Changed.into());
        };
        let raw = self.read(show(&["--raw", "-z", "-M"], "--format="))?;
        let patches = self.read(
            show(
                &[
                    "-p",
                    "-M",
                    "-U3",
                    "--no-ext-diff",
                    "--no-textconv",
                    "--submodule=short",
                ],
                "--format=",
            )
            .cap(MAX_COMMIT_PATCH),
        )?;
        let (files, more_files) = changed_files(
            &raw.stdout,
            &patches.stdout,
            patches.truncated,
            NoDiff::TooLarge,
        );
        let message = mask::commit_message(&entry.message);
        let (title, body) = message.split_once('\n').unwrap_or((&message, ""));
        let url = if self.pushed(repo, sha)? {
            let config = self.config(repo)?;
            config
                .remote_of(None)
                .and_then(|remote| {
                    let url = config.get(&format!("remote.{remote}.url"))?;
                    parse::github_slug(url)
                })
                .and_then(|slug| {
                    let (owner, name) = slug.split_once('/')?;
                    let home = GitHubUrl::repository(owner, name)?;
                    Some(format!("{}/commit/{}", home.as_str(), entry.sha))
                })
        } else {
            None
        };
        Ok(LocalCommitDetail {
            title: title.to_owned(),
            body: body.trim().to_owned(),
            author: one_line(&entry.author),
            sha: entry.sha,
            parents: entry.parents,
            date: entry.date,
            files,
            more_files,
            url,
        })
    }

    /// El archivo en la zona pedida y su estado; `Changed` si ya no está ahí.
    pub(super) fn listed(
        &self,
        repo: &Path,
        config: &RepoConfig,
        area: Area,
        path: &str,
    ) -> GitResult<GitFile> {
        let find = |call: Call<'_>, sure: fn(&GitFile) -> bool| -> GitResult<Option<GitFile>> {
            let output = self.read(call.with(&config.neutral))?;
            let mut status = parse::status(&output.stdout, usize::MAX);
            let lists = [
                &mut status.staged,
                &mut status.unstaged,
                &mut status.conflicts,
            ];
            for list in lists {
                list.retain(|file| file.path == path);
                if !list.iter().all(sure) {
                    return Ok(None);
                }
            }
            let list = match area {
                Area::Staged => status.staged,
                Area::Unstaged => status.unstaged,
            };
            Ok(list.into_iter().chain(status.conflicts).next())
        };
        // Mirando solo ese archivo no se recorre la carpeta entera. Pero así un cambio de nombre parece uno añadido o
        // borrado: entonces, o si no aparece, se mira todo.
        let alone = Call::new(repo, status_args()).paths([path]);
        let same_alone = |file: &GitFile| {
            matches!(
                file.status,
                FileState::Modified
                    | FileState::TypeChanged
                    | FileState::Conflicted
                    | FileState::Untracked
            )
        };
        if let Some(file) = find(alone, same_alone)? {
            return Ok(file);
        }
        find(Call::new(repo, status_args()), |_| true)?.ok_or_else(|| GitProblem::Changed.into())
    }

    /// La misma orden para enseñar un bloque y para aplicarlo: así su id vale.
    pub(super) fn raw_diff(
        &self,
        repo: &Path,
        config: &RepoConfig,
        area: Area,
        file: &GitFile,
        spaces: bool,
    ) -> GitResult<RawDiff> {
        let mut args = vec![
            "diff",
            "--no-ext-diff",
            "--no-textconv",
            "--no-color",
            "-U3",
            "--submodule=short",
            "--ignore-submodules=dirty",
        ];
        if !spaces {
            args.push("--ignore-all-space");
        }
        // Con `./`, para que un archivo llamado `-` no sea la entrada estándar.
        let dotted = format!("./{}", file.path);
        let call = match file.status {
            FileState::Untracked => {
                if !Self::inside(repo, &file.path) {
                    return Err(GitProblem::Invalid.into());
                }
                args.extend_from_slice(&["--no-index", "--", "/dev/null", &dotted]);
                Call::new(repo, args)
            }
            status => {
                if status == FileState::Conflicted {
                    args.push("HEAD");
                } else if area == Area::Staged {
                    args.extend_from_slice(&["--cached", "-M"]);
                }
                let paths = file
                    .previous_path
                    .as_deref()
                    .into_iter()
                    .chain([&*file.path]);
                Call::new(repo, args).paths(paths)
            }
        };
        let output = self.look(call.with(&config.neutral).cap(MAX_PATCH))?;
        // `--no-index` sale con 1 cuando hay diferencias.
        let expected =
            output.ok() || (file.status == FileState::Untracked && output.code == Some(1));
        if !expected {
            return Err(self.failure(&output));
        }
        Ok(RawDiff {
            bytes: output.stdout,
            truncated: output.truncated,
        })
    }

    pub(super) fn read_diff(
        &self,
        repo: &Path,
        area: Area,
        path: &str,
        spaces: bool,
    ) -> GitResult<FileDiff> {
        let config = self.config(repo)?;
        let file = self.listed(repo, &config, area, path)?;
        let status = match file.status {
            FileState::Added | FileState::Untracked => FileStatus::Added,
            FileState::Deleted => FileStatus::Removed,
            FileState::Renamed => FileStatus::Renamed,
            FileState::TypeChanged => FileStatus::Changed,
            FileState::Modified | FileState::Conflicted => FileStatus::Modified,
        };
        // Un repositorio dentro de otro sale como carpeta: no hay nada que enseñar.
        let raw = if path.ends_with('/') {
            RawDiff {
                bytes: Vec::new(),
                truncated: false,
            }
        } else {
            self.raw_diff(repo, &config, area, &file, spaces)?
        };
        let section = parse::files(&raw.bytes).into_iter().next();
        let mut shown = changed_file(
            &file.path,
            file.previous_path.as_deref(),
            status,
            section,
            raw.truncated.then_some(NoDiff::TooLarge),
        );
        let mut hunks = Vec::new();
        // Sin los espacios, lo que se ve no es lo que se prepararía.
        if spaces
            && file.status == FileState::Modified
            && matches!(
                shown.diff,
                Diff::Lines {
                    truncated: false,
                    ..
                }
            )
            && let Some(section) = section
            && self.applicable(repo, &config, area, path)?
        {
            let parsed = parse::patch(section);
            if !String::from_utf8_lossy(parsed.header).contains("\nold mode ") {
                hunks = parsed
                    .hunks
                    .iter()
                    .map(|hunk| hunk_id(path, area, hunk))
                    .collect();
            }
        }
        cap_response([&mut shown.diff]);
        Ok(FileDiff { file: shown, hunks })
    }

    /// Con un filtro que define el propio repositorio (y que al leer no se ejecuta), un bloque guardaría el contenido
    /// sin filtrar.
    pub(super) fn locally_filtered(
        &self,
        repo: &Path,
        config: &RepoConfig,
        path: &str,
    ) -> GitResult<bool> {
        if config.neutral.is_empty() {
            return Ok(false);
        }
        let args = ["check-attr", "-z", "filter"];
        let output = self.read(Call::new(repo, args).paths([path]))?;
        // `ruta\0filter\0valor\0`.
        let value = output
            .stdout
            .split(|&byte| byte == 0)
            .nth(2)
            .unwrap_or_default();
        let prefix = format!("filter.{}.", String::from_utf8_lossy(value));
        Ok(config
            .neutral
            .iter()
            .any(|(key, _)| key.starts_with(&prefix)))
    }

    /// Si un bloque de ese archivo se podrá aplicar: para ello hay que leer entero lo preparado.
    fn applicable(
        &self,
        repo: &Path,
        config: &RepoConfig,
        area: Area,
        path: &str,
    ) -> GitResult<bool> {
        if area == Area::Unstaged && self.locally_filtered(repo, config, path)? {
            return Ok(false);
        }
        let entry = format!(":0:{path}");
        let size = self.read(Call::new(repo, ["cat-file", "-s", &entry]))?;
        Ok(size
            .line()
            .parse::<usize>()
            .is_ok_and(|size| size <= MAX_OUTPUT))
    }

    pub(super) fn read_blame(&self, repo: &Path, path: &str) -> GitResult<Blame> {
        let withheld = Blame {
            withheld: true,
            ..Blame::default()
        };
        let tracked = self.read(Call::new(repo, ["ls-files", "-z"]).paths([path]))?;
        if tracked.stdout != [path.as_bytes(), b"\0"].concat() {
            return Err(GitProblem::Changed.into());
        }
        if secret_file(path) || !Self::inside(repo, path) {
            return Ok(withheld);
        }
        let file = repo.join(path);
        match fs::symlink_metadata(&file) {
            Ok(found) if found.is_file() && found.len() <= MAX_BLAME_FILE => {}
            Ok(_) => return Ok(withheld),
            Err(_) => return Err(GitProblem::Changed.into()),
        }
        if fs::read(&file).map_or(true, |bytes| bytes.contains(&0)) {
            return Ok(withheld);
        }
        let config = self.config(repo)?;
        let args = ["blame", "--porcelain", "--no-textconv"];
        let output = self.read(Call::new(repo, args).paths([path]).with(&config.neutral))?;
        let (lines, truncated) = parse::blame(&output.stdout, MAX_BLAME_LINES);
        // Se tapa todo junto, para que se reconozcan los bloques de varias líneas.
        let mut content = String::new();
        for line in &lines {
            content.push_str(&String::from_utf8_lossy(&line.text));
            content.push('\n');
        }
        let Ok(masked) = masked_file(path, content.as_bytes()) else {
            return Ok(withheld);
        };
        Ok(Blame {
            lines: lines
                .into_iter()
                .zip(masked)
                .map(|(line, shown)| BlameLine {
                    line: line.line,
                    author: one_line(&line.author),
                    message: one_line(&line.message),
                    date: line.date,
                    sha: line.sha,
                    text: shown.text,
                })
                .collect(),
            withheld: false,
            truncated: truncated || output.truncated,
        })
    }
}

/// Un hilo que no acaba bien es un fallo, no un desplome.
fn joined<T>(handle: thread::ScopedJoinHandle<'_, GitResult<T>>) -> GitResult<T> {
    handle
        .join()
        .unwrap_or_else(|_| Err(GitProblem::Failed.into()))
}

fn summary_of(status: &Status, config: &RepoConfig) -> RepoSummary {
    let branch = status.branch.clone();
    let github = config
        .remote_of(branch.as_deref())
        .and_then(|remote| parse::github_slug(config.get(&format!("remote.{remote}.url"))?));
    RepoSummary {
        branch,
        ahead: status.ahead,
        behind: status.behind,
        changed: status.changed,
        conflicts: u32::try_from(status.conflicts.len()).unwrap_or(u32::MAX),
        github,
        problem: None,
    }
}

/// Un nombre como lo escribe git en la cabecera de un parche, con `core.quotePath=false`.
fn quoted(prefix: &str, path: &str) -> String {
    if !path
        .bytes()
        .any(|byte| byte < 0x20 || matches!(byte, b'"' | b'\\' | 0x7f))
    {
        return format!("{prefix}{path}");
    }
    let mut out = format!("\"{prefix}");
    for c in path.chars() {
        match c {
            '\u{7}' => out.push_str("\\a"),
            '\u{8}' => out.push_str("\\b"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\u{b}' => out.push_str("\\v"),
            '\u{c}' => out.push_str("\\f"),
            '\r' => out.push_str("\\r"),
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            // Escribir en un `String` no falla.
            c if c.is_ascii_control() => write!(out, "\\{:03o}", u32::from(c)).unwrap_or_default(),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Si el trozo es de este archivo, por su cabecera.
fn belongs(section: &[u8], entry: &parse::RawEntry) -> bool {
    let old = entry.previous_path.as_deref().unwrap_or(&entry.path);
    let header = format!(
        "diff --git {} {}\n",
        quoted("a/", old),
        quoted("b/", &entry.path)
    );
    // Lo que no es UTF-8 ocupa más ya leído que en sus bytes: con tantos como la cabecera sobra.
    let start = &section[..section.len().min(header.len())];
    String::from_utf8_lossy(start).starts_with(&header)
}

/// Los archivos de una salida `--raw -z` con sus parches y si sobraban. Cada trozo se busca por su nombre: sin los
/// espacios, git no manda el de los archivos que solo cambian en eso, y contando se enseñaría el de otro. `missing`: por
/// qué falta uno cuando la salida está entera.
pub(super) fn changed_files(
    raw: &[u8],
    patches: &[u8],
    cut: bool,
    missing: NoDiff,
) -> (Vec<ChangedFile>, bool) {
    let entries = parse::raw(raw);
    let mut sections = parse::files(patches);
    // Con la salida cortada, el último trozo está a medias: ni se tapa bien ni se enseña.
    if cut {
        sections.pop();
    }
    let mut sections = sections.into_iter().peekable();
    let missing = if cut { NoDiff::TooLarge } else { missing };
    let more_files = entries.len() > MAX_COMMIT_FILES;
    let mut files: Vec<ChangedFile> = entries
        .into_iter()
        .take(MAX_COMMIT_FILES)
        .map(|entry| {
            // Uno sin archivo en la lista (la carpeta cambió entre lecturas) no atasca a los demás.
            let ahead = sections
                .clone()
                .position(|section| belongs(section, &entry));
            if let Some(orphans @ 1..) = ahead {
                sections.by_ref().take(orphans).for_each(drop);
            }
            // Un cambio de tipo son dos trozos: quitar y poner. Vale el último.
            let mut section = None;
            while let Some(own) = sections.next_if(|section| belongs(section, &entry)) {
                section = Some(own);
            }
            let status = match entry.status {
                'A' => FileStatus::Added,
                'D' => FileStatus::Removed,
                'R' => FileStatus::Renamed,
                'C' => FileStatus::Copied,
                'T' => FileStatus::Changed,
                _ => FileStatus::Modified,
            };
            changed_file(
                &entry.path,
                entry.previous_path.as_deref(),
                status,
                section,
                section.is_none().then_some(missing),
            )
        })
        .collect();
    cap_response(files.iter_mut().map(|file| &mut file.diff));
    (files, more_files)
}

/// El id de un bloque: de su contenido real, así no vale si ha cambiado.
pub(super) fn hunk_id(path: &str, area: Area, hunk: &[u8]) -> String {
    let mut hash = Sha256::new();
    hash.update(path.as_bytes());
    hash.update([0, u8::from(area == Area::Staged)]);
    hash.update(hunk);
    hash.finalize()
        .iter()
        .take(16)
        .fold(String::with_capacity(32), |mut id, byte| {
            // Escribir en un `String` no falla.
            write!(id, "{byte:02x}").ok();
            id
        })
}

/// Un archivo con sus diferencias, tapadas con las mismas reglas que las de GitHub.
fn changed_file(
    path: &str,
    previous_path: Option<&str>,
    status: FileStatus,
    section: Option<&[u8]>,
    withheld: Option<NoDiff>,
) -> ChangedFile {
    let parsed = section.map(parse::patch);
    let (additions, deletions) = parsed.as_ref().map_or((0, 0), parse::Patch::counts);
    let body = parsed
        .as_ref()
        .zip(section)
        .map(|(parsed, section)| String::from_utf8_lossy(parsed.body(section)).into_owned());
    let diff = if secret_file(path) || previous_path.is_some_and(secret_file) {
        Diff::Withheld(NoDiff::SecretsFile)
    } else if let Some(reason) = withheld {
        Diff::Withheld(reason)
    } else if parsed.is_some_and(|patch| patch.binary) {
        Diff::Withheld(NoDiff::Binary)
    } else {
        masked_patch(&Changed {
            path,
            previous_path,
            changes: additions.saturating_add(deletions),
            patch: body.as_deref(),
        })
    };
    ChangedFile {
        path: shown_name(path),
        previous_path: previous_path.map(shown_name),
        status,
        additions,
        deletions,
        diff,
    }
}
