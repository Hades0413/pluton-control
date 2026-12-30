//! Lo único que conecta: traer, subir, publicar una etiqueta y clonar. Un solo intento, sin reintentos.

use std::path::Path;
use std::sync::atomic::AtomicBool;

use pluton_domain::git::parse::is_ssh_url;
use pluton_domain::git::{GitFailure, GitProblem, GitResult, PullMode};

use super::guard::{MAX_READ, read_small};
use super::run::{self, Mode, Run};
use super::{Call, GitCli, READ_TIMEOUT, RepoConfig};

impl GitCli {
    /// Con un agente sin claves no se llega a conectar: los intentos fallidos pueden acabar en que el servidor
    /// bloquee la IP.
    fn check_agent(&self, dir: &Path, urls: &str, any_key: bool) -> GitResult<()> {
        if any_key || !urls.lines().any(is_ssh_url) {
            return Ok(());
        }
        let listed = run::run(
            Run {
                program: "ssh-add",
                dir,
                args: vec!["-l".into()],
                config: &[],
                stdin: None,
                mode: Mode::Read,
                max_output: 64 * 1024,
                timeout: READ_TIMEOUT,
                cancel: None,
                ceiling: None,
                work_tree: None,
                env: Vec::new(),
            },
            &self.env,
        );
        match listed {
            // 1: hay agente y no tiene ninguna.
            Ok(output) if output.code == Some(1) => Err(GitProblem::AgentEmpty.into()),
            _ => Ok(()),
        }
    }

    /// Lo que se comprueba antes de hablar con un remoto, con sus direcciones ya reescritas.
    fn check_remote(&self, repo: &Path, remote: &str, push: bool, any_key: bool) -> GitResult<()> {
        // `.` es una rama de este mismo repositorio.
        if remote == "." {
            return Ok(());
        }
        let mut args = vec!["remote", "get-url", "--all"];
        if push {
            args.push("--push");
        }
        args.extend_from_slice(&["--", remote]);
        let urls = self.read(Call::new(repo, args))?;
        self.check_agent(repo, &urls.line(), any_key)
    }

    /// El remoto de la configuración; un nombre que parezca una opción no se usa.
    fn named(remote: Option<String>) -> GitResult<String> {
        remote
            .filter(|remote| !remote.starts_with('-'))
            .ok_or_else(|| GitProblem::NoRemote.into())
    }

    pub(super) fn push_remote(config: &RepoConfig, branch: Option<&str>) -> GitResult<String> {
        Self::named(
            branch
                .and_then(|branch| config.get(&format!("branch.{branch}.pushremote")))
                .or_else(|| config.get("remote.pushdefault"))
                .map(str::to_owned)
                .or_else(|| config.remote_of(branch)),
        )
    }

    /// Si algún refspec del remoto escribe fuera de `refs/remotes/`: con él, traer puede pisar ramas o etiquetas
    /// propias, y podar, borrarlas.
    fn writes_outside(config: &RepoConfig, remote: &str) -> bool {
        let key = format!("remote.{remote}.fetch");
        config.refspecs.iter().any(|(each, spec)| {
            *each == key
                && !spec.starts_with('^')
                && spec
                    .split_once(':')
                    .is_some_and(|(_, to)| !to.is_empty() && !to.starts_with("refs/remotes/"))
        })
    }

    pub(super) fn fetch(&self, repo: &Path, any_key: bool, cancel: &AtomicBool) -> GitResult<()> {
        let config = self.config(repo)?;
        let branch = self.current_branch(repo)?;
        let remote = Self::named(config.remote_of(branch.as_deref()))?;
        self.check_remote(repo, &remote, false, any_key)?;
        let mut args = vec!["fetch", "--no-prune-tags", "--no-recurse-submodules"];
        let safe = format!("+refs/heads/*:refs/remotes/{remote}/*");
        if Self::writes_outside(&config, &remote) {
            // Sus refspecs no se usan: solo lo que va a `refs/remotes/`, y sin borrar nada.
            args.extend_from_slice(&["--no-prune", "--no-tags", "--refmap=", &remote, &safe]);
        } else {
            args.extend_from_slice(&["--prune", &remote]);
        }
        self.write(Call::new(repo, args).cancel(cancel))?;
        Ok(())
    }

    /// Trae primero (una sola conexión), mira qué se pisaría y después mezcla o recoloca con lo traído.
    pub(super) fn pull(
        &self,
        repo: &Path,
        mode: PullMode,
        any_key: bool,
        cancel: &AtomicBool,
    ) -> GitResult<()> {
        Self::nothing_going_on(repo)?;
        let config = self.config(repo)?;
        let branch = self.current_branch(repo)?.ok_or(GitProblem::Invalid)?;
        let remote = config.get(&format!("branch.{branch}.remote"));
        let remote = Self::named(remote.map(str::to_owned))?;
        if config.get(&format!("branch.{branch}.merge")).is_none() {
            return Err(GitProblem::NoRemote.into());
        }
        // `.` es otra rama de aquí: no hay nada que traer.
        let fetched = remote != ".";
        if fetched {
            self.check_remote(repo, &remote, false, any_key)?;
            let mut args = vec!["fetch", "--no-prune-tags", "--no-recurse-submodules"];
            let merge = config
                .get(&format!("branch.{branch}.merge"))
                .unwrap_or_default();
            let short = merge.strip_prefix("refs/heads/").unwrap_or(merge);
            let only = format!("+{merge}:refs/remotes/{remote}/{short}");
            if Self::writes_outside(&config, &remote) {
                // Sus refspecs no se usan: solo la rama que se sigue, a su sitio.
                args.extend_from_slice(&["--no-tags", "--refmap=", &remote, &only]);
            } else {
                args.push(&remote);
            }
            self.write(Call::new(repo, args).cancel(cancel))?;
        }
        let source = if fetched { "FETCH_HEAD" } else { "@{upstream}" };
        if fetched && !Self::fetched_something(repo) || !self.exists(repo, source)? {
            return Err(GitProblem::NoRemote.into());
        }
        if mode == PullMode::Rebase {
            self.keep_ignored_rebasing(repo, source)?;
            let args = [
                "rev-parse",
                "-q",
                "--verify",
                "--symbolic-full-name",
                "@{upstream}",
            ];
            let upstream = self.look(Call::new(repo, args))?;
            let upstream = upstream.ok().then(|| upstream.line());
            let onto = self.read(Call::new(repo, ["rev-parse", source]))?.line();
            // Con lo guardado al día se busca además el punto de bifurcación; si no, sobre lo que se acaba de traer.
            let current = match &upstream {
                Some(name) if !name.is_empty() => {
                    let args = ["rev-parse", "-q", "--verify", name.as_str()];
                    self.look(Call::new(repo, args))?.line() == onto
                }
                _ => false,
            };
            let name = upstream.unwrap_or_default();
            let mark = self.comment_mark(repo, &[format!("{onto}..HEAD")], true)?;
            let mut args = vec!["-c", &mark, "rebase", "--no-autostash"];
            if current {
                args.extend_from_slice(&["--fork-point", &name]);
            } else {
                args.push(&onto);
            }
            return self.starting(repo, || self.apply(repo, args, cancel));
        }
        self.keep_ignored_merging(repo, source)?;
        let ff = if mode == PullMode::FastForward {
            "--ff-only"
        } else {
            "--ff"
        };
        if fetched {
            return self.merge(repo, &[ff, source], cancel);
        }
        let args = ["rev-parse", "--symbolic-full-name", "@{upstream}"];
        let full = self.read(Call::new(repo, args))?.line();
        let name = full.strip_prefix("refs/heads/").unwrap_or(&full);
        let message = format!("Merge branch '{name}'");
        self.merge(repo, &[ff, "-m", &message, &full], cancel)
    }

    /// Si lo traído incluye la rama que se sigue (si la borraron allí, no).
    fn fetched_something(repo: &Path) -> bool {
        Self::git_dir(repo)
            .and_then(|dir| read_small(&dir.join("FETCH_HEAD"), MAX_READ))
            .is_some_and(|bytes| {
                bytes
                    .split(|&byte| byte == b'\n')
                    .any(|line| line.split(|&byte| byte == b'\t').nth(1) == Some(&[]))
            })
    }

    fn sha_of(&self, repo: &Path, full: &str) -> GitResult<String> {
        let output = self.read(Call::new(repo, ["rev-parse", "-q", "--verify", full]))?;
        Ok(output.line())
    }

    /// Antes de conectar: lo subido ya no se puede retirar. Devuelve qué se ha revisado.
    fn reviewed(
        &self,
        repo: &Path,
        full: &str,
        remote: &str,
        allow_secrets: bool,
        cancel: &AtomicBool,
    ) -> GitResult<String> {
        let sha = self.sha_of(repo, full)?;
        if !allow_secrets {
            let found = self.unpushable(repo, &sha, remote, cancel)?;
            if !found.is_empty() {
                return Err(GitFailure {
                    problem: GitProblem::Secrets,
                    output: Some(found.join("\n")),
                });
            }
        }
        Ok(sha)
    }

    pub(super) fn push(
        &self,
        repo: &Path,
        replace: bool,
        any_key: bool,
        allow_secrets: bool,
        cancel: &AtomicBool,
    ) -> GitResult<()> {
        let config = self.config(repo)?;
        let branch = self.current_branch(repo)?.ok_or(GitProblem::Invalid)?;
        let remote = Self::push_remote(&config, Some(&branch))?;
        let full = format!("refs/heads/{branch}");
        let reviewed = self.reviewed(repo, &full, &remote, allow_secrets, cancel)?;
        self.check_remote(repo, &remote, true, any_key)?;
        // Un commit hecho entretanto desde otro sitio no se ha revisado.
        if self.sha_of(repo, &full)? != reviewed {
            return Err(GitProblem::Changed.into());
        }
        let refspec = format!("{full}:{full}");
        let mut args = vec!["push", "--no-follow-tags", "--recurse-submodules=no"];
        // Sin rama propia en el remoto (o siguiendo a otra, como `main`) se publica con su nombre.
        if config.get(&format!("branch.{branch}.merge")) != Some(&full) {
            args.push("--set-upstream");
        }
        let lease = format!("--force-with-lease={full}");
        if replace {
            // Además de que nadie haya subido nada, lo que hay allí tiene que haber pasado por aquí.
            args.extend_from_slice(&[&lease, "--force-if-includes"]);
        }
        args.extend_from_slice(&[&remote, &refspec]);
        let done = self.write(Call::new(repo, args).cancel(cancel));
        done.map(drop)
            .map_err(|failure| self.hooked(repo, &["pre-push"], failure))
    }

    pub(super) fn push_tag(
        &self,
        repo: &Path,
        name: &str,
        any_key: bool,
        allow_secrets: bool,
        cancel: &AtomicBool,
    ) -> GitResult<()> {
        let config = self.config(repo)?;
        let branch = self.current_branch(repo)?;
        let remote = Self::push_remote(&config, branch.as_deref())?;
        let full = format!("refs/tags/{name}");
        let reviewed = self.reviewed(repo, &full, &remote, allow_secrets, cancel)?;
        self.check_remote(repo, &remote, true, any_key)?;
        if self.sha_of(repo, &full)? != reviewed {
            return Err(GitProblem::Changed.into());
        }
        let refspec = format!("{full}:{full}");
        let args = ["push", "--recurse-submodules=no", &remote, &refspec];
        let done = self.write(Call::new(repo, args).cancel(cancel));
        done.map(drop)
            .map_err(|failure| self.hooked(repo, &["pre-push"], failure))
    }

    /// Con la condición de que allí siga lo que aquí se ve: nunca se borra trabajo que otra persona haya subido.
    pub(super) fn delete_remote_branch(
        &self,
        repo: &Path,
        name: &str,
        any_key: bool,
        cancel: &AtomicBool,
    ) -> GitResult<()> {
        let config = self.config(repo)?;
        let (remote, branch) = config
            .remotes()
            .into_iter()
            .filter_map(|remote| {
                let branch = name.strip_prefix(remote.as_str())?.strip_prefix('/')?;
                Some((remote, branch.to_owned()))
            })
            .max_by_key(|(remote, _)| remote.len())
            .ok_or(GitProblem::Changed)?;
        let remote = Self::named(Some(remote))?;
        let full = format!("refs/remotes/{name}");
        let seen = self.look(Call::new(repo, ["rev-parse", "-q", "--verify", &full]))?;
        if !seen.ok() {
            return Err(GitProblem::Changed.into());
        }
        let head = format!("refs/remotes/{remote}/HEAD");
        let default = self.look(Call::new(repo, ["symbolic-ref", "-q", &head]))?;
        // Sin saber cuál es la principal, las de nombre habitual se tratan como si lo fueran.
        let protected = if default.ok() {
            default.line() == full
        } else {
            matches!(branch.as_str(), "main" | "master")
        };
        if protected || branch == "HEAD" {
            return Err(GitProblem::NotPossible.into());
        }
        self.check_remote(repo, &remote, true, any_key)?;
        let there = format!("refs/heads/{branch}");
        let lease = format!("--force-with-lease={there}:{}", seen.line());
        let gone = format!(":{there}");
        let args = [
            "push",
            "--no-follow-tags",
            "--recurse-submodules=no",
            &lease,
            &remote,
            &gone,
        ];
        let done = self.write(Call::new(repo, args).cancel(cancel));
        done.map(drop)
            .map_err(|failure| self.hooked(repo, &["pre-push"], failure))
    }

    pub(super) fn perform_clone(
        &self,
        url: &str,
        target: &Path,
        cancel: &AtomicBool,
    ) -> GitResult<()> {
        let parent = target.parent().ok_or(GitProblem::Invalid)?;
        // Con las reescrituras de la persona, sin conectar.
        let real = self.read(Call::new(Path::new("/"), ["ls-remote", "--get-url", url]))?;
        self.check_agent(parent, &real.line(), false)?;
        let args = [
            "clone".as_ref(),
            "--no-recurse-submodules".as_ref(),
            "--".as_ref(),
            std::ffi::OsStr::new(url),
            target.as_os_str(),
        ];
        // Desde fuera de cualquier repositorio: el destino es absoluto.
        self.write(Call::new(Path::new("/"), args).cancel(cancel))?;
        Ok(())
    }
}
