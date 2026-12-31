//! Con repositorios temporales de verdad: `HOME`, configuración y remoto propios. Nada del equipo.

use std::ffi::OsString;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::{Duration, Instant};

use pluton_application::ports::GitWorkspace;
use pluton_domain::detail::FileStatus;
use pluton_domain::diff::{Diff, NoDiff};
use pluton_domain::git::{
    Area, ConflictSide, FileState, GitAction, GitProblem, GitResult, Operation, PullMode,
    RepoProblem, RepoState, ResetMode,
};

use super::GitCli;

struct World {
    root: PathBuf,
    git: GitCli,
    repo: PathBuf,
}

impl Drop for World {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.root).ok();
    }
}

fn script(path: &Path, body: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let temporary = path.with_extension("tmp");
    // Lo escribe otro proceso. Si se abriera aquí, lo que lance a la vez otra prueba heredaría el archivo abierto un
    // instante, y ejecutarlo fallaría con «archivo ocupado», aunque se renombre.
    let written = Command::new("/bin/sh")
        .args(["-c", "printf '%s' \"$1\" > \"$0\""])
        .arg(&temporary)
        .arg(format!("#!/bin/sh\n{body}\n"))
        .status();
    assert!(written.unwrap().success());
    fs::set_permissions(&temporary, fs::Permissions::from_mode(0o755)).unwrap();
    fs::rename(temporary, path).unwrap();
}

impl World {
    /// Sin repositorio todavía.
    fn bare_world(extra: &[(&str, &str)]) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let root = std::env::temp_dir().join(format!(
            "pluton-git-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::remove_dir_all(&root).ok();
        let home = root.join("home");
        fs::create_dir_all(&home).unwrap();
        fs::write(
            home.join(".gitconfig"),
            "[user]\n\tname = Ana Example\n\temail = ana@example.test\n[init]\n\tdefaultBranch = main\n",
        )
        .unwrap();
        // Sin agente de verdad: cada prueba que lo necesita cambia este.
        script(&root.join("bin/ssh-add"), "exit 2");
        let path = format!(
            "{}:{}",
            root.join("bin").display(),
            std::env::var("PATH").unwrap()
        );
        let mut env: Vec<(OsString, OsString)> = vec![
            ("HOME".into(), home.into()),
            ("PATH".into(), path.into()),
            ("GIT_CONFIG_NOSYSTEM".into(), "1".into()),
        ];
        env.extend(extra.iter().map(|(k, v)| (k.into(), v.into())));
        let repo = root.join("repo");
        Self {
            git: GitCli::new(env),
            root,
            repo,
        }
    }

    fn new() -> Self {
        let world = Self::bare_world(&[]);
        world.init(&world.repo);
        world
    }

    /// Con un primer commit.
    fn seeded() -> Self {
        let world = Self::new();
        world.commit_file("a.txt", "one\n", "first");
        world
    }

    fn command(&self, dir: &Path, args: &[&str]) -> std::process::Output {
        Command::new("git")
            .env_clear()
            .envs(
                self.git
                    .env
                    .iter()
                    .filter(|(k, _)| {
                        k != "GIT_DIR" && k != "GIT_INDEX_FILE" && k != "GIT_WORK_TREE"
                    })
                    .cloned(),
            )
            .current_dir(dir)
            .args(args)
            .output()
            .unwrap()
    }

    fn run_in(&self, dir: &Path, args: &[&str]) -> String {
        let output = self.command(dir, args);
        assert!(
            output.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8_lossy(&output.stdout)
            .trim_end()
            .to_owned()
    }

    fn run(&self, args: &[&str]) -> String {
        self.run_in(&self.repo, args)
    }

    fn init(&self, dir: &Path) {
        fs::create_dir_all(dir).unwrap();
        self.run_in(dir, &["init", "-q"]);
    }

    fn write(&self, path: &str, content: impl AsRef<[u8]>) {
        let file = self.repo.join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, content).unwrap();
    }

    fn read(&self, path: &str) -> String {
        fs::read_to_string(self.repo.join(path)).unwrap()
    }

    fn commit_file(&self, path: &str, content: &str, message: &str) -> String {
        self.write(path, content);
        self.run(&["add", "--", path]);
        self.run(&["commit", "-q", "-m", message]);
        self.head()
    }

    fn head(&self) -> String {
        self.run(&["rev-parse", "HEAD"])
    }

    fn act(&self, action: &GitAction) -> GitResult<()> {
        self.git.act(&self.repo, action, &AtomicBool::new(false))
    }

    fn done(&self, action: impl std::borrow::Borrow<GitAction>) {
        self.act(action.borrow()).unwrap();
    }

    fn fails(&self, action: impl std::borrow::Borrow<GitAction>) -> GitProblem {
        self.act(action.borrow()).unwrap_err().problem
    }

    fn state(&self) -> RepoState {
        self.git.state(&self.repo).unwrap()
    }

    /// Un remoto *bare* local como `origin`, con `main` publicada, y la copia de otra persona.
    fn with_remote(&self) -> (PathBuf, PathBuf) {
        let bare = self.root.join("remote.git");
        self.run_in(
            &self.root,
            &["init", "-q", "--bare", bare.to_str().unwrap()],
        );
        self.run(&["remote", "add", "origin", bare.to_str().unwrap()]);
        self.run(&["push", "-q", "-u", "origin", "main"]);
        let other = self.root.join("other");
        self.run_in(
            &self.root,
            &[
                "clone",
                "-q",
                bare.to_str().unwrap(),
                other.to_str().unwrap(),
            ],
        );
        (bare, other)
    }

    fn push_from(&self, other: &Path, file: &str) {
        fs::write(other.join(file), "theirs\n").unwrap();
        self.run_in(other, &["add", "-A"]);
        self.run_in(other, &["commit", "-q", "-m", "theirs"]);
        self.run_in(other, &["push", "-q"]);
    }
}

fn paths(list: &[&str]) -> Vec<String> {
    list.iter().map(|path| (*path).to_owned()).collect()
}

fn commit(message: &str) -> GitAction {
    GitAction::Commit {
        message: message.to_owned(),
        amend: false,
        allow_secrets: false,
        co_authors: Vec::new(),
    }
}

fn names(files: &[pluton_domain::git::GitFile]) -> Vec<&str> {
    files.iter().map(|file| file.path.as_str()).collect()
}

/// Regla: nunca `--no-verify`, `--no-gpg-sign`, `push --force`, `reset --hard`, `clean`, `gc` ni `config` de escritura,
/// y nada en los registros.
#[test]
fn dangerous_options_and_logging_never_appear_in_the_sources() {
    let sources = [
        include_str!("mod.rs"),
        include_str!("act.rs"),
        include_str!("read.rs"),
        include_str!("remote.rs"),
        include_str!("review.rs"),
        include_str!("run.rs"),
        include_str!("find.rs"),
        include_str!("guard.rs"),
        include_str!("copies.rs"),
        include_str!("cut.rs"),
        include_str!("extra.rs"),
        include_str!("worktree.rs"),
        include_str!("ops.rs"),
        include_str!("rebase.rs"),
        include_str!("lines.rs"),
        include_str!("conflict.rs"),
        include_str!("compare.rs"),
    ];
    for source in sources {
        let code: String = source
            .lines()
            .filter(|line| !line.trim_start().starts_with("//"))
            .collect::<Vec<_>>()
            .join("\n");
        for banned in [
            "--no-verify",
            "--no-gpg-sign",
            "--no-sign",
            "\"--force\"",
            "\"-f\", \"origin",
            "--hard",
            "\"clean\"",
            "\"gc\"",
            "tracing::",
            "println!",
            "\"sh\"",
        ] {
            assert!(!code.contains(banned), "{banned}");
        }
    }
}

/// Regla: leer no ejecuta nada del repositorio.
#[test]
fn reading_runs_nothing_that_the_repository_declares() {
    let world = World::seeded();
    let marker = world.root.join("ran");
    let spy = world.root.join("spy.sh");
    script(
        &spy,
        &format!("echo \"$0 $*\" >> {}; cat 2>/dev/null", marker.display()),
    );
    let spy = spy.to_str().unwrap();
    world.commit_file("data.bin", "x\n", "data");
    world.write(".gitattributes", "*.txt diff=spy filter=spy\n");
    for (key, value) in [
        ("core.fsmonitor", spy),
        ("diff.external", spy),
        ("diff.spy.textconv", spy),
        ("diff.spy.command", spy),
        ("filter.spy.clean", spy),
        ("filter.spy.smudge", spy),
        ("filter.spy.process", spy),
        ("filter.spy.required", "true"),
        ("log.showSignature", "true"),
        ("gpg.program", spy),
    ] {
        world.run(&["config", key, value]);
    }
    for hook in [
        "post-index-change",
        "post-checkout",
        "reference-transaction",
    ] {
        script(
            &world.repo.join(".git/hooks").join(hook),
            &format!("echo hook >> {}", marker.display()),
        );
    }
    world.write("a.txt", "one\ntwo\n");
    let sha = world.head();

    world.git.summary(&world.repo);
    let state = world.state();
    world.git.history(&world.repo, 10, None, false).unwrap();
    world
        .git
        .history(&world.repo, 10, Some("a.txt"), false)
        .unwrap();
    world.git.commit(&world.repo, &sha).unwrap();
    let diff = world
        .git
        .diff(&world.repo, Area::Unstaged, "a.txt", true)
        .unwrap();
    world.git.blame(&world.repo, "a.txt").unwrap();
    world.git.compare(&world.repo, &sha, None, true).unwrap();
    world.git.preview_merge(&world.repo, "main").unwrap();
    world.git.lost_commits(&world.repo).unwrap();
    world.git.search_code(&world.repo, "x").unwrap();
    world.git.rebase_plan(&world.repo, &sha).unwrap();

    assert!(
        !marker.exists(),
        "{}",
        fs::read_to_string(&marker).unwrap_or_default()
    );
    assert!(names(&state.unstaged).contains(&"a.txt"));
    assert_eq!(diff.file.additions, 1);
    // La comprobación vale: sin estos cuidados sí se ejecutaría.
    world.command(&world.repo, &["status"]);
    assert!(marker.exists());
}

/// Regla: las `GIT_*` heredadas que cambian de repositorio se quitan.
#[test]
fn inherited_git_variables_do_not_change_the_repository() {
    let world = World::bare_world(&[
        ("GIT_DIR", "/nonexistent/.git"),
        ("GIT_WORK_TREE", "/nonexistent"),
        ("GIT_INDEX_FILE", "/nonexistent/index"),
        ("GIT_CONFIG_PARAMETERS", "'core.bare=true'"),
        ("GIT_EXTERNAL_DIFF", "/bin/false"),
    ]);
    world.init(&world.repo);
    world.write("a.txt", "one\n");

    world.done(GitAction::StageAll);

    assert_eq!(names(&world.state().staged), ["a.txt"]);
    world.done(commit("first"));
    assert_eq!(world.run(&["log", "--format=%s"]), "first");
}

/// Regla: rutas relativas, tras `--` y al pie de la letra.
#[test]
fn strange_paths_are_taken_literally() {
    let world = World::seeded();
    for path in [
        "-x",
        "with space.txt",
        ":(glob)**",
        "*.md",
        "ñ.txt",
        "readme.md",
    ] {
        world.write(path, "x\n");
    }

    world.done(GitAction::Stage {
        paths: paths(&[":(glob)**", "-x", "*.md"]),
    });
    let mut staged: Vec<_> = names(&world.state().staged)
        .into_iter()
        .map(str::to_owned)
        .collect();
    staged.sort();
    assert_eq!(staged, ["*.md", "-x", ":(glob)**"]);
    world.done(GitAction::Unstage {
        paths: paths(&["*.md", ":(glob)**"]),
    });
    assert_eq!(names(&world.state().staged), ["-x"]);
    world.done(GitAction::StageAll);
    assert_eq!(world.state().staged.len(), 6);
    world.done(GitAction::UnstageAll);
    assert_eq!(world.state().staged.len(), 0);
    world.done(GitAction::Discard {
        paths: paths(&[":(glob)**", "-x"]),
    });
    assert!(!world.repo.join("-x").exists() && world.repo.join("readme.md").exists());
}

#[test]
fn a_rename_is_listed_shown_and_unstaged_whole() {
    let world = World::seeded();
    world.run(&["mv", "a.txt", "b.txt"]);

    let state = world.state();
    assert_eq!(state.staged[0].status, FileState::Renamed);
    assert_eq!(state.staged[0].previous_path.as_deref(), Some("a.txt"));
    let diff = world
        .git
        .diff(&world.repo, Area::Staged, "b.txt", true)
        .unwrap();
    assert_eq!(diff.file.status, FileStatus::Renamed);
    assert_eq!(diff.hunks.len(), 0);
    world.done(GitAction::Unstage {
        paths: paths(&["b.txt"]),
    });
    assert_eq!(world.state().staged.len(), 0);
}

/// Regla: mirar solo un archivo da lo mismo que mirarlos todos, también renombrado y vuelto a cambiar.
#[test]
fn a_renamed_and_changed_file_keeps_its_two_halves() {
    let world = World::seeded();
    world.write("a.txt", "one\ntwo\nthree\nfour\nfive\nsix\n");
    world.run(&["commit", "-qam", "longer"]);
    world.run(&["mv", "a.txt", "b.txt"]);
    world.write("b.txt", "one\ntwo\nthree\nfour\nfive\n6\n");
    world.write("new.txt", "new\n");

    let diff = |area, path| world.git.diff(&world.repo, area, path, true);
    let staged = diff(Area::Staged, "b.txt").unwrap();
    assert_eq!(staged.file.status, FileStatus::Renamed);
    assert_eq!(diff(Area::Unstaged, "b.txt").unwrap().hunks.len(), 1);
    let new = diff(Area::Unstaged, "new.txt").unwrap();
    assert_eq!(new.file.status, FileStatus::Added);
    assert!(diff(Area::Staged, "new.txt").is_err() && diff(Area::Unstaged, "a.txt").is_err());
}

/// Regla: lo recordado de las ramas nunca tapa un cambio: ni un commit, ni otra rama a la que seguir, ni un cambio de
/// rama en el mismo commit.
#[test]
fn remembered_branches_follow_every_change() {
    let world = World::seeded();
    let (_remote, _other) = world.with_remote();
    let main = |world: &World| {
        let mut found = world.state().branches.into_iter();
        found.find(|branch| branch.name == "main").unwrap()
    };
    let first = main(&world);
    assert_eq!(main(&world), first);

    world.commit_file("ahead.txt", "x\n", "ahead");
    let ahead = main(&world);
    assert_ne!(ahead, first);
    assert_eq!(main(&world), ahead);

    world.run(&["branch", "--unset-upstream", "main"]);
    let alone = main(&world);
    assert_eq!(alone.upstream, None);

    world.run(&["switch", "-qc", "side"]);
    assert!(!main(&world).current);
}

#[test]
fn an_empty_repository_can_stage_commit_and_undo_its_first_commit() {
    let world = World::new();
    let state = world.state();
    assert_eq!(
        (state.head, state.summary.branch.as_deref()),
        (None, Some("main"))
    );
    assert_eq!(
        world
            .git
            .history(&world.repo, 10, None, false)
            .unwrap()
            .commits
            .len(),
        0
    );
    assert_eq!(world.fails(commit("nothing")), GitProblem::NothingToCommit);
    assert_eq!(
        world.fails(GitAction::UndoCommit),
        GitProblem::NothingToCommit
    );
    world.write("a.txt", "one\n");
    world.done(GitAction::Stage {
        paths: paths(&["a.txt"]),
    });
    world.done(GitAction::Unstage {
        paths: paths(&["a.txt"]),
    });
    world.done(GitAction::StageAll);
    world.done(GitAction::UnstageAll);
    world.done(GitAction::StageAll);
    world.done(commit("first"));

    world.done(GitAction::UndoCommit);

    let state = world.state();
    assert_eq!(state.head, None);
    assert_eq!(names(&state.staged), ["a.txt"]);
}

#[test]
fn undo_keeps_the_changes_and_refuses_to_break_a_detached_head() {
    let world = World::seeded();
    let first = world.head();
    world.commit_file("a.txt", "two\n", "second");

    world.done(GitAction::UndoCommit);

    assert_eq!(world.head(), first);
    assert_eq!(world.read("a.txt"), "two\n");
    assert_eq!(names(&world.state().staged), ["a.txt"]);
    world.run(&["reset", "-q"]);
    world.run(&["checkout", "-q", "--", "a.txt"]);
    world.run(&["checkout", "-q", "--detach"]);
    assert_eq!(world.state().summary.branch, None);
    assert_eq!(world.fails(GitAction::UndoCommit), GitProblem::Invalid);
    assert_eq!(world.head(), first);
}

/// Regla: el bloque se identifica por su contenido y se aplica con los bytes originales.
#[test]
fn hunks_are_staged_byte_for_byte() {
    let world = World::new();
    let line = |index: u32| format!("line {index}\r\n");
    let mut before: Vec<u8> = (0..30).flat_map(|i| line(i).into_bytes()).collect();
    before.extend_from_slice(b"last \xff no newline");
    world.write("f.txt", &before);
    world.run(&["add", "-A"]);
    world.run(&["commit", "-q", "-m", "first"]);
    let mut first = before.clone();
    first.splice(0..line(0).len(), b"changed \xfe\r\n".iter().copied());
    let mut after = first.clone();
    after.extend_from_slice(b" \xc3 more");
    world.write("f.txt", &after);

    let diff = world
        .git
        .diff(&world.repo, Area::Unstaged, "f.txt", true)
        .unwrap();
    assert_eq!(diff.hunks.len(), 2);
    let Diff::Lines { hunks, .. } = &diff.file.diff else {
        panic!("no diff");
    };
    assert_eq!(hunks.len(), 2);
    let second = diff.hunks[1].clone();
    world.done(GitAction::StageHunk {
        path: "f.txt".to_owned(),
        hunk: second.clone(),
    });

    let indexed = world.command(&world.repo, &["show", ":f.txt"]).stdout;
    let mut expected = before.clone();
    expected.extend_from_slice(b" \xc3 more");
    assert_eq!(indexed, expected);
    assert_eq!(
        world.fails(GitAction::StageHunk {
            path: "f.txt".to_owned(),
            hunk: second,
        }),
        GitProblem::Changed
    );
    let staged = world
        .git
        .diff(&world.repo, Area::Staged, "f.txt", true)
        .unwrap();
    world.done(GitAction::UnstageHunk {
        path: "f.txt".to_owned(),
        hunk: staged.hunks[0].clone(),
    });
    assert_eq!(
        world.command(&world.repo, &["show", ":f.txt"]).stdout,
        before
    );
    assert_eq!(fs::read(world.repo.join("f.txt")).unwrap(), after);
}

/// Regla: el id de un bloque no vale si el contenido ha cambiado.
#[test]
fn a_hunk_that_changed_since_it_was_seen_is_not_applied() {
    let world = World::seeded();
    world.write("a.txt", "two\n");
    let seen = world
        .git
        .diff(&world.repo, Area::Unstaged, "a.txt", true)
        .unwrap();
    world.write("a.txt", "three\n");

    let action = GitAction::StageHunk {
        path: "a.txt".to_owned(),
        hunk: seen.hunks[0].clone(),
    };

    assert_eq!(world.fails(action), GitProblem::Changed);
    assert_eq!(world.state().staged.len(), 0);
}

/// Regla: descartar deja antes una copia recuperable.
#[test]
fn discarding_leaves_a_copy_that_brings_everything_back() {
    let world = World::seeded();
    world.commit_file("gone.txt", "keep\n", "second");
    world.write("a.txt", "edited\n");
    fs::remove_file(world.repo.join("gone.txt")).unwrap();
    world.write("new.txt", "brand new\n");

    world.done(GitAction::Discard {
        paths: paths(&["a.txt", "gone.txt", "new.txt"]),
    });

    assert_eq!(
        (
            world.read("a.txt").as_str(),
            world.read("gone.txt").as_str()
        ),
        ("one\n", "keep\n")
    );
    assert!(!world.repo.join("new.txt").exists());
    let stashes = world.state().stashes;
    assert_eq!(stashes.len(), 2);
    assert!(stashes.iter().all(|stash| stash.backup));
    for stash in stashes {
        world.done(GitAction::StashApply {
            sha: stash.sha,
            remove: false,
        });
    }
    assert_eq!(world.read("a.txt"), "edited\n");
    assert_eq!(world.read("new.txt"), "brand new\n");
    assert!(!world.repo.join("gone.txt").exists());
}

/// Regla: si la copia falla, no se descarta nada.
#[test]
fn nothing_is_discarded_when_the_copy_cannot_be_made() {
    // Sin ningún commit, git no puede guardar aparte.
    let world = World::new();
    world.write("new.txt", "brand new\n");

    let failed = world.act(&GitAction::Discard {
        paths: paths(&["new.txt"]),
    });

    assert!(failed.is_err());
    assert_eq!(world.read("new.txt"), "brand new\n");
}

/// Regla: con credenciales en lo preparado se avisa; los falsos positivos no.
#[test]
fn a_commit_with_credentials_is_stopped_until_it_is_allowed() {
    let world = World::seeded();
    let token = format!("ghp_{}", "a1B2".repeat(9));
    world.write(
        "config.rs",
        format!("let password = read();\nconst KEY: &str = \"{token}\";\n"),
    );
    world.write(".env", "MODE=dev\n");
    world.write("notes.txt", "token: ask the team\nsession_key = user.key\n");
    world.done(GitAction::StageAll);

    let refused = world.act(&commit("add")).unwrap_err();

    assert_eq!(refused.problem, GitProblem::Secrets);
    let listed = refused.output.unwrap();
    assert_eq!(listed, ".env\nconfig.rs");
    assert_eq!(world.run(&["rev-list", "--count", "HEAD"]), "1");
    world.done(GitAction::Commit {
        message: "add".to_owned(),
        amend: false,
        allow_secrets: true,
        co_authors: Vec::new(),
    });
    assert_eq!(world.run(&["rev-list", "--count", "HEAD"]), "2");
}

/// Regla: los *hooks* se ejecutan y, si fallan, no hay commit.
#[test]
fn a_failing_hook_stops_the_commit() {
    let world = World::seeded();
    script(
        &world.repo.join(".git/hooks/pre-commit"),
        "echo 'lint failed' >&2; exit 1",
    );
    world.write("a.txt", "two\n");
    world.done(GitAction::StageAll);

    let failed = world.act(&commit("second")).unwrap_err();

    assert_eq!(failed.problem, GitProblem::HookFailed);
    assert!(failed.output.unwrap().contains("lint failed"));
    assert_eq!(world.run(&["rev-list", "--count", "HEAD"]), "1");
}

/// Regla: la firma de la persona no se salta.
#[test]
fn signing_is_never_skipped_and_a_missing_author_is_told() {
    let world = World::seeded();
    let gpg = world.root.join("gpg.sh");
    script(&gpg, "exit 1");
    world.run(&["config", "commit.gpgsign", "true"]);
    world.run(&["config", "gpg.program", gpg.to_str().unwrap()]);
    world.write("a.txt", "two\n");
    world.done(GitAction::StageAll);
    assert!(world.state().signs);
    assert_eq!(world.fails(commit("second")), GitProblem::SigningFailed);
    assert_eq!(world.run(&["rev-list", "--count", "HEAD"]), "1");

    world.run(&["config", "commit.gpgsign", "false"]);
    fs::write(
        world.root.join("home/.gitconfig"),
        "[user]\n\tuseConfigOnly = true\n",
    )
    .unwrap();
    assert_eq!(world.state().author, None);
    assert_eq!(world.fails(commit("second")), GitProblem::NoAuthor);
}

#[test]
fn amending_without_a_message_keeps_it() {
    let world = World::seeded();
    world.write("b.txt", "b\n");
    world.done(GitAction::StageAll);

    world.done(GitAction::Commit {
        message: String::new(),
        amend: true,
        allow_secrets: false,
        co_authors: Vec::new(),
    });

    assert_eq!(world.run(&["log", "--format=%s"]), "first");
    let state = world.state();
    assert_eq!(state.last_message.as_deref(), Some("first"));
    assert_eq!(state.author.as_deref(), Some("Ana Example"));
}

/// Regla: `index.lock` no se borra nunca.
#[test]
fn a_locked_repository_is_reported_and_the_lock_stays() {
    let world = World::seeded();
    world.write("a.txt", "two\n");
    let lock = world.repo.join(".git/index.lock");
    fs::write(&lock, "").unwrap();

    assert_eq!(world.fails(GitAction::StageAll), GitProblem::Locked);
    assert!(lock.exists());
    // Mirar sigue funcionando.
    assert_eq!(world.state().unstaged.len(), 1);
}

/// Regla: borrar nunca la actual, y sin `force` nunca pierde commits.
#[test]
fn branches_are_created_switched_renamed_and_deleted_safely() {
    let world = World::seeded();
    let first = world.head();
    world.done(GitAction::CreateBranch {
        name: "topic".to_owned(),
        from: Some(first),
        switch: true,
    });
    world.commit_file("t.txt", "t\n", "topic");
    assert_eq!(
        world.fails(GitAction::CreateBranch {
            name: "topic".to_owned(),
            from: None,
            switch: false,
        }),
        GitProblem::BranchExists
    );
    world.done(GitAction::SwitchBranch {
        name: "main".to_owned(),
    });
    assert_eq!(
        world.fails(GitAction::DeleteBranch {
            name: "main".to_owned(),
            force: true,
        }),
        GitProblem::Invalid
    );
    world.done(GitAction::RenameBranch {
        name: "topic".to_owned(),
        new_name: "renamed".to_owned(),
    });
    let delete = |force| GitAction::DeleteBranch {
        name: "renamed".to_owned(),
        force,
    };
    assert_eq!(world.fails(delete(false)), GitProblem::BranchNotMerged);
    let state = world.state();
    assert!(state.branches[0].current && state.branches[0].name == "main");
    assert!(!state.branches[1].merged);
    world.done(delete(true));
    assert_eq!(world.state().branches.len(), 1);
    assert_eq!(
        world.fails(GitAction::SwitchBranch {
            name: "nope".to_owned()
        }),
        GitProblem::Changed
    );
}

/// Dos ramas que cambian la misma línea.
fn diverged() -> World {
    let world = World::seeded();
    world.run(&["switch", "-q", "-c", "topic"]);
    world.commit_file("a.txt", "topic\n", "topic");
    world.run(&["switch", "-q", "main"]);
    world.commit_file("a.txt", "main\n", "main");
    world
}

/// Regla: cambiar de rama, mezclar y recolocar no pierden cambios sin guardar.
#[test]
fn unsaved_changes_are_never_overwritten() {
    let world = diverged();
    world.write("a.txt", "unsaved\n");
    for action in [
        GitAction::SwitchBranch {
            name: "topic".to_owned(),
        },
        GitAction::Merge {
            branch: "topic".to_owned(),
        },
        GitAction::Rebase {
            onto: "topic".to_owned(),
        },
        GitAction::CherryPick {
            sha: world.run(&["rev-parse", "topic"]),
        },
        GitAction::Revert { sha: world.head() },
    ] {
        assert_eq!(world.fails(action), GitProblem::DirtyTree);
        assert_eq!(world.read("a.txt"), "unsaved\n");
    }
}

#[test]
fn a_merge_conflict_is_resolved_by_side_or_by_hand() {
    let world = diverged();
    let merge = || GitAction::Merge {
        branch: "topic".to_owned(),
    };
    assert_eq!(world.fails(merge()), GitProblem::Conflicts);
    let state = world.state();
    assert_eq!(state.operation, Some(Operation::Merge));
    assert_eq!(names(&state.conflicts), ["a.txt"]);
    assert_eq!(state.summary.conflicts, 1);
    for action in [
        GitAction::StageAll,
        GitAction::Stage {
            paths: paths(&["a.txt"]),
        },
        GitAction::ContinueOperation,
        commit("merge"),
        GitAction::ResolveConflict {
            path: "a.txt".to_owned(),
            side: ConflictSide::AsIs,
        },
        GitAction::UndoCommit,
    ] {
        assert_eq!(world.fails(action), GitProblem::Conflicts);
    }
    world
        .git
        .diff(&world.repo, Area::Unstaged, "a.txt", true)
        .unwrap();
    world.done(GitAction::AbortOperation);
    assert_eq!(world.state().operation, None);
    assert_eq!(world.read("a.txt"), "main\n");

    assert_eq!(world.fails(merge()), GitProblem::Conflicts);
    world.done(GitAction::ResolveConflict {
        path: "a.txt".to_owned(),
        side: ConflictSide::Incoming,
    });
    world.done(GitAction::ContinueOperation);
    assert_eq!(world.read("a.txt"), "topic\n");
    assert_eq!(world.state().operation, None);
}

#[test]
fn while_rebasing_current_means_the_branch_being_moved() {
    let world = diverged();
    assert_eq!(
        world.fails(GitAction::Rebase {
            onto: "topic".to_owned()
        }),
        GitProblem::Conflicts
    );
    assert_eq!(world.state().operation, Some(Operation::Rebase));

    world.done(GitAction::ResolveConflict {
        path: "a.txt".to_owned(),
        side: ConflictSide::Current,
    });
    assert_eq!(world.read("a.txt"), "main\n");
    world.done(GitAction::ContinueOperation);
    assert_eq!(world.state().operation, None);
}

#[test]
fn cherry_pick_and_revert_can_conflict_and_be_abandoned() {
    let world = diverged();
    let topic = world.run(&["rev-parse", "topic"]);
    assert_eq!(
        world.fails(GitAction::CherryPick { sha: topic }),
        GitProblem::Conflicts
    );
    assert_eq!(world.state().operation, Some(Operation::CherryPick));
    world.done(GitAction::AbortOperation);

    let before = world.head();
    world.commit_file("a.txt", "newer\n", "newer");
    assert_eq!(
        world.fails(GitAction::Revert { sha: before }),
        GitProblem::Conflicts
    );
    assert_eq!(world.state().operation, Some(Operation::Revert));
    world.done(GitAction::AbortOperation);
    world.done(GitAction::Revert { sha: world.head() });
    assert_eq!(world.read("a.txt"), "main\n");
    assert_eq!(
        world.fails(GitAction::CherryPick {
            sha: "0".repeat(40)
        }),
        GitProblem::Changed
    );
}

#[test]
fn reset_tags_and_stashes() {
    let world = World::seeded();
    let first = world.head();
    let second = world.commit_file("a.txt", "two\n", "second");
    world.done(GitAction::ResetTo {
        sha: first.clone(),
        mode: ResetMode::Soft,
    });
    assert_eq!(world.state().staged.len(), 1);
    world.done(commit("second again"));
    world.done(GitAction::ResetTo {
        sha: first.clone(),
        mode: ResetMode::Mixed,
    });
    assert_eq!(world.read("a.txt"), "two\n");
    assert_eq!(world.state().unstaged.len(), 1);

    world.done(GitAction::CreateTag {
        name: "v1".to_owned(),
        sha: first.clone(),
        message: None,
    });
    world.done(GitAction::CreateTag {
        name: "v2".to_owned(),
        sha: second,
        message: Some("release".to_owned()),
    });
    let tags = world.state().tags;
    assert_eq!(tags.len(), 2);
    assert!(tags.iter().any(|tag| tag.name == "v1" && tag.sha == first));
    world.done(GitAction::DeleteTag {
        name: "v1".to_owned(),
    });

    world.done(GitAction::StashSave {
        message: "-wip".to_owned(),
        untracked: true,
    });
    assert_eq!(
        world.fails(GitAction::StashSave {
            message: String::new(),
            untracked: true,
        }),
        GitProblem::NothingToCommit
    );
    let stash = world.state().stashes.remove(0);
    assert!(!stash.backup && stash.message.ends_with("-wip"));
    world.done(GitAction::StashApply {
        sha: stash.sha.clone(),
        remove: true,
    });
    assert_eq!(world.read("a.txt"), "two\n");
    assert_eq!(
        world.fails(GitAction::StashDrop { sha: stash.sha }),
        GitProblem::Changed
    );
}

#[test]
fn fetch_pull_push_and_tags_against_a_remote() {
    let world = World::seeded();
    assert_eq!(
        world.fails(GitAction::Fetch { any_key: false }),
        GitProblem::NoRemote
    );
    let (bare, other) = world.with_remote();
    world.push_from(&other, "o.txt");
    let pull = |mode| GitAction::Pull {
        mode,
        any_key: false,
    };
    let push = |replace| GitAction::Push {
        replace,
        any_key: false,
        allow_secrets: false,
    };

    world.done(GitAction::Fetch { any_key: false });
    let state = world.state();
    assert_eq!(state.summary.behind, 1);
    assert!(state.fetched_at.is_some() && state.remotes == ["origin"]);
    world.done(pull(PullMode::FastForward));
    assert!(world.state().last_pushed);

    world.push_from(&other, "p.txt");
    world.commit_file("mine.txt", "m\n", "mine");
    assert_eq!(world.fails(push(false)), GitProblem::RemoteAhead);
    assert_eq!(
        world.fails(pull(PullMode::FastForward)),
        GitProblem::Diverged
    );
    world.done(pull(PullMode::Rebase));
    world.done(push(false));

    world.done(GitAction::CreateTag {
        name: "v1".to_owned(),
        sha: world.head(),
        message: None,
    });
    world.done(GitAction::PushTag {
        name: "v1".to_owned(),
        any_key: false,
        allow_secrets: false,
    });
    assert_eq!(world.run_in(&bare, &["tag"]), "v1");
}

/// Regla: reemplazar solo con `--force-with-lease` y sin pisar lo que no se ha visto.
#[test]
fn replacing_never_overwrites_work_of_others() {
    let world = World::seeded();
    let (bare, other) = world.with_remote();
    world.push_from(&other, "theirs.txt");
    world.commit_file("mine.txt", "m\n", "mine");
    let replace = || GitAction::Push {
        replace: true,
        any_key: false,
        allow_secrets: false,
    };
    assert_eq!(world.fails(replace()), GitProblem::RemoteAhead);
    // Ni siquiera después de traerlo, mientras no se haya incorporado.
    world.done(GitAction::Fetch { any_key: false });
    assert_eq!(world.fails(replace()), GitProblem::RemoteAhead);
    assert_eq!(world.run_in(&bare, &["log", "-1", "--format=%s"]), "theirs");

    // Corregir lo propio sí se puede.
    world.run(&["pull", "-q", "--rebase"]);
    world.run(&["push", "-q"]);
    world.run(&["commit", "-q", "--amend", "-m", "mine, fixed"]);
    world.done(replace());
    assert_eq!(
        world.run_in(&bare, &["log", "-1", "--format=%s"]),
        "mine, fixed"
    );
}

#[test]
fn a_new_branch_is_published_under_its_own_name() {
    let world = World::seeded();
    let (bare, _) = world.with_remote();
    let main = world.run_in(&bare, &["rev-parse", "main"]);
    // Sigue a `main` del remoto: no por eso se sube allí.
    world.run(&["switch", "-q", "-c", "topic", "--track", "origin/main"]);
    world.commit_file("t.txt", "t\n", "topic");

    world.done(GitAction::Push {
        replace: false,
        any_key: false,
        allow_secrets: false,
    });

    assert_eq!(world.run_in(&bare, &["rev-parse", "main"]), main);
    assert_eq!(world.run_in(&bare, &["rev-parse", "topic"]), world.head());
    assert_eq!(world.state().upstream.as_deref(), Some("origin/topic"));

    world.run(&["switch", "-q", "main"]);
    world.run(&["branch", "-q", "-D", "topic"]);
    world.done(GitAction::TrackBranch {
        remote_branch: "origin/topic".to_owned(),
    });
    assert_eq!(world.state().summary.branch.as_deref(), Some("topic"));
}

/// Un remoto SSH y un `ssh` que solo anota que se ha intentado conectar.
fn ssh_world(agent_exit: u8) -> (World, PathBuf) {
    let root_marker = |world: &World| world.root.join("connected");
    let world = World::seeded();
    let marker = root_marker(&world);
    let ssh = world.root.join("ssh.sh");
    // `-G` es git preguntando qué clase de `ssh` es: no conecta.
    script(
        &ssh,
        &format!(
            "[ \"$1\" = -G ] && exit 1; echo try >> {}; exit 255",
            marker.display()
        ),
    );
    script(
        &world.root.join("bin/ssh-add"),
        &format!("exit {agent_exit}"),
    );
    world.run(&["config", "core.sshCommand", ssh.to_str().unwrap()]);
    world.run(&[
        "remote",
        "add",
        "origin",
        "git@example.test:example-org/app.git",
    ]);
    world.run(&["config", "branch.main.remote", "origin"]);
    world.run(&["config", "branch.main.merge", "refs/heads/main"]);
    (world, marker)
}

/// Regla: con el agente sin claves no se llega a conectar.
#[test]
fn an_empty_agent_never_connects() {
    let (world, marker) = ssh_world(1);
    world.run(&["tag", "v1"]);
    let any_key = false;
    for action in [
        GitAction::Fetch { any_key },
        GitAction::Pull {
            mode: PullMode::Merge,
            any_key,
        },
        GitAction::Push {
            replace: false,
            any_key,
            allow_secrets: false,
        },
        GitAction::PushTag {
            name: "v1".to_owned(),
            any_key,
            allow_secrets: false,
        },
    ] {
        assert_eq!(world.fails(action), GitProblem::AgentEmpty);
    }
    let clone = world.git.clone_into(
        "git@example.test:example-org/app.git",
        &world.root.join("clone"),
        &AtomicBool::new(false),
    );
    assert_eq!(clone.unwrap_err().problem, GitProblem::AgentEmpty);
    assert!(!marker.exists());

    // Si la persona lo pide, un solo intento.
    assert!(world.act(&GitAction::Fetch { any_key: true }).is_err());
    assert_eq!(fs::read_to_string(marker).unwrap(), "try\n");
}

/// Regla: un solo intento, sin reintentos.
#[test]
fn with_keys_there_is_exactly_one_attempt() {
    let (world, marker) = ssh_world(0);

    assert!(world.act(&GitAction::Fetch { any_key: false }).is_err());

    assert_eq!(fs::read_to_string(marker).unwrap(), "try\n");
}

/// Regla: límite de tiempo, cancelable, y terminan también los hijos.
#[test]
fn a_running_action_can_be_cancelled_or_times_out_with_its_children() {
    for by_timeout in [false, true] {
        let mut world = World::seeded();
        world.with_remote();
        let marker = world.root.join("survived");
        script(
            &world.repo.join(".git/hooks/pre-push"),
            &format!("(sleep 3; echo x > {}) & wait", marker.display()),
        );
        world.commit_file("b.txt", "b\n", "b");
        if by_timeout {
            world.git.timeout = Duration::from_secs(1);
        }
        let cancel = AtomicBool::new(false);
        let started = Instant::now();
        let push = GitAction::Push {
            replace: false,
            any_key: false,
            allow_secrets: false,
        };

        let failed = std::thread::scope(|scope| {
            if !by_timeout {
                scope.spawn(|| {
                    std::thread::sleep(Duration::from_millis(700));
                    cancel.store(true, Ordering::Relaxed);
                });
            }
            world.git.act(&world.repo, &push, &cancel).unwrap_err()
        });

        let expected = if by_timeout {
            GitProblem::TimedOut
        } else {
            GitProblem::Cancelled
        };
        assert_eq!(failed.problem, expected);
        assert!(started.elapsed() < Duration::from_secs(3));
        std::thread::sleep(Duration::from_secs(3));
        assert!(!marker.exists());
    }
}

/// Regla: la salida no lleva credenciales, controles ni la carpeta personal.
#[test]
fn what_git_says_comes_out_clean() {
    let world = World::seeded();
    let secret = format!("ghp_{}", "c3D4".repeat(9));
    script(
        &world.repo.join(".git/hooks/pre-commit"),
        &format!(
            "printf '\\033[31mhttps://user:{secret}@example.test/x\\033[0m %s\\n' \"$HOME/private\" >&2; exit 1"
        ),
    );
    world.write("a.txt", "two\n");
    world.done(GitAction::StageAll);

    let output = world.act(&commit("x")).unwrap_err().output.unwrap();

    assert!(
        !output.contains(&secret) && !output.contains('\u{1b}'),
        "{output}"
    );
    assert!(output.contains("~/private"), "{output}");
}

/// Regla: diferencias y contenidos tapados; los archivos de credenciales no salen.
#[test]
fn contents_are_masked_and_secret_files_withheld() {
    let world = World::seeded();
    let secret = format!("ghp_{}", "e5F6".repeat(9));
    world.commit_file(
        "code.rs",
        &format!("const T: &str = \"{secret}\";\n"),
        "code",
    );
    world.commit_file(".env", "PASSWORD=hunter22222\n", "env");
    let sha = world.head();
    world.write("code.rs", format!("const T: &str = \"{secret}x\";\n"));
    world.write(".env", "PASSWORD=other\n");
    world.write("new.bin", [0_u8, 1, 2]);

    let shown = |area, path| world.git.diff(&world.repo, area, path, true).unwrap();
    let Diff::Lines { hunks, .. } = shown(Area::Unstaged, "code.rs").file.diff else {
        panic!("no diff");
    };
    assert!(
        hunks[0]
            .lines
            .iter()
            .all(|line| !line.text.contains(&secret))
    );
    let env = shown(Area::Unstaged, ".env");
    assert_eq!(env.file.diff, Diff::Withheld(NoDiff::SecretsFile));
    assert_eq!(env.hunks.len(), 0);
    assert_eq!(
        shown(Area::Unstaged, "new.bin").file.diff,
        Diff::Withheld(NoDiff::Binary)
    );
    let blame = world.git.blame(&world.repo, "code.rs").unwrap();
    assert!(!blame.lines[0].text.contains(&secret));
    assert!(world.git.blame(&world.repo, ".env").unwrap().withheld);
    let detail = world.git.commit(&world.repo, &sha).unwrap();
    assert_eq!(detail.files[0].diff, Diff::Withheld(NoDiff::SecretsFile));
    assert!(world.state().unstaged.iter().any(|file| file.sensitive));
}

/// Regla: nada se lee fuera del repositorio, ni por un enlace simbólico.
#[test]
fn a_symbolic_link_does_not_lead_outside() {
    let world = World::seeded();
    let outside = world.root.join("outside");
    fs::create_dir_all(&outside).unwrap();
    fs::write(outside.join("f.txt"), "private\n").unwrap();
    world.commit_file("dir/f.txt", "inside\n", "dir");
    fs::remove_dir_all(world.repo.join("dir")).unwrap();
    std::os::unix::fs::symlink(&outside, world.repo.join("dir")).unwrap();

    let blame = world.git.blame(&world.repo, "dir/f.txt").unwrap();

    assert!(blame.withheld && blame.lines.is_empty());
    let diff = world
        .git
        .diff(&world.repo, Area::Unstaged, "dir/f.txt", true)
        .unwrap();
    assert!(!format!("{:?}", diff.file).contains("private"));
    let Diff::Lines { hunks, .. } = diff.file.diff else {
        return;
    };
    assert!(
        hunks
            .iter()
            .flat_map(|h| &h.lines)
            .all(|line| line.text != "private")
    );
}

#[test]
fn history_shows_branches_tags_and_the_commit_detail() {
    let world = diverged();
    let (_, _) = world.with_remote();
    world.run(&["tag", "v1"]);
    world.run(&[
        "remote",
        "set-url",
        "origin",
        "git@github.com:example-org/app.git",
    ]);

    let history = world.git.history(&world.repo, 10, None, false).unwrap();

    assert_eq!(history.commits.len(), 3);
    assert!(!history.truncated);
    let main = history
        .commits
        .iter()
        .find(|c| c.message == "main")
        .unwrap();
    assert_eq!(main.branches, ["main"]);
    assert_eq!(main.remote_branches, ["origin/main"]);
    assert_eq!(main.tags, ["v1"]);
    assert_eq!(history.commits.last().unwrap().message, "first");
    let short = world.git.history(&world.repo, 1, None, false).unwrap();
    assert!(short.truncated && short.commits.len() == 1);
    let detail = world.git.commit(&world.repo, &main.sha).unwrap();
    assert_eq!(detail.title, "main");
    assert_eq!(detail.files[0].path, "a.txt");
    assert_eq!(
        (detail.files[0].additions, detail.files[0].deletions),
        (1, 1)
    );
    assert_eq!(
        detail.url,
        Some(format!(
            "https://github.com/example-org/app/commit/{}",
            main.sha
        ))
    );
    assert_eq!(
        world.state().summary.github.as_deref(),
        Some("example-org/app")
    );
    let root = history.commits.last().unwrap().sha.clone();
    assert_eq!(world.git.commit(&world.repo, &root).unwrap().files.len(), 1);
}

#[test]
fn missing_broken_untrusted_and_worktree_repositories() {
    let world = World::seeded();
    let problem = |path: &Path| world.git.summary(path).problem;
    assert_eq!(
        problem(&world.root.join("nope")),
        Some(RepoProblem::Missing)
    );
    assert_eq!(
        problem(&world.root.join("home")),
        Some(RepoProblem::NotARepo)
    );
    assert_eq!(
        world
            .git
            .state(&world.root.join("home"))
            .unwrap_err()
            .problem,
        GitProblem::RepoUnavailable
    );
    let tree = world.root.join("tree");
    world.run(&[
        "worktree",
        "add",
        "-q",
        "-b",
        "side",
        tree.to_str().unwrap(),
    ]);
    fs::write(tree.join("a.txt"), "side\n").unwrap();
    let summary = world.git.summary(&tree);
    assert_eq!(
        (summary.branch.as_deref(), summary.changed),
        (Some("side"), 1)
    );
    world
        .git
        .act(&tree, &GitAction::StageAll, &AtomicBool::new(false))
        .unwrap();
    assert_eq!(world.git.state(&tree).unwrap().staged.len(), 1);

    let other = World::bare_world(&[("GIT_TEST_ASSUME_DIFFERENT_OWNER", "1")]);
    assert_eq!(
        other.git.summary(&world.repo).problem,
        Some(RepoProblem::NotTrusted)
    );
}

#[test]
fn a_clone_uses_the_rewrites_of_the_person_and_cleans_nothing_else() {
    let world = World::seeded();
    let (bare, _) = world.with_remote();
    fs::write(
        world.root.join("home/.gitconfig"),
        format!(
            "[user]\n\tname = Ana\n\temail = ana@example.test\n[url \"{}\"]\n\tinsteadOf = https://github.com/example-org/app.git\n",
            bare.display()
        ),
    )
    .unwrap();
    let target = world.root.join("cloned");
    let clone = || {
        world.git.clone_into(
            "https://github.com/example-org/app.git",
            &target,
            &AtomicBool::new(false),
        )
    };

    clone().unwrap();

    assert!(target.join("a.txt").exists());
    assert!(clone().is_err());
    assert!(target.join("a.txt").exists());
    assert!(world.git.version().is_some());
}

#[test]
fn the_search_stays_shallow_and_does_not_follow_links() {
    let world = World::bare_world(&[]);
    let root = world.root.join("search");
    for path in [
        "one",
        "a/b/c/d/five",
        "a/b/c/d/e/six",
        "one/inner",
        "node_modules/x",
        "target/y",
        ".cache/z",
    ] {
        fs::create_dir_all(root.join(path)).unwrap();
        world.init(&root.join(path));
    }
    std::os::unix::fs::symlink(root.join("one"), root.join("link")).unwrap();

    let found = world.git.find(&root);

    assert_eq!(found.paths, [root.join("a/b/c/d/five"), root.join("one")]);
    assert!(!found.truncated);
    assert_eq!(world.git.find(&root.join("one")).paths, [root.join("one")]);
}

mod extras;
mod history_tools;
mod interrupted;
mod journal;
mod line_tools;
mod patches;
mod polling;
mod rebasing;
mod regressions;
mod reviewing;
mod second_look;
