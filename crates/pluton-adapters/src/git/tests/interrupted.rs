//! Cancelar o cerrar a destiempo: nunca falta ni se repite un commit, y nada de la persona se toca.

use std::thread;

use super::*;

const SLOW: usize = 4;

impl World {
    fn lines(&self, args: &[&str]) -> String {
        let output = self.command(&self.repo, args);
        String::from_utf8_lossy(&output.stdout)
            .trim_end()
            .to_owned()
    }

    fn subjects(&self, revision: &str) -> String {
        self.lines(&["log", "--format=%s", revision, "--"])
            .replace('\n', " ")
    }

    fn cut_after(&self, millis: u64, action: &GitAction) -> GitResult<()> {
        let cancel = AtomicBool::new(false);
        thread::scope(|scope| {
            scope.spawn(|| {
                thread::sleep(Duration::from_millis(millis));
                cancel.store(true, Ordering::Relaxed);
            });
            self.git.act(&self.repo, action, &cancel)
        })
    }

    /// Los archivos `*.slow` tardan en escribirse: así se puede cortar en medio. El filtro es de la persona.
    fn slow(&self, seconds: &str) {
        let global = self.root.join("home/.gitconfig");
        let config = format!(
            "{}[filter \"meter\"]\n\tsmudge = \"sleep {seconds}; cat\"\n\tclean = cat\n",
            fs::read_to_string(&global).unwrap()
        );
        fs::write(global, config).unwrap();
        self.write(".git/info/attributes", "*.slow filter=meter\n");
    }

    fn fast(&self) {
        fs::remove_file(self.repo.join(".git/info/attributes")).unwrap();
    }
}

/// `main` con `c0` (choca con `t`) y varios commits propios detrás.
fn diverged_with_slow_files() -> World {
    let world = World::seeded();
    world.run(&["switch", "-q", "-c", "t"]);
    world.commit_file("a.txt", "t\n", "t");
    world.run(&["switch", "-q", "main"]);
    world.commit_file("a.txt", "m\n", "c0");
    for number in 1..=SLOW {
        world.commit_file(&format!("m{number}.slow"), "m\n", &format!("c{number}"));
    }
    world
}

const REBASED: &str = "c4 c3 c2 c1 c0 t first";
const ORIGINAL: &str = "c4 c3 c2 c1 c0 first";

fn at_every<F: Fn(u64) + Sync>(instants: &[u64], each: F) {
    thread::scope(|scope| {
        for &instant in instants {
            let each = &each;
            scope.spawn(move || each(instant));
        }
    });
}

fn stopped_rebase() -> (World, String) {
    let world = diverged_with_slow_files();
    let head = world.head();
    assert_eq!(
        world.fails(GitAction::Rebase { onto: "t".into() }),
        GitProblem::Conflicts
    );
    world.done(GitAction::ResolveConflict {
        path: "a.txt".into(),
        side: ConflictSide::Current,
    });
    (world, head)
}

/// `main` y `t`, con archivos lentos en `t`; devuelve el commit de `t`.
fn with_slow_branch() -> (World, String) {
    let world = World::seeded();
    world.commit_file("b.txt", "b\n", "b");
    world.commit_file("d.txt", "d\n", "d");
    world.run(&["switch", "-q", "-c", "t"]);
    world.write("b.txt", "other\n");
    for number in 1..=SLOW {
        world.write(&format!("n/{number}.slow"), "n\n");
    }
    world.run(&["add", "-A"]);
    world.run(&["commit", "-q", "-m", "many"]);
    let sha = world.head();
    world.run(&["switch", "-q", "main"]);
    world.commit_file("m.txt", "m\n", "m");
    (world, sha)
}

fn moving(sha: &str) -> [GitAction; 4] {
    [
        GitAction::SwitchBranch { name: "t".into() },
        GitAction::Merge { branch: "t".into() },
        GitAction::CherryPick { sha: sha.into() },
        GitAction::Rebase { onto: "t".into() },
    ]
}

#[test]
fn once_started_it_finishes_even_if_cancelled() {
    at_every(&[250, 500, 800], |instant| {
        for number in 0..4 {
            let (world, sha) = with_slow_branch();
            let action = &moving(&sha)[number];
            world.slow("0.3");
            // O no llegó a empezar o terminó: nunca a medias.
            let head = world.head();
            let done = world.cut_after(instant, action);
            let label = format!("{number} {instant}");
            assert_eq!(world.state().operation, None, "{label}");
            assert_eq!(
                world.lines(&["status", "--porcelain", "-uall"]),
                "",
                "{label}"
            );
            match done {
                Ok(()) => assert_eq!(world.read("n/4.slow"), "n\n", "{label}"),
                Err(failure) => {
                    assert_eq!(failure.problem, GitProblem::Cancelled, "{label}");
                    assert_eq!(world.head(), head, "{label}");
                }
            }
        }
    });
}

#[test]
fn cancelled_before_starting_touches_nothing() {
    let (world, sha) = with_slow_branch();
    // Igual que en la otra rama: antes se tomaba por un resto de git.
    world.write("b.txt", "other\n");
    fs::remove_file(world.repo.join("d.txt")).unwrap();
    let before = world.lines(&["status", "--porcelain", "-uall"]);
    let head = world.head();

    for action in moving(&sha) {
        let failure = world
            .git
            .act(&world.repo, &action, &AtomicBool::new(true))
            .unwrap_err();

        assert_eq!(failure.problem, GitProblem::Cancelled);
        assert_eq!(world.lines(&["status", "--porcelain", "-uall"]), before);
        assert_eq!(world.read("b.txt"), "other\n");
        assert_eq!(world.head(), head);
    }
}

#[test]
fn nothing_new_starts_with_something_half_done() {
    let (world, _) = stopped_rebase();
    world.write("a.txt", "by hand\n");
    world.run(&["add", "a.txt"]);
    let sha = world.lines(&["rev-parse", "t"]);
    let revert = GitAction::Revert { sha: sha.clone() };
    let pull = GitAction::Pull {
        mode: PullMode::Rebase,
        any_key: false,
    };
    let [_, merge, pick, rebase] = moving(&sha);

    for action in [merge, pick, rebase, revert, pull] {
        assert_eq!(world.fails(action), GitProblem::NotPossible);
        assert_eq!(world.state().operation, Some(Operation::Rebase));
        assert_eq!(world.lines(&["show", ":a.txt"]), "by hand");
        assert_eq!(world.read("a.txt"), "by hand\n");
    }
    world.done(GitAction::ContinueOperation);
    assert_eq!(world.subjects("main"), REBASED);
}

/// El plazo larguísimo (o cerrar la aplicación): no se limpia nada y ya no deja continuar, que se saltaría un commit.
#[test]
fn a_rebase_that_never_answered_can_only_be_aborted() {
    at_every(&[60, 100, 150], |instant| {
        for resumed in [true, false] {
            let (mut world, head) = stopped_rebase();
            let action = if resumed {
                GitAction::ContinueOperation
            } else {
                world.run(&["rebase", "--abort"]);
                world.run(&["switch", "-q", "t"]);
                world.run(&["reset", "-q", "--hard", "HEAD~1"]);
                world.commit_file("t.txt", "t\n", "t");
                world.run(&["switch", "-q", "main"]);
                GitAction::Rebase { onto: "t".into() }
            };
            world.slow("0.5");
            // Seis veces esto: siempre con pasos por delante.
            world.git.timeout = Duration::from_millis(instant);
            let failure = world.git.act(&world.repo, &action, &AtomicBool::new(false));
            world.git.timeout = Duration::from_secs(60);
            world.fast();
            let label = format!("resumed={resumed} {instant}");
            let Err(failure) = failure else {
                panic!("{label}: finished");
            };
            assert_eq!(failure.problem, GitProblem::TimedOut, "{label}");
            assert_eq!(world.lines(&["rev-parse", "main"]), head, "{label}");
            if world.state().operation.is_none() {
                // Se paró antes de empezar.
                continue;
            }
            assert_eq!(
                world.fails(GitAction::ContinueOperation),
                GitProblem::NotPossible,
                "{label}"
            );
            // Los restos los quita la persona: la aplicación no adivina cuáles son.
            world.run(&["clean", "-q", "-f"]);
            world.run(&["restore", "."]);
            world.done(GitAction::AbortOperation);
            assert_eq!(world.head(), head, "{label}");
            assert_eq!(world.subjects("main"), ORIGINAL, "{label}");
        }
    });
}

#[test]
fn after_aborting_the_mark_is_gone() {
    let (world, head) = stopped_rebase();
    world.write(".git/pluton-rebasing", &head);
    world.write("a.txt", "m\n");
    world.run(&["add", "a.txt"]);
    assert_eq!(
        world.fails(GitAction::ContinueOperation),
        GitProblem::NotPossible
    );
    world.done(GitAction::AbortOperation);

    // El mismo commit de partida, esta vez desde la terminal.
    assert!(
        !world
            .command(&world.repo, &["rebase", "t"])
            .status
            .success()
    );
    world.done(GitAction::ResolveConflict {
        path: "a.txt".into(),
        side: ConflictSide::Current,
    });
    world.done(GitAction::ContinueOperation);

    assert_eq!(world.subjects("main"), REBASED);
}

#[test]
fn an_old_mark_does_not_block_another_rebase() {
    let (world, _) = stopped_rebase();
    world.write(".git/pluton-rebasing", world.lines(&["rev-parse", "t"]));

    world.done(GitAction::ContinueOperation);

    assert_eq!(world.subjects("main"), REBASED);
    assert!(!world.repo.join(".git/rebase-merge").exists());
}

#[test]
fn a_continue_that_fails_for_another_reason_skips_nothing() {
    let (world, _) = stopped_rebase();
    let hook = world.repo.join(".git/hooks/prepare-commit-msg");
    script(&hook, "exit 1");

    world.act(&GitAction::ContinueOperation).unwrap_err();
    assert_eq!(world.state().operation, Some(Operation::Rebase));

    fs::remove_file(hook).unwrap();
    world.done(GitAction::ContinueOperation);
    assert_eq!(world.subjects("main"), REBASED);
}

#[test]
fn a_rebase_marked_as_interrupted_can_only_be_aborted() {
    let (world, head) = stopped_rebase();
    world.write(".git/rebase-merge/pluton-interrupted", "");

    assert_eq!(
        world.fails(GitAction::ContinueOperation),
        GitProblem::NotPossible
    );
    world.done(GitAction::AbortOperation);

    assert_eq!(world.head(), head);
    assert_eq!(world.state().operation, None);
}
