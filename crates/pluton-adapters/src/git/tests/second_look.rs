//! Lo que encontró la segunda revisión: trabajo escondido a git, git muerto por el sistema, archivos que se guardan de
//! otra forma, líneas con `#` y abandonar con algo nuevo ya preparado.

use pluton_domain::git::tools::ConflictBlock;
use pluton_domain::git::{IgnoreScope, RebaseChoice, RebaseStep};

use super::journal::Desk;
use super::rebasing::step;
use super::*;

/// `main` y `t` chocan en `a.txt`; `main` lleva `message`.
fn clash(message: &str) -> (World, String) {
    let world = World::seeded();
    world.run(&["switch", "-qc", "t"]);
    world.commit_file("a.txt", "t\n", "t");
    world.run(&["switch", "-q", "main"]);
    world.write("a.txt", "m\n");
    world.run(&["add", "-A"]);
    world.run(&["commit", "-q", "--cleanup=whitespace", "-m", message]);
    let head = world.head();
    (world, head)
}

fn interactive(base: String, steps: Vec<RebaseStep>) -> GitAction {
    GitAction::RebaseInteractive { base, steps }
}

fn problem(result: GitResult<()>) -> GitProblem {
    result.unwrap_err().problem
}

#[test]
fn hidden_changes_are_never_overwritten() {
    for flag in ["--assume-unchanged", "--skip-worktree"] {
        let world = World::seeded();
        let old = world.head();
        world.commit_file("a.txt", "two\n", "second");
        world.write("a.txt", "discarded\n");
        world
            .act(&GitAction::Discard {
                paths: paths(&["a.txt"]),
            })
            .unwrap();
        let sha = world.state().stashes[0].sha.clone();
        world.run(&["update-index", flag, "a.txt"]);
        world.write("a.txt", "mine\n");
        let restore = GitAction::RestoreFile {
            sha: old,
            path: "a.txt".into(),
        };
        assert_eq!(problem(world.act(&restore)), GitProblem::NotPossible);
        assert!(
            world
                .act(&GitAction::StashApply { sha, remove: true })
                .is_err()
        );
        assert_eq!(world.read("a.txt"), "mine\n");
    }
}

#[test]
fn git_killed_by_the_system_never_loses_a_commit() {
    for kind in ["rebase", "interactive", "many"] {
        let (world, base) = clash("m");
        // Sin choques: lo que se mira es el corte.
        world.run(&["switch", "-q", "t"]);
        world.run(&["reset", "-q", "--hard", "HEAD~1"]);
        world.commit_file("other.txt", "t\n", "t");
        world.run(&["switch", "-q", "main"]);
        let shas: Vec<String> = (1..=3)
            .map(|n| world.commit_file(&format!("c{n}.slow"), "x\n", &format!("c{n}")))
            .collect();
        if kind == "many" {
            world.run(&["switch", "-q", "t"]);
        }
        let count = world.root.join("count");
        fs::write(&count, "").unwrap();
        let smudge = world.root.join("bin/smudge");
        let count = count.display();
        // A la segunda, muere el git que escribe.
        script(
            &smudge,
            &format!(
                "printf x >> '{count}'; [ $(wc -c < '{count}') -eq 2 ] && kill -9 $(ps -o ppid= -p $PPID) $PPID; cat"
            ),
        );
        world.run(&["config", "filter.k.clean", "cat"]);
        world.run(&[
            "config",
            "filter.k.smudge",
            &format!("{}; true", smudge.display()),
        ]);
        world.write(".git/info/attributes", "*.slow filter=k\n");
        let action = match kind {
            "rebase" => GitAction::Rebase { onto: "t".into() },
            "many" => GitAction::CherryPickMany { shas },
            _ => interactive(
                base,
                vec![
                    step(&shas[1], RebaseChoice::Pick, None),
                    step(&shas[0], RebaseChoice::Pick, None),
                    step(&shas[2], RebaseChoice::Pick, None),
                ],
            ),
        };
        assert_eq!(problem(world.act(&action)), GitProblem::TimedOut, "{kind}");
        fs::remove_file(world.repo.join(".git/info/attributes")).unwrap();
        fs::remove_file(world.repo.join(".git/index.lock")).ok();
        world.run(&["clean", "-qfd"]);
        assert!(world.state().operation.is_some(), "{kind}");
        assert_eq!(
            problem(world.act(&GitAction::ContinueOperation)),
            GitProblem::NotPossible,
            "{kind}"
        );
    }
}

#[test]
fn a_file_stored_in_another_form_is_not_edited_here() {
    for attributes in [
        "*.txt filter=lock\n",
        "*.txt text working-tree-encoding=UTF-16LE\n",
    ] {
        let (world, _) = clash("m");
        world
            .act(&GitAction::Merge { branch: "t".into() })
            .unwrap_err();
        world.write(".git/info/attributes", attributes);
        let before = fs::read(world.repo.join("a.txt")).unwrap();
        let conflict = world.git.read_conflict(&world.repo, "a.txt").unwrap();
        assert_eq!(conflict.block, Some(ConflictBlock::Special));
        let save = GitAction::SaveConflict {
            path: "a.txt".into(),
            version: conflict.version,
            text: "x\n".into(),
        };
        assert_eq!(problem(world.act(&save)), GitProblem::NotPossible);
        assert_eq!(fs::read(world.repo.join("a.txt")).unwrap(), before);
    }
}

#[test]
fn lines_with_a_hash_survive_a_conflict() {
    for message in [
        "Fix it\n\n#123 reference\n# heading\nend",
        "#123 fixes it",
        "#1\n\n; two\n@ three",
    ] {
        for kind in ["rebase", "interactive", "cherry-pick", "terminal"] {
            let (world, sha) = clash(message);
            let result = match kind {
                "rebase" => world.act(&GitAction::Rebase { onto: "t".into() }),
                "interactive" => {
                    let base = world.run(&["rev-parse", "HEAD~1"]);
                    let last = world.commit_file("a.txt", "z\n", "z");
                    world.act(&interactive(
                        base,
                        vec![
                            step(&last, RebaseChoice::Pick, None),
                            step(&sha, RebaseChoice::Pick, None),
                        ],
                    ))
                }
                "cherry-pick" => {
                    world.run(&["switch", "-q", "t"]);
                    world.act(&GitAction::CherryPick { sha })
                }
                // Empezado fuera, con otra marca: tampoco quedan las notas de git en el mensaje.
                _ => {
                    let args = ["-c", "core.commentChar=%", "rebase", "t"];
                    assert!(!world.command(&world.repo, &args).status.success());
                    Err(GitProblem::Conflicts.into())
                }
            };
            assert_eq!(problem(result), GitProblem::Conflicts, "{kind}");
            for content in ["one more\n", "solved\n"] {
                if world.state().operation.is_none() {
                    break;
                }
                world.write("a.txt", content);
                world.run(&["add", "a.txt"]);
                world.act(&GitAction::ContinueOperation).ok();
            }
            assert!(world.state().operation.is_none(), "{kind}: {message}");
            let messages = world.run(&["log", "--format=%B%x00"]);
            assert!(
                messages.split('\0').any(|each| each.trim() == message),
                "{kind}: {messages}"
            );
            assert!(!messages.contains("Conflicts:"), "{kind}: {messages}");
        }
    }
}

#[test]
fn a_cleanup_setting_does_not_eat_replayed_messages() {
    let world = World::seeded();
    let base = world.head();
    world.run(&["config", "commit.cleanup", "strip"]);
    let mut shas = Vec::new();
    for name in ["b", "c"] {
        world.write(name, "x\n");
        world.run(&["add", "-A"]);
        let message = format!("{name}\n\n#1 kept");
        world.run(&["commit", "-q", "--cleanup=whitespace", "-m", &message]);
        shas.push(world.head());
    }
    let steps = vec![
        step(&shas[1], RebaseChoice::Pick, None),
        step(&shas[0], RebaseChoice::Pick, None),
    ];
    world.act(&interactive(base, steps)).unwrap();
    let messages = world.run(&["log", "--format=%B"]);
    assert_eq!(messages.matches("#1 kept").count(), 2, "{messages}");
}

#[test]
fn leaving_an_operation_keeps_a_new_staged_file() {
    for kind in ["merge", "rebase", "cherry-pick"] {
        let (world, _) = clash("m");
        world.run(&["switch", "-q", "t"]);
        world.commit_file("theirs.txt", "t\n", "more");
        world.run(&["switch", "-q", "main"]);
        let action = match kind {
            "merge" => GitAction::Merge { branch: "t".into() },
            "rebase" => GitAction::Rebase { onto: "t".into() },
            _ => GitAction::CherryPick {
                sha: world.run(&["rev-parse", "t~1"]),
            },
        };
        assert_eq!(problem(world.act(&action)), GitProblem::Conflicts);
        world.write("notes.txt", "mine\n");
        world.write("a.txt", "solved\n");
        let stage = |list| GitAction::Stage { paths: paths(list) };
        world.act(&stage(&["notes.txt", "a.txt"])).unwrap();
        assert_eq!(
            problem(world.act(&GitAction::AbortOperation)),
            GitProblem::DirtyTree,
            "{kind}"
        );
        assert_eq!(world.read("notes.txt"), "mine\n");
        // Sin preparar, dejarlo como estaba no lo toca; lo que trajo la otra rama no estorba.
        world.run(&["rm", "-q", "--cached", "notes.txt"]);
        world.act(&GitAction::AbortOperation).unwrap();
        assert_eq!(world.read("notes.txt"), "mine\n");
        assert_eq!(world.read("a.txt"), "m\n");
        assert!(!world.repo.join("theirs.txt").exists());
    }
}

#[test]
fn ignoring_a_conflict_does_not_solve_it() {
    let (world, _) = clash("m");
    world
        .act(&GitAction::Merge { branch: "t".into() })
        .unwrap_err();
    let ignore = GitAction::Ignore {
        path: "a.txt".into(),
        scope: IgnoreScope::File,
        untrack: true,
    };
    assert_eq!(problem(world.act(&ignore)), GitProblem::Conflicts);
    assert_eq!(world.state().conflicts.len(), 1);
}

#[test]
fn undoing_a_new_branch_respects_a_rebase_in_another_folder() {
    let (world, sha) = clash("only in x");
    world.run(&["reset", "-q", "--hard", "HEAD~1"]);
    let desk = Desk::new(&world);
    desk.done(&GitAction::CreateBranch {
        name: "x".into(),
        from: Some(sha.clone()),
        switch: false,
    });
    let other = world.root.join("other");
    world.run(&["worktree", "add", "-q", other.to_str().unwrap(), "x"]);
    assert!(!world.command(&other, &["rebase", "t"]).status.success());
    let undo = desk.undo().unwrap();
    assert_eq!(desk.act(&undo), Some(GitProblem::NotPossible));
    assert_eq!(world.run(&["rev-parse", "x"]), sha);
}

#[test]
fn a_copy_with_windows_lines_comes_back() {
    let world = World::new();
    world.commit_file("a.txt", "one\r\ntwo\r\n", "crlf");
    let sha = world.head();
    world.commit_file("a.txt", "one\r\nTWO\r\n", "2");
    world.run(&["config", "core.autocrlf", "true"]);
    world.write("a.txt", "one\r\nmine\r\n");
    let path = "a.txt".to_owned();
    world.act(&GitAction::RestoreFile { sha, path }).unwrap();
    let sha = world.state().stashes[0].sha.clone();
    world
        .act(&GitAction::StashApply { sha, remove: true })
        .unwrap();
    assert_eq!(world.read("a.txt"), "one\r\nmine\r\n");
}

#[test]
fn joining_without_a_preview_does_not_start() {
    let (world, _) = clash("m");
    world.run(&["config", "merge.mine.driver", "false"]);
    world.write(".git/info/attributes", "* merge=mine\n");
    assert!(!world.git.preview_merge(&world.repo, "t").unwrap().known);
    let join = GitAction::SquashMerge { branch: "t".into() };
    assert_eq!(problem(world.act(&join)), GitProblem::NotPossible);
    assert_eq!(world.state().conflicts, []);
}

#[test]
fn a_reset_keeps_what_is_only_staged() {
    let world = World::seeded();
    let sha = world.head();
    world.commit_file("b.txt", "b\n", "b");
    world.write("n.txt", "only here\n");
    world.run(&["add", "n.txt"]);
    fs::remove_file(world.repo.join("n.txt")).unwrap();
    let mode = ResetMode::Mixed;
    assert_eq!(
        problem(world.act(&GitAction::ResetTo { sha, mode })),
        GitProblem::DirtyTree
    );
    assert_eq!(world.run(&["show", ":n.txt"]), "only here");
}

#[test]
fn a_solved_file_missing_from_disk_stays_executable() {
    let (world, _) = clash("m");
    world.run(&["update-index", "--chmod=+x", "a.txt"]);
    world.run(&["commit", "-qm", "x"]);
    world.run(&["checkout", "-q", "--", "a.txt"]);
    world
        .act(&GitAction::Merge { branch: "t".into() })
        .unwrap_err();
    fs::remove_file(world.repo.join("a.txt")).unwrap();
    let conflict = world.git.read_conflict(&world.repo, "a.txt").unwrap();
    world
        .act(&GitAction::SaveConflict {
            path: "a.txt".into(),
            version: conflict.version,
            text: "r\n".into(),
        })
        .unwrap();
    assert!(world.run(&["ls-files", "-s"]).starts_with("100755 "));
}
