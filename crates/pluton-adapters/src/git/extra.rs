//! Con quién se ha trabajado, la plantilla del commit, la petición de fusión por adelantado, las imágenes y crear un
//! repositorio.

use std::collections::HashSet;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use pluton_domain::git::extra::{
    CommitHelp, Image, ImageKind, ImagePair, ImageSide, ImageSource, Person, PullCommit,
    PullPreview, PullTarget,
};
use pluton_domain::git::{Area, GitProblem, GitResult, parse};
use pluton_domain::link::GitHubUrl;
use pluton_domain::mask;
use sha2::{Digest, Sha256};

use super::act::{is_plain, refused};
use super::guard::read_small;
use super::read::one_line;
use super::{Call, GitCli};
use crate::github::secret_file;

/// Commits en los que se buscan personas.
const RECENT: &str = "-n500";
const MAX_PEOPLE: usize = 50;
const MAX_TEMPLATE: u64 = 16 * 1024;
const MAX_PULL_COMMITS: usize = 100;
const MAX_IMAGE: usize = 5 * 1024 * 1024;
const MAX_PIXELS: u64 = 40_000_000;

/// Con el correo: solo para aquí dentro.
struct Known {
    person: Person,
    email: String,
}

/// Lo que en una dirección no significa nada; el resto, codificado.
fn encoded(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'/') {
            out.push(char::from(byte));
        } else {
            // Escribir en un `String` no falla.
            write!(out, "%{byte:02X}").ok();
        }
    }
    out
}

fn side(bytes: Option<Vec<u8>>, truncated: bool) -> ImageSide {
    match bytes {
        None => ImageSide::Missing,
        Some(bytes) => match ImageKind::of(&bytes) {
            None => ImageSide::Other,
            Some(_) if truncated || bytes.len() > MAX_IMAGE => ImageSide::TooBig,
            // Pocos bytes pueden ser miles de millones de puntos, y la ventana los pinta todos.
            Some(kind) => match kind.size(&bytes) {
                None => ImageSide::Other,
                Some((wide, high)) if u64::from(wide) * u64::from(high) > MAX_PIXELS => {
                    ImageSide::TooBig
                }
                Some(_) => ImageSide::Image(Image { kind, bytes }),
            },
        },
    }
}

impl GitCli {
    fn people(&self, repo: &Path) -> GitResult<Vec<Known>> {
        if self.head(repo)?.is_none() {
            return Ok(Vec::new());
        }
        let own = self.look(Call::new(repo, ["config", "--get", "user.email"]))?;
        let mut seen: HashSet<String> = HashSet::from([own.line().to_lowercase()]);
        let args = ["log", RECENT, "--format=%aN%x1f%aE", "HEAD", "--"];
        let listed = self.read(Call::new(repo, args))?;
        Ok(String::from_utf8_lossy(&listed.stdout)
            .lines()
            .filter_map(|line| line.split_once('\u{1f}'))
            // Con `<` o `>` dentro, la línea diría otra persona.
            .filter(|(name, email)| {
                !name.trim().is_empty()
                    && email.contains('@')
                    && !format!("{name}{email}").contains(['<', '>'])
                    && !format!("{name}{email}").contains(char::is_control)
                    && !name.ends_with("[bot]")
            })
            .filter(|(_, email)| seen.insert(email.to_lowercase()))
            .take(MAX_PEOPLE)
            .map(|(name, email)| {
                let mut id = String::with_capacity(32);
                for byte in Sha256::digest(format!("{name}\n{email}")).iter().take(16) {
                    write!(id, "{byte:02x}").ok();
                }
                Known {
                    person: Person {
                        id,
                        name: name.trim().to_owned(),
                    },
                    email: email.to_owned(),
                }
            })
            .collect())
    }

    /// Las líneas `Co-authored-by` de estas personas; `Changed` si alguna ya no sale.
    pub(super) fn co_authors(&self, repo: &Path, ids: &[String]) -> GitResult<Vec<String>> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let known = self.people(repo)?;
        ids.iter()
            .map(|id| {
                known
                    .iter()
                    .find(|known| known.person.id == *id)
                    .map(|known| {
                        format!(
                            "--trailer=Co-authored-by: {} <{}>",
                            known.person.name, known.email
                        )
                    })
                    .ok_or_else(|| GitProblem::Changed.into())
            })
            .collect()
    }

    /// La que diga el propio repositorio, solo si es un archivo suyo: ni de fuera, ni de `.git`, ni con credenciales.
    fn template(&self, repo: &Path) -> GitResult<Option<String>> {
        let args = [
            "config",
            "--show-scope",
            "--type=path",
            "--get",
            "commit.template",
        ];
        let output = self.look(Call::new(repo, args))?;
        let line = output.line();
        let Some((scope, path)) = line.split_once('\t').filter(|_| output.ok()) else {
            return Ok(None);
        };
        let path = repo.join(path);
        let own = matches!(scope, "local" | "worktree");
        let allowed = || {
            let (path, repo) = (path.canonicalize().ok()?, repo.canonicalize().ok()?);
            let inner = path.strip_prefix(repo).ok()?.to_str()?;
            let hidden = inner
                .split('/')
                .any(|part| part.eq_ignore_ascii_case(".git"));
            (!hidden && !secret_file(inner)).then_some(())
        };
        if own && allowed().is_none() {
            return Ok(None);
        }
        let Some(text) = read_small(&path, MAX_TEMPLATE).and_then(|b| String::from_utf8(b).ok())
        else {
            return Ok(None);
        };
        if own && mask::has_credentials(&text) {
            return Ok(None);
        }
        let text = text
            .lines()
            .filter(|line| !line.starts_with('#'))
            .collect::<Vec<_>>()
            .join("\n");
        let text = text.trim_end();
        Ok((!text.trim().is_empty()).then(|| text.to_owned()))
    }

    pub(super) fn read_commit_help(&self, repo: &Path) -> GitResult<CommitHelp> {
        Ok(CommitHelp {
            template: self.template(repo)?,
            people: self
                .people(repo)?
                .into_iter()
                .map(|known| Person {
                    name: one_line(&known.person.name),
                    ..known.person
                })
                .collect(),
        })
    }

    /// Las dos ramas en GitHub y la página de compararlas, con la referencia de la base de allí; `None` si alguna no está allí.
    fn pull_target(
        &self,
        repo: &Path,
        head: &str,
        base: &str,
    ) -> GitResult<Option<(String, PullTarget)>> {
        let config = self.config(repo)?;
        let Some(branch) = self.current_branch(repo)? else {
            return Ok(None);
        };
        let Some(remote) = config.remote_of(Some(&branch)) else {
            return Ok(None);
        };
        let base = base
            .strip_prefix(&format!("{remote}/"))
            .unwrap_or(base)
            .to_owned();
        let base_ref = format!("refs/remotes/{remote}/{base}");
        if !self.exists(repo, &base_ref)? {
            return Ok(None);
        }
        let there = format!("refs/remotes/{remote}/{branch}^{{commit}}");
        let args = ["rev-parse", "-q", "--verify", "--end-of-options", &there];
        let found = self.look(Call::new(repo, args))?;
        if !found.ok() {
            return Ok(None);
        }
        let in_sync = found.line() == head;
        Ok(config
            .get(&format!("remote.{remote}.url"))
            .and_then(parse::github_slug)
            .and_then(|slug| {
                let (owner, name) = slug.split_once('/')?;
                let home = GitHubUrl::repository(owner, name)?;
                let url = format!(
                    "{}/compare/{}...{}?expand=1",
                    home.as_str(),
                    encoded(&base),
                    encoded(&branch)
                );
                let target = PullTarget {
                    branch,
                    base,
                    in_sync,
                    url,
                };
                Some((base_ref, target))
            }))
    }

    pub(super) fn read_pull(&self, repo: &Path, base: &str) -> GitResult<PullPreview> {
        let chosen = self.branch_ref(repo, base)?;
        let Some(head) = self.head(repo)? else {
            return refused(GitProblem::NotPossible);
        };
        // Contra la base de GitHub, no contra la copia de aquí: es con la que se fusionará.
        let (other, target) = match self.pull_target(repo, &head, base)? {
            Some((there, target)) => (there, Some(target)),
            None => (chosen, None),
        };
        let found = self.look(Call::new(repo, ["merge-base", &head, &other]))?;
        if !found.ok() {
            // Sin nada en común no se puede pedir una fusión.
            return refused(GitProblem::NotPossible);
        }
        let count = format!("-n{}", MAX_PULL_COMMITS + 1);
        let range = format!("{other}..{head}");
        let args = ["log", "-z", parse::LOG_FORMAT, &count, &range, "--"];
        let mut entries = parse::log(&self.read(Call::new(repo, args))?.stdout);
        let more_commits = entries.len() > MAX_PULL_COMMITS;
        entries.truncate(MAX_PULL_COMMITS);
        Ok(PullPreview {
            start: found.line(),
            target,
            head,
            commits: entries
                .into_iter()
                .map(|entry| PullCommit {
                    title: mask::commit_message(&entry.message)
                        .lines()
                        .next()
                        .unwrap_or_default()
                        .to_owned(),
                    sha: entry.sha,
                })
                .collect(),
            more_commits,
            merge: self.preview_of(repo, &other)?,
        })
    }

    /// Lo guardado en git, tal cual: sin filtros ni conversiones.
    fn blob(&self, repo: &Path, object: &str) -> GitResult<ImageSide> {
        let call = Call::new(repo, ["cat-file", "blob", object]).cap(MAX_IMAGE);
        let output = self.look(call)?;
        // Está apuntado pero no se puede leer (un clon parcial): no es que falte.
        if !output.ok() {
            let args = ["rev-parse", "-q", "--verify", "--end-of-options", object];
            if self.look(Call::new(repo, args))?.ok() {
                return refused(GitProblem::Failed);
            }
        }
        Ok(side(output.ok().then_some(output.stdout), output.truncated))
    }

    fn working_file(repo: &Path, path: &str) -> GitResult<ImageSide> {
        let file = repo.join(path);
        if !Self::inside(repo, path) {
            return refused(GitProblem::Invalid);
        }
        if !file.exists() {
            return Ok(ImageSide::Missing);
        }
        if !is_plain(&file) {
            return Ok(ImageSide::Other);
        }
        Ok(match read_small(&file, MAX_IMAGE as u64) {
            Some(bytes) => side(Some(bytes), false),
            None => ImageSide::TooBig,
        })
    }

    /// `previous`: cómo se llamaba antes, si ha cambiado de nombre.
    pub(super) fn read_images(
        &self,
        repo: &Path,
        source: &ImageSource,
        path: &str,
        previous: Option<&str>,
    ) -> GitResult<ImagePair> {
        let old = previous.unwrap_or(path);
        Ok(match source {
            ImageSource::Area(Area::Staged) => ImagePair {
                before: self.blob(repo, &format!("HEAD:{old}"))?,
                after: self.blob(repo, &format!(":0:{path}"))?,
            },
            ImageSource::Area(Area::Unstaged) => ImagePair {
                before: self.blob(repo, &format!(":0:{old}"))?,
                after: Self::working_file(repo, path)?,
            },
            ImageSource::Commit(sha) => {
                self.commit_exists(repo, sha)?;
                ImagePair {
                    before: self.blob(repo, &format!("{sha}^:{old}"))?,
                    after: self.blob(repo, &format!("{sha}:{path}"))?,
                }
            }
        })
    }

    /// Un repositorio vacío en `target`, que no debe existir ni estar dentro de otro.
    pub(super) fn create(&self, target: &Path, cancel: &AtomicBool) -> GitResult<()> {
        let parent: PathBuf = target
            .parent()
            .and_then(|parent| parent.canonicalize().ok())
            .ok_or(GitProblem::Invalid)?;
        if target.symlink_metadata().is_ok() {
            return refused(GitProblem::NotPossible);
        }
        if parent
            .ancestors()
            .any(|folder| folder.join(".git").exists())
        {
            return refused(GitProblem::NotPossible);
        }
        let root = Path::new("/");
        let chosen = self.look(Call::new(root, ["config", "--get", "init.defaultBranch"]))?;
        let mut args: Vec<&std::ffi::OsStr> = vec!["init".as_ref()];
        if !chosen.ok() || chosen.line().is_empty() {
            args.push("--initial-branch=main".as_ref());
        }
        args.extend(["--".as_ref(), target.as_os_str()]);
        self.write(Call::new(root, args).cancel(cancel))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::encoded;

    #[test]
    fn a_branch_name_cannot_change_the_address() {
        assert_eq!(encoded("feature/uno.2_x-y"), "feature/uno.2_x-y");
        assert_eq!(encoded("a?b#c&d%2e é"), "a%3Fb%23c%26d%252e%20%C3%A9");
    }
}
