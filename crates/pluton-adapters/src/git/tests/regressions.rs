//! Una prueba por cada fallo encontrado al revisar el núcleo: sin su arreglo, falla.

use std::os::unix::fs::symlink;
use std::sync::Arc;
use std::sync::mpsc;
use std::thread;

use super::*;
use crate::git::Gate;

impl World {
    fn text(&self, path: &str) -> Option<String> {
        fs::read_to_string(self.repo.join(path)).ok()
    }

    fn out(&self, args: &[&str]) -> String {
        let output = self.command(&self.repo, args);
        String::from_utf8_lossy(&output.stdout)
            .trim_end()
            .to_owned()
    }

    fn cancel_after(&self, millis: u64, action: &GitAction) -> GitResult<()> {
        let cancel = AtomicBool::new(false);
        thread::scope(|scope| {
            scope.spawn(|| {
                thread::sleep(Duration::from_millis(millis));
                cancel.store(true, Ordering::Relaxed);
            });
            self.git.act(&self.repo, action, &cancel)
        })
    }

    fn stash_apply(&self, remove: bool) -> GitAction {
        GitAction::StashApply {
            sha: self.state().stashes[0].sha.clone(),
            remove,
        }
    }
}

fn discard(list: &[&str]) -> GitAction {
    GitAction::Discard { paths: paths(list) }
}

fn unstage(list: &[&str]) -> GitAction {
    GitAction::Unstage { paths: paths(list) }
}

fn switch(name: &str) -> GitAction {
    GitAction::SwitchBranch { name: name.into() }
}

fn merge(branch: &str) -> GitAction {
    GitAction::Merge {
        branch: branch.into(),
    }
}

fn rebase(onto: &str) -> GitAction {
    GitAction::Rebase { onto: onto.into() }
}

fn amend() -> GitAction {
    GitAction::Commit {
        message: String::new(),
        amend: true,
        allow_secrets: false,
        co_authors: Vec::new(),
    }
}

fn resolve(path: &str, side: ConflictSide) -> GitAction {
    GitAction::ResolveConflict {
        path: path.into(),
        side,
    }
}

/// `otra` versiona `local.cfg`; en `main` está ignorado y con contenido propio.
fn ignored_in_main() -> (World, String) {
    let world = World::seeded();
    world.run(&["switch", "-q", "-c", "otra"]);
    let sha = world.commit_file("local.cfg", "de la rama\n", "cfg");
    world.run(&["switch", "-q", "main"]);
    world.commit_file(".gitignore", "local.cfg\n", "ignore");
    world.write("local.cfg", "MIO\n");
    (world, sha)
}

#[test]
fn no_operation_overwrites_an_ignored_file() {
    for how in [
        "switch", "merge", "rebase", "cherry", "create", "track", "pull",
    ] {
        let (world, sha) = ignored_in_main();
        let action = match how {
            "switch" => switch("otra"),
            "merge" => merge("otra"),
            "rebase" => rebase("otra"),
            "cherry" => GitAction::CherryPick { sha },
            "create" => GitAction::CreateBranch {
                name: "n".into(),
                from: Some("otra".into()),
                switch: true,
            },
            "track" => {
                world.with_remote();
                world.run(&["push", "-q", "origin", "otra"]);
                world.run(&["branch", "-q", "-D", "otra"]);
                GitAction::TrackBranch {
                    remote_branch: "origin/otra".into(),
                }
            }
            _ => {
                world.with_remote();
                world.run(&["push", "-q", "-f", "origin", "otra:main"]);
                GitAction::Pull {
                    mode: PullMode::Merge,
                    any_key: false,
                }
            }
        };

        let failure = world.act(&action).unwrap_err();

        assert_eq!(failure.problem, GitProblem::IgnoredFiles, "{how}");
        assert_eq!(failure.output.as_deref(), Some("local.cfg"), "{how}");
        assert_eq!(world.read("local.cfg"), "MIO\n", "{how}");
    }
}

#[test]
fn revert_stash_and_continue_respect_ignored_files_too() {
    let world = World::seeded();
    world.commit_file("x.cfg", "viejo\n", "add");
    world.run(&["rm", "-q", "x.cfg"]);
    world.run(&["commit", "-q", "-m", "remove"]);
    let removal = world.head();
    world.commit_file(".gitignore", "*.cfg\n", "ignore");
    world.write("x.cfg", "MIO\n");
    assert_eq!(
        world.fails(GitAction::Revert { sha: removal }),
        GitProblem::IgnoredFiles
    );
    assert_eq!(world.read("x.cfg"), "MIO\n");

    let world = World::seeded();
    world.write("y.cfg", "guardado\n");
    world.done(GitAction::StashSave {
        message: "w".into(),
        untracked: true,
    });
    world.commit_file(".gitignore", "*.cfg\n", "ignore");
    world.write("y.cfg", "MIO\n");
    assert_eq!(
        world.fails(world.stash_apply(true)),
        GitProblem::IgnoredFiles
    );
    assert_eq!(world.read("y.cfg"), "MIO\n");
    assert_eq!(world.state().stashes.len(), 1);

    // Recolocando: el commit que aún falta añade el archivo.
    let world = World::seeded();
    world.run(&["switch", "-q", "-c", "base"]);
    world.commit_file("a.txt", "base\n", "base");
    world.run(&["switch", "-q", "main"]);
    world.commit_file("a.txt", "mio\n", "mio");
    world.commit_file("z.cfg", "commit\n", "z");
    assert_eq!(world.fails(rebase("base")), GitProblem::Conflicts);
    world.write(".git/info/exclude", "*.cfg\n");
    world.write("z.cfg", "MIO\n");
    world.done(resolve("a.txt", ConflictSide::Incoming));
    // Dejarlo devolvería el commit que lo tiene versionado.
    assert_eq!(
        world.fails(GitAction::AbortOperation),
        GitProblem::IgnoredFiles
    );
    assert_eq!(
        world.fails(GitAction::ContinueOperation),
        GitProblem::IgnoredFiles
    );
    assert_eq!(world.read("z.cfg"), "MIO\n");
}

#[test]
fn a_file_no_longer_tracked_here_does_not_block_merging_an_older_branch() {
    let world = World::seeded();
    world.commit_file("local.cfg", "compartido\n", "cfg");
    world.run(&["switch", "-q", "-c", "vieja"]);
    world.commit_file("v.txt", "v\n", "v");
    world.run(&["switch", "-q", "main"]);
    world.run(&["rm", "-q", "--cached", "local.cfg"]);
    world.write(".gitignore", "local.cfg\n");
    world.run(&["add", ".gitignore"]);
    world.run(&["commit", "-q", "-m", "untrack"]);
    world.write("local.cfg", "MIO\n");

    world.done(merge("vieja"));

    assert_eq!(world.read("local.cfg"), "MIO\n");
    assert_eq!(world.read("v.txt"), "v\n");
}

#[test]
fn discarding_never_deletes_what_took_the_place_of_a_file_or_folder() {
    let world = World::seeded();
    world.commit_file(".gitignore", "*.env\n", "ignore");
    fs::remove_file(world.repo.join("a.txt")).unwrap();
    world.write("a.txt/nuevo.rs", "trabajo\n");
    world.write("a.txt/x.env", "ignorado\n");
    assert_eq!(world.fails(discard(&["a.txt"])), GitProblem::DirtyTree);
    assert_eq!(world.read("a.txt/nuevo.rs"), "trabajo\n");
    assert_eq!(world.read("a.txt/x.env"), "ignorado\n");

    let world = World::seeded();
    world.commit_file("d/x.txt", "x\n", "d");
    fs::remove_dir_all(world.repo.join("d")).unwrap();
    world.write("d", "trabajo nuevo\n");
    assert_eq!(world.fails(discard(&["d/x.txt"])), GitProblem::DirtyTree);
    assert_eq!(world.read("d"), "trabajo nuevo\n");
}

/// Un submódulo `mod` con un commit más que el apuntado y un cambio sin guardar.
fn submodule(world: &World) -> PathBuf {
    let source = world.root.join("sub");
    world.init(&source);
    fs::write(source.join("s.txt"), "s1\n").unwrap();
    world.run_in(&source, &["add", "-A"]);
    world.run_in(&source, &["commit", "-q", "-m", "s1"]);
    world.run(&[
        "-c",
        "protocol.file.allow=always",
        "submodule",
        "add",
        "-q",
        source.to_str().unwrap(),
        "mod",
    ]);
    world.run(&["commit", "-q", "-m", "sub"]);
    world.repo.join("mod")
}

#[test]
fn submodules_are_never_discarded_nor_entered() {
    let world = World::seeded();
    let module = submodule(&world);
    world.run(&["branch", "antes"]);
    fs::write(module.join("s.txt"), "s2\n").unwrap();
    world.run_in(&module, &["commit", "-q", "-a", "-m", "s2"]);
    world.run(&["commit", "-q", "-a", "-m", "avanza"]);
    fs::write(module.join("s.txt"), "SIN GUARDAR\n").unwrap();
    world.run(&["config", "submodule.recurse", "true"]);
    world.write("a.txt", "otro\n");

    assert_eq!(world.fails(discard(&["mod"])), GitProblem::NotPossible);
    world.done(discard(&["a.txt"]));
    world.done(switch("antes"));

    assert_eq!(world.read("mod/s.txt"), "SIN GUARDAR\n");
    assert_eq!(world.run_in(&module, &["log", "-1", "--format=%s"]), "s2");
}

#[test]
fn a_submodule_conflict_is_not_resolved_by_side() {
    let world = World::seeded();
    let module = submodule(&world);
    let base = world.run_in(&module, &["rev-parse", "HEAD"]);
    let advance = |name: &str| {
        world.run_in(&module, &["checkout", "-q", &base]);
        fs::write(module.join("s.txt"), name).unwrap();
        world.run_in(&module, &["commit", "-q", "-a", "-m", name]);
        world.run(&["add", "mod"]);
        world.run(&["commit", "-q", "-m", name]);
    };
    world.run(&["switch", "-q", "-c", "t"]);
    advance("suyo");
    world.run(&["switch", "-q", "main"]);
    advance("mio");
    world.act(&merge("t")).unwrap_err();

    assert_eq!(
        world.fails(resolve("mod", ConflictSide::Incoming)),
        GitProblem::NotPossible
    );
    assert_eq!(names(&world.state().conflicts), ["mod"]);
}

#[test]
fn a_broken_inner_repository_never_acts_on_the_outer_one() {
    let world = World::seeded();
    let inner = world.repo.join("inner");
    world.init(&inner);
    fs::write(inner.join("i.txt"), "i\n").unwrap();
    world.write("a.txt", "cambiado fuera\n");
    assert_eq!(world.git.find(&inner).paths, std::slice::from_ref(&inner));
    let head = world.head();

    for damaged in [None, Some("basura")] {
        fs::remove_file(inner.join(".git/HEAD")).ok();
        if let Some(text) = damaged {
            fs::write(inner.join(".git/HEAD"), text).unwrap();
        }
        assert_eq!(
            world.git.state(&inner).unwrap_err().problem,
            GitProblem::RepoUnavailable
        );
        for action in [GitAction::StageAll, commit("x"), GitAction::UndoCommit] {
            let failure = world
                .git
                .act(&inner, &action, &AtomicBool::new(false))
                .unwrap_err();
            assert_eq!(failure.problem, GitProblem::RepoUnavailable);
        }
        world
            .git
            .diff(&inner, Area::Unstaged, "i.txt", true)
            .unwrap_err();
        world.git.history(&inner, 5, None, false).unwrap_err();
        assert_eq!(world.git.find(&inner).paths.len(), 0);
    }
    assert_eq!(world.head(), head);
    assert_eq!(world.out(&["diff", "--cached", "--name-only"]), "");
}

#[test]
fn a_configured_work_tree_elsewhere_is_ignored() {
    let world = World::seeded();
    let outside = world.root.join("fuera");
    fs::create_dir_all(&outside).unwrap();
    fs::write(outside.join("a.txt"), "de fuera\n").unwrap();
    world.run(&["config", "core.worktree", outside.to_str().unwrap()]);
    world.write("a.txt", "cambiado\n");

    assert_eq!(names(&world.state().unstaged), ["a.txt"]);
    world.done(discard(&["a.txt"]));

    assert_eq!(world.read("a.txt"), "one\n");
    assert_eq!(
        fs::read_to_string(outside.join("a.txt")).unwrap(),
        "de fuera\n"
    );
}

/// Bloques idénticos: git, buscando, aplicaría el cambio en otro.
const ITEM: &str =
    "  {\n    on: true,\n    a: 1,\n    b: 2,\n    c: 3,\n    d: 4,\n    e: 5,\n  },\n";

/// Ocho bloques iguales con una línea cambiada, y `top` líneas propias arriba, que desplazan la numeración.
fn repeated(change: usize, line: &str, top: usize) -> String {
    let mut lines: Vec<String> = ITEM.repeat(8).lines().map(str::to_owned).collect();
    lines[change] = line.into();
    lines.splice(0..0, (0..top).map(|number| format!("nuevo{number}")));
    lines.join("\n") + "\n"
}

fn last_hunk(world: &World, area: Area) -> String {
    let diff = world.git.diff(&world.repo, area, "j", true).unwrap();
    assert_eq!(diff.hunks.len(), 2);
    diff.hunks.last().unwrap().clone()
}

#[test]
fn a_hunk_lands_exactly_where_it_was_seen_among_repeated_blocks() {
    let world = World::seeded();
    let base = repeated(33, "    on: true,", 0);
    world.commit_file("j", &base, "j");
    world.write("j", repeated(33, "    on: false,", 16));

    let hunk = last_hunk(&world, Area::Unstaged);
    world.done(GitAction::StageHunk {
        path: "j".into(),
        hunk,
    });

    assert_eq!(
        world.out(&["show", ":j"]) + "\n",
        repeated(33, "    on: false,", 0)
    );

    // Y al quitar: queda solo lo de arriba.
    world.run(&["add", "j"]);
    let hunk = last_hunk(&world, Area::Staged);
    world.done(GitAction::UnstageHunk {
        path: "j".into(),
        hunk,
    });

    assert_eq!(
        world.out(&["show", ":j"]) + "\n",
        repeated(33, "    on: true,", 16)
    );
}

#[test]
fn removing_or_adding_a_repeated_line_keeps_its_place() {
    let world = World::seeded();
    let mut lines: Vec<String> = ITEM.repeat(8).lines().map(str::to_owned).collect();
    lines.insert(36, "    EXTRA".into());
    world.commit_file("j", &(lines.join("\n") + "\n"), "j");
    let target = repeated(0, "  {", 8);
    world.write("j", &target);
    world.run(&["add", "j"]);

    let hunk = last_hunk(&world, Area::Staged);
    world.done(GitAction::UnstageHunk {
        path: "j".into(),
        hunk,
    });

    let index = world.out(&["show", ":j"]);
    let at = index.lines().position(|line| line == "    EXTRA");
    assert_eq!(at, Some(44));
    assert_eq!(index.lines().count(), 73);
}

#[test]
fn a_merge_cancelled_halfway_finishes_and_keeps_unsaved_work() {
    let world = World::seeded();
    world.commit_file("b.txt", "b\n", "b");
    world.run(&["switch", "-q", "-c", "t"]);
    world.commit_file("t.txt", "t\n", "t");
    world.run(&["switch", "-q", "main"]);
    world.commit_file("m.txt", "m\n", "m");
    world.run(&["config", "merge.autoStash", "true"]);
    world.write("b.txt", "SIN GUARDAR\n");
    let hook = world.repo.join(".git/hooks/pre-merge-commit");
    script(&hook, "sleep 1");

    world.cancel_after(700, &merge("t")).unwrap();

    assert_eq!(world.state().operation, None);
    assert_eq!(world.read("t.txt"), "t\n");
    assert_eq!(world.out(&["status", "--porcelain"]), " M b.txt");
    assert_eq!(world.read("b.txt"), "SIN GUARDAR\n");
    assert!(world.text(".git/MERGE_AUTOSTASH").is_none());
}

#[test]
fn autostash_is_never_used() {
    for action in ["merge", "rebase", "pull"] {
        let world = World::seeded();
        world.commit_file("b.txt", "b\n", "b");
        let (_, other) = world.with_remote();
        world.push_from(&other, "b.txt");
        world.run(&["fetch", "-q"]);
        world.commit_file("m.txt", "m\n", "m");
        for key in ["merge.autoStash", "rebase.autoStash"] {
            world.run(&["config", key, "true"]);
        }
        world.write("b.txt", "SIN GUARDAR\n");
        let action = match action {
            "merge" => merge("origin/main"),
            "rebase" => rebase("origin/main"),
            _ => GitAction::Pull {
                mode: PullMode::Rebase,
                any_key: false,
            },
        };

        assert_eq!(world.fails(action), GitProblem::DirtyTree);
        assert_eq!(world.read("b.txt"), "SIN GUARDAR\n");
        assert_eq!(world.out(&["stash", "list"]), "");
    }
}

#[test]
fn pulling_from_a_local_branch_names_it() {
    let world = World::seeded();
    world.run(&["switch", "-q", "-c", "t"]);
    world.run(&["branch", "-q", "--set-upstream-to=main"]);
    world.commit_file("t.txt", "t\n", "t");
    world.run(&["switch", "-q", "main"]);
    world.commit_file("m.txt", "m\n", "m");
    world.run(&["switch", "-q", "t"]);

    world.done(GitAction::Pull {
        mode: PullMode::Merge,
        any_key: false,
    });

    assert_eq!(
        world.out(&["log", "-1", "--format=%s"]),
        "Merge branch 'main'"
    );
}

#[test]
fn a_shallow_clone_cannot_lose_its_history_by_undoing() {
    let world = World::seeded();
    world.commit_file("a.txt", "2\n", "segundo");
    let shallow = world.root.join("shallow");
    let url = format!("file://{}", world.repo.display());
    world.run_in(
        &world.root,
        &[
            "clone",
            "-q",
            "--depth",
            "1",
            &url,
            shallow.to_str().unwrap(),
        ],
    );
    let head = world.run_in(&shallow, &["rev-parse", "HEAD"]);

    let failure = world
        .git
        .act(&shallow, &GitAction::UndoCommit, &AtomicBool::new(false))
        .unwrap_err();

    assert_eq!(failure.problem, GitProblem::NotPossible);
    assert_eq!(world.run_in(&shallow, &["rev-parse", "HEAD"]), head);
}

fn diverged_on_a() -> World {
    let world = World::seeded();
    world.run(&["switch", "-q", "-c", "t"]);
    world.commit_file("a.txt", "suyo\n", "t");
    world.run(&["switch", "-q", "main"]);
    world.commit_file("a.txt", "mio\n", "m");
    world
}

#[test]
fn undoing_a_merge_commit_is_refused() {
    let world = World::seeded();
    world.run(&["switch", "-q", "-c", "t"]);
    world.commit_file("t.txt", "t\n", "t");
    world.run(&["switch", "-q", "main"]);
    world.commit_file("m.txt", "m\n", "m");
    world.done(merge("t"));
    let head = world.head();
    assert_eq!(world.out(&["log", "-1", "--format=%s"]), "Merge branch 't'");

    assert_eq!(world.fails(GitAction::UndoCommit), GitProblem::NotPossible);
    assert_eq!(world.head(), head);
}

#[test]
fn unstaging_never_forgets_a_conflict_or_a_merge() {
    let world = diverged_on_a();
    world.act(&merge("t")).unwrap_err();
    assert_eq!(world.fails(GitAction::UnstageAll), GitProblem::Conflicts);
    assert_eq!(world.fails(unstage(&["a.txt"])), GitProblem::Conflicts);
    assert_eq!(names(&world.state().conflicts), ["a.txt"]);

    world.write("a.txt", "junto\n");
    world.done(resolve("a.txt", ConflictSide::AsIs));
    assert_eq!(world.fails(GitAction::UnstageAll), GitProblem::NotPossible);
    assert_eq!(world.out(&["show", ":a.txt"]), "junto");
}

#[test]
fn amending_in_the_middle_of_something_is_refused() {
    let world = diverged_on_a();
    world.act(&rebase("t")).unwrap_err();
    world.done(resolve("a.txt", ConflictSide::Current));
    let head = world.head();

    assert_eq!(world.fails(amend()), GitProblem::NotPossible);
    assert_eq!(world.head(), head);
}

#[test]
fn aborting_a_rebase_never_throws_away_edits() {
    let world = World::seeded();
    world.commit_file("b.txt", "b\n", "b");
    world.run(&["switch", "-q", "-c", "t"]);
    world.commit_file("a.txt", "suyo\n", "t");
    world.run(&["switch", "-q", "main"]);
    world.commit_file("a.txt", "mio\n", "m");
    world.act(&rebase("t")).unwrap_err();
    world.write("b.txt", "EDITADO DURANTE\n");

    assert_eq!(
        world.fails(GitAction::AbortOperation),
        GitProblem::DirtyTree
    );
    assert_eq!(world.read("b.txt"), "EDITADO DURANTE\n");

    world.write("b.txt", "b\n");
    world.write("a.txt", "fusion a mano\n");
    let blob = world.run(&["hash-object", "a.txt"]);
    world.done(GitAction::AbortOperation);
    assert_eq!(world.out(&["cat-file", "blob", &blob]), "fusion a mano");
}

#[test]
fn choosing_a_side_keeps_what_was_there() {
    let world = diverged_on_a();
    world.act(&merge("t")).unwrap_err();
    world.write("a.txt", "fusion a mano\n");
    let blob = world.run(&["hash-object", "a.txt"]);

    world.done(resolve("a.txt", ConflictSide::Incoming));

    assert_eq!(world.out(&["cat-file", "blob", &blob]), "fusion a mano");
}

#[test]
fn an_empty_step_is_skipped_when_continuing() {
    let world = diverged_on_a();
    world.act(&rebase("t")).unwrap_err();
    // Recolocando, «lo que llega» es la rama de destino: queda igual que ella y el paso se vacía.
    world.done(resolve("a.txt", ConflictSide::Incoming));
    world.done(GitAction::ContinueOperation);
    assert_eq!(world.state().operation, None);
    assert_eq!(world.read("a.txt"), "suyo\n");

    let world = World::seeded();
    world.run(&["switch", "-q", "-c", "t"]);
    let sha = world.commit_file("a.txt", "2\n", "t");
    world.run(&["switch", "-q", "main"]);
    world.commit_file("a.txt", "2\n", "igual");
    world.act(&GitAction::CherryPick { sha }).unwrap_err();
    let head = world.head();
    world.done(GitAction::ContinueOperation);
    assert_eq!(world.state().operation, None);
    assert_eq!(world.head(), head);
}

#[test]
fn a_copy_brings_back_only_what_was_discarded() {
    let world = World::seeded();
    world.commit_file("b.txt", "b\n", "b");
    world.write("a.txt", "A2\n");
    world.write("b.txt", "B2\n");
    world.done(discard(&["a.txt"]));
    world.write("b.txt", "B3\n");

    world.done(world.stash_apply(true));

    assert_eq!(world.read("a.txt"), "A2\n");
    assert_eq!(world.read("b.txt"), "B3\n");
    assert_eq!(world.state().stashes.len(), 0);
}

#[test]
fn a_copy_never_overwrites_later_work() {
    let world = World::seeded();
    world.write("a.txt", "A2\n");
    world.done(discard(&["a.txt"]));
    world.write("a.txt", "A3\n");
    assert_eq!(world.fails(world.stash_apply(true)), GitProblem::DirtyTree);
    assert_eq!(world.read("a.txt"), "A3\n");
    assert_eq!(world.state().stashes.len(), 1);

    let world = World::seeded();
    world.write("n.txt", "nuevo\n");
    world.write("dir/m.txt", "m\n");
    world.write("dir/o.txt", "o\n");
    world.done(discard(&["n.txt", "dir/m.txt"]));
    world.write("n.txt", "otro\n");
    assert_eq!(world.fails(world.stash_apply(true)), GitProblem::DirtyTree);
    assert_eq!(world.read("n.txt"), "otro\n");
    fs::remove_file(world.repo.join("n.txt")).unwrap();
    world.done(world.stash_apply(true));
    assert_eq!(world.read("n.txt"), "nuevo\n");
    assert_eq!(world.read("dir/m.txt"), "m\n");
    assert_eq!(world.read("dir/o.txt"), "o\n");
}

#[test]
fn a_copy_of_an_edit_over_staged_work_and_of_a_deletion_comes_back() {
    let world = World::seeded();
    world.commit_file("g.txt", "g\n", "g");
    world.write("a.txt", "two\n");
    world.run(&["add", "a.txt"]);
    world.write("a.txt", "three\n");
    fs::remove_file(world.repo.join("g.txt")).unwrap();
    world.done(discard(&["a.txt", "g.txt"]));
    assert_eq!(world.read("g.txt"), "g\n");

    world.done(world.stash_apply(true));

    assert_eq!(world.read("a.txt"), "three\n");
    assert!(world.text("g.txt").is_none());
    assert_eq!(world.out(&["show", ":a.txt"]), "two");
}

#[test]
fn applying_and_removing_a_stash_restores_the_index_or_keeps_it() {
    let world = World::seeded();
    world.write("a.txt", "v1\n");
    world.run(&["add", "a.txt"]);
    world.write("a.txt", "v2\n");
    world.done(GitAction::StashSave {
        message: String::new(),
        untracked: false,
    });
    world.done(world.stash_apply(true));
    assert_eq!(world.out(&["show", ":a.txt"]), "v1");
    assert_eq!(world.read("a.txt"), "v2\n");

    world.done(GitAction::StashSave {
        message: String::new(),
        untracked: false,
    });
    world.commit_file("a.txt", "otro\n", "o");
    world.act(&world.stash_apply(true)).unwrap_err();
    assert_eq!(world.state().stashes.len(), 1);
}

#[test]
fn unstaging_the_only_copy_of_a_file_is_refused() {
    let world = World::seeded();
    world.write("nuevo.txt", "trabajo\n");
    world.done(GitAction::StageAll);
    fs::remove_file(world.repo.join("nuevo.txt")).unwrap();

    assert_eq!(world.fails(unstage(&["nuevo.txt"])), GitProblem::DirtyTree);
    assert_eq!(world.fails(GitAction::UnstageAll), GitProblem::DirtyTree);
    assert_eq!(world.out(&["show", ":nuevo.txt"]), "trabajo");
}

#[test]
fn fetching_never_deletes_local_tags_or_branches() {
    for mirror in [false, true] {
        let world = World::seeded();
        world.with_remote();
        world.run(&["tag", "-a", "-m", "local", "solo-local"]);
        world.run(&["branch", "trabajo"]);
        if mirror {
            world.run(&[
                "config",
                "--add",
                "remote.origin.fetch",
                "+refs/heads/*:refs/heads/*",
            ]);
            world.run(&["switch", "-q", "--detach"]);
            world.run(&["config", "branch.main.remote", "origin"]);
        } else {
            world.run(&["config", "fetch.pruneTags", "true"]);
            world.run(&["config", "fetch.prune", "true"]);
        }

        world.done(GitAction::Fetch { any_key: false });

        assert_eq!(world.out(&["tag"]), "solo-local");
        assert!(world.out(&["branch"]).contains("trabajo"));
    }
}

#[test]
fn a_fifo_behind_a_conflict_does_not_hang() {
    let world = Arc::new(diverged_on_a());
    world.act(&merge("t")).unwrap_err();
    fs::remove_file(world.repo.join("a.txt")).unwrap();
    let pipe = world.root.join("pipe");
    let made = Command::new("mkfifo").arg(&pipe).status().unwrap();
    assert!(made.success());
    symlink(&pipe, world.repo.join("a.txt")).unwrap();
    let (tell, told) = mpsc::channel();
    let shared = Arc::clone(&world);
    thread::spawn(move || {
        let done = shared.act(&resolve("a.txt", ConflictSide::AsIs)).is_ok();
        tell.send(done).ok();
    });

    let answer = told.recv_timeout(Duration::from_secs(10));
    // Suelta al hilo si se quedó leyendo.
    if answer.is_err() {
        fs::OpenOptions::new().write(true).open(&pipe).ok();
    }

    assert_eq!(answer, Ok(true));
}

#[test]
fn a_file_called_dash_is_shown() {
    let world = World::seeded();
    world.write("-", "uno\ndos\n");

    let diff = world
        .git
        .diff(&world.repo, Area::Unstaged, "-", true)
        .unwrap();

    assert_eq!(diff.file.additions, 2);
}

#[test]
fn credentials_are_found_in_binary_marked_and_utf16_files() {
    let token = &format!("ghp_{}", "0123456789abcdefghijABCDEFGHIJ012345");
    let mut wide = vec![0xff, 0xfe];
    wide.extend(
        format!("k={token}\n")
            .encode_utf16()
            .flat_map(u16::to_le_bytes),
    );
    for (name, content) in [
        ("y.lock", format!("k={token}\n").into_bytes()),
        ("u.txt", wide),
    ] {
        let world = World::seeded();
        world.commit_file(".gitattributes", "*.lock -diff\n", "attr");
        world.write(name, content);
        world.done(GitAction::StageAll);

        assert_eq!(world.fails(commit("x")), GitProblem::Secrets, "{name}");
    }
}

#[test]
fn hash_lines_in_messages_are_kept() {
    let world = World::seeded();
    world.run(&["config", "commit.cleanup", "strip"]);
    world.write("a.txt", "2\n");
    world.done(GitAction::StageAll);
    world.done(commit("titulo\n\n# nota\nfin"));
    assert_eq!(
        world.out(&["log", "-1", "--format=%B"]).trim_end(),
        "titulo\n\n# nota\nfin"
    );

    let sha = world.head();
    world.done(GitAction::CreateTag {
        name: "v1".into(),
        sha,
        message: Some("titulo\n# 12 arreglado\nfin".into()),
    });
    assert!(
        world
            .out(&["tag", "-l", "v1", "--format=%(contents)"])
            .contains("# 12 arreglado")
    );
}

#[test]
fn only_a_few_readers_run_at_once() {
    let gate = Gate::default();
    let now = AtomicU32::new(0);
    let most = AtomicU32::new(0);

    thread::scope(|scope| {
        for _ in 0..16 {
            scope.spawn(|| {
                let _slot = gate.enter();
                most.fetch_max(now.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
                thread::sleep(Duration::from_millis(30));
                now.fetch_sub(1, Ordering::SeqCst);
            });
        }
    });

    assert_eq!(most.load(Ordering::SeqCst), 4);
}

#[test]
fn a_long_list_of_discarded_files_still_comes_back() {
    let world = World::seeded();
    let names: Vec<String> = (0..800)
        .map(|number| format!("{}-{number}.txt", "n".repeat(180)))
        .collect();
    for name in &names {
        world.write(name, "base\n");
    }
    world.done(GitAction::StageAll);
    world.done(commit("many"));
    for name in &names {
        world.write(name, "cambiado\n");
    }
    let list: Vec<&str> = names.iter().map(String::as_str).collect();

    world.done(discard(&list));
    world.done(world.stash_apply(true));

    assert_eq!(world.read(&names[799]), "cambiado\n");
}

/// Si la pila cambia mientras se aplica, se borra la que se pidió y no la que haya quedado en su sitio.
#[test]
fn the_stash_to_remove_is_looked_up_again() {
    let world = World::seeded();
    world.write("a.txt", "guardado\n");
    world.done(GitAction::StashSave {
        message: "mio".into(),
        untracked: false,
    });
    world.write("a.txt", "intruso\n");
    let intruder = world.run(&["stash", "create"]);
    world.run(&["restore", "a.txt"]);
    // Un filtro de la persona (no del repositorio) que mete otra entrada mientras se escribe el archivo.
    let filter = world.root.join("filter.sh");
    let mark = world.root.join("once");
    script(
        &filter,
        &format!(
            "[ -e {mark} ] || {{ touch {mark}; git update-ref --create-reflog -m intruso refs/stash {intruder}; }}; cat",
            mark = mark.display()
        ),
    );
    let global = world.root.join("home/.gitconfig");
    let config = format!(
        "{}[filter \"meter\"]\n\tsmudge = {}\n\tclean = cat\n",
        fs::read_to_string(&global).unwrap(),
        filter.display()
    );
    fs::write(global, config).unwrap();
    world.write(".git/info/attributes", "a.txt filter=meter\n");

    world.done(world.stash_apply(true));

    assert!(mark.exists());
    let left = world.out(&["stash", "list", "--format=%gs"]);
    assert_eq!(left, "intruso");
}

/// Medición, no comprobación de cada vez: `cargo test --release -- --ignored large`.
#[test]
#[ignore = "crea 50.000 archivos"]
fn large_repository_state_stays_under_a_second() {
    let world = World::seeded();
    for folder in 0..100 {
        for file in 0..500 {
            world.write(&format!("d{folder}/sub/f{file}.txt"), format!("{file}\n"));
        }
    }
    let timed = |label: &str, work: &dyn Fn()| {
        let start = Instant::now();
        work();
        eprintln!("{label}: {:?}", start.elapsed());
        start.elapsed()
    };
    timed("state, 50k new", &|| {
        world.state();
    });
    world.done(GitAction::StageAll);
    timed("commit 50k", &|| world.done(commit("all")));
    let clean = timed("state, 50k clean", &|| {
        world.state();
    });
    world.run(&["branch", "other", "HEAD~1"]);
    timed("switch removing 50k", &|| world.done(switch("other")));
    timed("switch adding 50k", &|| world.done(switch("main")));
    for folder in 0..100 {
        for file in 0..500 {
            world.write(&format!("d{folder}/sub/f{file}.txt"), "changed\n");
        }
    }
    let dirty = timed("state, 50k modified", &|| {
        world.state();
    });
    assert!(clean < Duration::from_secs(1));
    assert!(dirty < Duration::from_secs(1));
}

#[test]
fn a_new_file_under_a_staged_deletion_or_old_name_is_not_discarded() {
    for rename in [false, true] {
        let world = World::seeded();
        if rename {
            world.run(&["mv", "a.txt", "b.txt"]);
        } else {
            world.run(&["rm", "-q", "a.txt"]);
        }
        world.write("a.txt", "TRABAJO\n");

        assert_eq!(world.fails(discard(&["a.txt"])), GitProblem::NotPossible);
        assert_eq!(world.read("a.txt"), "TRABAJO\n");
        assert_eq!(world.out(&["stash", "list"]), "");
    }
}

#[test]
fn renamed_folders_are_not_guessed() {
    for cherry in [false, true] {
        let world = World::seeded();
        for number in 0..4 {
            world.write(&format!("viejo/f{number}"), format!("{number}\n1\n2\n3\n"));
        }
        world.run(&["add", "-A"]);
        world.run(&["commit", "-q", "-m", "v"]);
        world.run(&["switch", "-q", "-c", "o"]);
        let sha = world.commit_file("viejo/local.cfg", "de la rama\n", "c");
        world.run(&["switch", "-q", "main"]);
        world.run(&["mv", "viejo", "nuevo"]);
        world.write(".gitignore", "local.cfg\n");
        world.run(&["add", "-A"]);
        world.run(&["commit", "-q", "-m", "r"]);
        world.write("nuevo/local.cfg", "MIO\n");

        let action = if cherry {
            GitAction::CherryPick { sha }
        } else {
            merge("o")
        };
        world.act(&action).ok();

        assert_eq!(world.read("nuevo/local.cfg"), "MIO\n", "{cherry}");
    }
}

#[test]
fn hunks_are_not_offered_behind_a_filter_of_the_repository() {
    let world = World::seeded();
    world.write(".gitattributes", "*.txt filter=quita\n");
    world.run(&["config", "filter.quita.clean", "sed s/SECRETO/xxx/"]);
    world.write("f.txt", "k=SECRETO\n1\n2\n");
    world.run(&["add", "-A"]);
    world.run(&["commit", "-q", "-m", "x"]);
    world.write("f.txt", "k=SECRETO\n1b\n2\n");

    let diff = world
        .git
        .diff(&world.repo, Area::Unstaged, "f.txt", true)
        .unwrap();

    assert_eq!(diff.hunks.len(), 0);
    let stage = GitAction::StageHunk {
        path: "f.txt".into(),
        hunk: "0".repeat(32),
    };
    assert_eq!(world.fails(stage), GitProblem::NotPossible);
    assert_eq!(world.out(&["show", ":f.txt"]), "k=xxx\n1\n2");
}

#[test]
fn hunks_of_a_name_with_a_stage_prefix_or_too_big_to_apply() {
    let world = World::seeded();
    world.commit_file("0:a.txt", "1\n2\n3\n", "n");
    world.write("0:a.txt", "1\nX\n3\n");
    let diff = world
        .git
        .diff(&world.repo, Area::Unstaged, "0:a.txt", true)
        .unwrap();
    world.done(GitAction::StageHunk {
        path: "0:a.txt".into(),
        hunk: diff.hunks[0].clone(),
    });
    assert_eq!(world.out(&["show", ":0:0:a.txt"]), "1\nX\n3");

    let big = "linea de relleno 12345\n".repeat(400_000);
    world.commit_file("g", &big, "g");
    world.write("g", format!("X\n{big}"));
    let diff = world
        .git
        .diff(&world.repo, Area::Unstaged, "g", true)
        .unwrap();
    assert_eq!(diff.hunks.len(), 0);
}

#[test]
fn nothing_to_bring_or_only_deletions_do_not_block_on_ignored_files() {
    let world = World::seeded();
    world.commit_file("local.cfg", "v\n", "c");
    world.with_remote();
    world.run(&["rm", "-q", "--cached", "local.cfg"]);
    world.write(".gitignore", "local.cfg\n");
    world.run(&["add", ".gitignore"]);
    world.run(&["commit", "-q", "-m", "untrack"]);
    world.write("local.cfg", "MIO\n");
    world.done(GitAction::Pull {
        mode: PullMode::Rebase,
        any_key: false,
    });
    world.run(&["branch", "viejo", "HEAD~1"]);
    world.done(rebase("viejo"));
    assert_eq!(world.read("local.cfg"), "MIO\n");

    let world = World::seeded();
    world.commit_file(".gitignore", "local.cfg\n", "i");
    world.run(&["switch", "-q", "-c", "o"]);
    world.write("local.cfg", "v\n");
    world.run(&["add", "-f", "local.cfg"]);
    world.run(&["commit", "-q", "-m", "c"]);
    world.run(&["rm", "-q", "local.cfg"]);
    world.write("z", "z\n");
    world.run(&["add", "-A"]);
    world.run(&["commit", "-q", "-m", "quita"]);
    let sha = world.head();
    world.run(&["switch", "-q", "main"]);
    world.write("local.cfg", "MIO\n");

    // Git se niega por el borrado (conflicto), pero no por lo ignorado.
    let outcome = world.act(&GitAction::CherryPick { sha });

    assert_ne!(
        outcome.map_err(|failure| failure.problem),
        Err(GitProblem::IgnoredFiles)
    );
    assert_eq!(world.read("local.cfg"), "MIO\n");
}

#[test]
fn pulling_with_refspecs_for_tags_notes_or_other_branches() {
    for spec in [
        "+refs/tags/*:refs/tags/*",
        "+refs/notes/*:refs/notes/*",
        "one",
    ] {
        for mode in [PullMode::Merge, PullMode::Rebase] {
            let world = World::seeded();
            let (_, other) = world.with_remote();
            world.push_from(&other, "o.txt");
            world.run(&["tag", "solo-local"]);
            if spec == "one" {
                world.run(&["push", "-q", "origin", "main:otra"]);
                let one = "+refs/heads/otra:refs/remotes/origin/otra";
                world.run(&["config", "remote.origin.fetch", one]);
                world.run(&["update-ref", "-d", "refs/remotes/origin/main"]);
            } else {
                world.run(&["config", "--add", "remote.origin.fetch", spec]);
                world.run(&["config", "fetch.pruneTags", "true"]);
            }

            world.done(GitAction::Pull {
                mode,
                any_key: false,
            });

            assert_eq!(world.read("o.txt"), "theirs\n", "{spec} {mode:?}");
            assert_eq!(world.out(&["tag"]), "solo-local", "{spec} {mode:?}");
        }
    }
}

#[test]
fn a_copy_of_a_file_added_and_then_deleted_is_recovered_as_it_was() {
    let world = World::seeded();
    world.write("n", "N\n");
    world.run(&["add", "n"]);
    fs::remove_file(world.repo.join("n")).unwrap();
    world.done(discard(&["n"]));
    assert_eq!(world.read("n"), "N\n");

    world.done(world.stash_apply(true));

    assert!(world.text("n").is_none());
    assert_eq!(world.out(&["show", ":n"]), "N");
}

#[test]
fn an_intent_to_add_file_is_explained() {
    let world = World::seeded();
    world.write("i", "1\n");
    world.run(&["add", "-N", "i"]);
    world.write("a.txt", "z\n");

    let failure = world.act(&discard(&["a.txt"])).unwrap_err();

    assert_eq!(failure.problem, GitProblem::NotPossible);
    assert!(failure.output.unwrap().contains("git add -N"));
    assert_eq!(world.read("a.txt"), "z\n");
}

#[test]
fn a_stash_whose_index_clashes_says_so_and_stays() {
    let world = World::seeded();
    world.write("a.txt", "v1\n");
    world.run(&["add", "a.txt"]);
    world.done(GitAction::StashSave {
        message: String::new(),
        untracked: false,
    });
    world.commit_file("a.txt", "otro\n", "o");

    assert_eq!(world.fails(world.stash_apply(true)), GitProblem::Conflicts);
    assert_eq!(world.state().stashes.len(), 1);
    assert_eq!(world.read("a.txt"), "otro\n");
}
