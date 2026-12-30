//! Recolocar a mano.

use pluton_domain::git::tools::RebaseBlock;
use pluton_domain::git::{RebaseChoice, RebaseStep};

use super::*;

pub(super) fn step(sha: &str, choice: RebaseChoice, message: Option<&str>) -> RebaseStep {
    RebaseStep {
        sha: sha.to_owned(),
        choice,
        message: message.map(str::to_owned),
    }
}

fn pick(sha: &str) -> RebaseStep {
    step(sha, RebaseChoice::Pick, None)
}

fn rebase(base: &str, steps: Vec<RebaseStep>) -> GitAction {
    GitAction::RebaseInteractive {
        base: base.to_owned(),
        steps,
    }
}

/// Un repositorio en una carpeta con espacios, comillas y `$`, con una base y tres commits encima.
fn stacked() -> (World, String, Vec<String>) {
    let mut world = World::bare_world(&[]);
    world.repo = world.root.join("my $HOME 'repo' \"x\" $(touch oops)");
    world.init(&world.repo);
    let base = world.commit_file("base.txt", "base\n", "base");
    let shas = ["one", "two", "three"]
        .iter()
        .map(|name| world.commit_file(&format!("{name}.txt"), name, name))
        .collect();
    (world, base, shas)
}

fn subjects(world: &World) -> String {
    world.run(&["log", "--format=%s"]).replace('\n', " ")
}

fn plan_left(world: &World) -> bool {
    world.repo.join(".git/pluton-plan").exists()
}

#[test]
fn the_plan_lists_oldest_first_and_says_why_it_cannot() {
    let (world, base, shas) = stacked();
    let plan = world.git.rebase_plan(&world.repo, &base).unwrap();
    assert_eq!(plan.block, None);
    assert_eq!(
        plan.commits.iter().map(|c| &c.sha).collect::<Vec<_>>(),
        shas.iter().collect::<Vec<_>>()
    );
    assert_eq!(plan.commits[0].message, "one");
    assert!(plan.commits.iter().all(|commit| !commit.pushed));

    let block = |base: &str| world.git.rebase_plan(&world.repo, base).unwrap().block;
    assert_eq!(block(&shas[2]), Some(RebaseBlock::Nothing));
    world.write("base.txt", "edited\n");
    assert_eq!(block(&base), Some(RebaseBlock::Busy));
    world.run(&["checkout", "-q", "base.txt"]);

    world.run(&["switch", "-q", "-c", "side", &base]);
    let side = world.commit_file("side.txt", "s\n", "side");
    world.run(&["switch", "-q", "main"]);
    assert_eq!(block(&side), Some(RebaseBlock::NotBelow));
    world.run(&["merge", "-q", "--no-edit", "side"]);
    assert_eq!(block(&base), Some(RebaseBlock::Merges));
}

#[test]
fn more_than_two_hundred_commits_are_too_many() {
    let world = World::seeded();
    let base = world.head();
    for number in 0..201 {
        world.run(&["commit", "-q", "--allow-empty", "-m", &number.to_string()]);
    }
    let plan = world.git.rebase_plan(&world.repo, &base).unwrap();
    assert_eq!(plan.block, Some(RebaseBlock::TooMany));
}

#[test]
fn commits_are_reordered_reworded_and_dropped_keeping_author_and_date() {
    let (world, base, shas) = stacked();
    let author = world.run(&["log", "-1", "--format=%an %at", &shas[0]]);
    let odd = "Título con 'comillas', $HOME y `ticks`\n\n# no es un comentario";

    world.done(rebase(
        &base,
        vec![
            step(&shas[2], RebaseChoice::Pick, None),
            step(&shas[0], RebaseChoice::Reword, Some(odd)),
            step(&shas[1], RebaseChoice::Drop, None),
        ],
    ));

    assert_eq!(
        world.run(&["log", "-1", "--format=%B"]).trim_end(),
        odd.trim_end()
    );
    assert_eq!(world.run(&["log", "-1", "--format=%an %at"]), author);
    assert_eq!(
        world.run(&["log", "--skip=1", "-1", "--format=%s"]),
        "three"
    );
    assert!(!world.repo.join("two.txt").exists());
    assert!(!world.repo.join("oops").exists());
    assert!(!plan_left(&world));
}

#[test]
fn squash_joins_the_messages_and_fixup_drops_them() {
    let (world, base, shas) = stacked();
    world.done(rebase(
        &base,
        vec![
            pick(&shas[0]),
            step(&shas[1], RebaseChoice::Squash, None),
            step(&shas[2], RebaseChoice::Fixup, None),
        ],
    ));
    assert_eq!(
        world.run(&["log", "-1", "--format=%B"]).trim_end(),
        "one\n\ntwo"
    );
    assert_eq!(world.run(&["rev-list", "--count", "HEAD"]), "2");
    assert!(world.repo.join("three.txt").exists());

    let (world, base, shas) = stacked();
    world.done(rebase(
        &base,
        vec![
            pick(&shas[0]),
            step(&shas[1], RebaseChoice::Squash, Some("juntos")),
            pick(&shas[2]),
        ],
    ));
    assert_eq!(subjects(&world), "three juntos base");
}

#[test]
fn a_plan_that_no_longer_matches_or_with_changes_is_refused() {
    let (world, base, shas) = stacked();
    let head = world.head();
    let short = rebase(&base, vec![pick(&shas[0]), pick(&shas[1])]);
    assert_eq!(world.fails(short), GitProblem::Changed);
    let all = rebase(&base, vec![pick(&shas[2]), pick(&shas[1]), pick(&shas[0])]);
    world.write("base.txt", "edited\n");
    assert_eq!(world.fails(&all), GitProblem::DirtyTree);
    assert_eq!(world.head(), head);
    assert_eq!(world.read("base.txt"), "edited\n");
}

#[test]
fn an_ignored_file_that_the_replay_would_overwrite_stops_it() {
    let world = World::seeded();
    let base = world.commit_file("local.env", "tracked\n", "env");
    world.run(&["rm", "-q", "local.env"]);
    world.run(&["commit", "-q", "-m", "gone"]);
    let gone = world.head();
    let ignored = world.commit_file(".gitignore", "local.env\n", "ignore");
    world.write("local.env", "mine\n");

    let action = rebase(&base, vec![pick(&ignored), pick(&gone)]);
    assert_eq!(world.fails(action), GitProblem::IgnoredFiles);
    assert_eq!(world.read("local.env"), "mine\n");
}

/// Dos commits que tocan la misma línea: en otro orden chocan.
fn clashing() -> (World, String, Vec<RebaseStep>) {
    let world = World::seeded();
    let base = world.head();
    let first = world.commit_file("a.txt", "two\n", "to two");
    let second = world.commit_file("a.txt", "three\n", "to three");
    let steps = vec![
        step(&second, RebaseChoice::Reword, Some("primero el tres")),
        step(&first, RebaseChoice::Reword, Some("luego el dos")),
    ];
    (world, base, steps)
}

#[test]
fn a_conflict_keeps_the_new_messages_until_continued() {
    let (world, base, steps) = clashing();
    assert_eq!(world.fails(rebase(&base, steps)), GitProblem::Conflicts);
    assert!(plan_left(&world));
    assert_eq!(world.state().operation, Some(Operation::Rebase));

    world.write("a.txt", "three\n");
    world.done(GitAction::Stage {
        paths: paths(&["a.txt"]),
    });
    assert_eq!(
        world.fails(GitAction::ContinueOperation),
        GitProblem::Conflicts
    );
    world.write("a.txt", "two\n");
    world.done(GitAction::Stage {
        paths: paths(&["a.txt"]),
    });
    world.done(GitAction::ContinueOperation);

    assert_eq!(subjects(&world), "luego el dos primero el tres first");
    assert!(!plan_left(&world));
}

#[test]
fn abandoning_it_leaves_everything_as_it_was() {
    let (world, base, steps) = clashing();
    let head = world.head();
    assert_eq!(world.fails(rebase(&base, steps)), GitProblem::Conflicts);
    world.done(GitAction::AbortOperation);
    assert_eq!(world.head(), head);
    assert!(!plan_left(&world));
}

#[test]
fn a_first_commit_left_empty_never_gets_its_followers_into_the_previous_one() {
    let world = World::seeded();
    let base = world.head();
    let first = world.commit_file("a.txt", "two\n", "to two");
    let second = world.commit_file("a.txt", "three\n", "to three");
    let third = world.commit_file("b.txt", "b\n", "add b");
    let steps = vec![
        pick(&second),
        step(&third, RebaseChoice::Squash, Some("junto")),
        pick(&first),
    ];
    assert_eq!(world.fails(rebase(&base, steps)), GitProblem::Conflicts);
    // Resuelto dejando lo de antes: el commit se queda en nada.
    world.write("a.txt", "one\n");
    world.done(GitAction::Stage {
        paths: paths(&["a.txt"]),
    });

    assert_eq!(
        world.fails(GitAction::ContinueOperation),
        GitProblem::NotPossible
    );
    assert_eq!(subjects(&world), "first");
    world.done(GitAction::AbortOperation);
    assert_eq!(subjects(&world), "add b to three to two first");
}

#[test]
fn a_failing_hook_can_be_retried_without_losing_the_message() {
    let (world, base, shas) = stacked();
    let head = world.head();
    let block = world.root.join("block");
    fs::write(&block, "").unwrap();
    script(
        &world.repo.join(".git/hooks/commit-msg"),
        &format!("test ! -e '{}'", block.display()),
    );
    let steps = vec![
        step(&shas[0], RebaseChoice::Reword, Some("nuevo")),
        pick(&shas[1]),
        pick(&shas[2]),
    ];
    assert_eq!(world.fails(rebase(&base, steps)), GitProblem::HookFailed);
    assert_eq!(world.state().operation, Some(Operation::Rebase));
    assert_eq!(
        world.fails(GitAction::ContinueOperation),
        GitProblem::HookFailed
    );
    fs::remove_file(block).unwrap();
    world.done(GitAction::ContinueOperation);

    assert_eq!(subjects(&world), "three two nuevo base");
    assert_ne!(world.head(), head);
}

#[test]
fn signing_is_never_skipped() {
    let (world, base, shas) = stacked();
    let head = world.head();
    script(&world.root.join("bin/nogpg"), "exit 1");
    world.run(&["config", "commit.gpgsign", "true"]);
    let gpg = world.root.join("bin/nogpg");
    world.run(&["config", "gpg.program", gpg.to_str().unwrap()]);
    let steps = vec![pick(&shas[1]), pick(&shas[0]), pick(&shas[2])];

    assert_eq!(world.fails(rebase(&base, steps)), GitProblem::SigningFailed);
    if world.state().operation.is_some() {
        world.done(GitAction::AbortOperation);
    }
    assert_eq!(world.head(), head);
}

#[test]
fn cut_at_any_moment_no_commit_is_lost() {
    // Cada intento corta en una llamada distinta de los *hooks* de los cuatro mensajes nuevos.
    for instant in 0..10 {
        let mut world = World::seeded();
        let base = world.head();
        let shas: Vec<String> = (0..4)
            .map(|n| world.commit_file(&format!("f{n}.txt"), "x\n", &format!("c{n}")))
            .collect();
        let head = world.head();
        let count = world.root.join("count");
        fs::write(&count, "").unwrap();
        for hook in ["pre-commit", "commit-msg", "post-commit"] {
            script(
                &world.repo.join(".git/hooks").join(hook),
                &format!(
                    "printf x >> '{0}'\n[ $(wc -c < '{0}') -gt {instant} ] && sleep 30\nexit 0",
                    count.display()
                ),
            );
        }
        let steps = shas
            .iter()
            .rev()
            .map(|sha| step(sha, RebaseChoice::Reword, Some("nuevo")))
            .collect();
        // El plazo de lo que no se corta es seis veces este: mata de verdad al grupo entero.
        world.git.timeout = Duration::from_millis(500);
        let cut = world.fails(rebase(&base, steps));
        world.git.timeout = Duration::from_mins(5);
        assert_eq!(cut, GitProblem::TimedOut, "{instant}");
        fs::remove_dir_all(world.repo.join(".git/hooks")).unwrap();
        fs::remove_file(world.repo.join(".git/index.lock")).ok();

        if world.repo.join(".git/rebase-merge").exists() {
            // Ni se continúa a ciegas: solo cabe dejarlo.
            assert_eq!(
                world.fails(GitAction::ContinueOperation),
                GitProblem::NotPossible,
                "{instant}"
            );
            world.done(GitAction::AbortOperation);
        }
        assert_eq!(world.run(&["rev-parse", "main"]), head, "{instant}");
        assert_eq!(world.run(&["status", "--porcelain"]), "", "{instant}");
    }
}
