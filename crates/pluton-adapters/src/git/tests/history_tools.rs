//! Comparar, avisar antes de mezclar, commits sueltos, unir, copiar, devolver, ignorar, borrar del remoto y otras
//! carpetas de trabajo.

use std::os::unix::fs::symlink;

use pluton_domain::git::IgnoreScope;

use super::*;

/// `main` y `other` con `a.txt` distinto.
fn forked() -> World {
    let world = World::seeded();
    world.run(&["switch", "-q", "-c", "other"]);
    world.commit_file("a.txt", "theirs\n", "theirs");
    world.commit_file("new.txt", "n\n", "new");
    world.run(&["switch", "-q", "main"]);
    world.commit_file("a.txt", "mine\n", "mine");
    world
}

fn everything(world: &World) -> (String, String, String) {
    (
        world.run(&["count-objects", "-v"]),
        world.run(&["for-each-ref"]),
        world.run(&["status", "--porcelain"]),
    )
}

#[test]
fn a_merge_is_previewed_without_touching_anything() {
    let world = forked();
    let before = everything(&world);
    let preview = world.git.preview_merge(&world.repo, "other").unwrap();
    assert!(preview.known);
    assert_eq!((preview.incoming, preview.own), (2, 1));
    assert_eq!(preview.conflicts, ["a.txt"]);
    assert_eq!(everything(&world), before);

    let ran = world.root.join("ran");
    world.run(&[
        "config",
        "merge.mine.driver",
        &format!("touch {}", ran.display()),
    ]);
    world.write(".git/info/attributes", "* merge=mine\n");
    assert!(!world.git.preview_merge(&world.repo, "other").unwrap().known);
    assert!(!ran.exists());
}

#[test]
fn two_places_are_compared_and_secret_files_withheld() {
    let world = World::seeded();
    let from = world.head();
    world.commit_file(".env", "KEY=value\n", "env");
    let to = world.commit_file("a.txt", "one\ntwo\n", "two");

    let compare = world
        .git
        .compare(&world.repo, &from, Some(&to), true)
        .unwrap();
    assert_eq!((compare.ahead, compare.behind), (2, 0));
    assert_eq!(compare.files.len(), 2);
    assert_eq!(compare.files[0].diff, Diff::Withheld(NoDiff::SecretsFile));
    assert_eq!(compare.files[1].additions, 1);

    world.write("a.txt", "one\ntwo\nthree\n");
    let working = world.git.compare(&world.repo, &to, None, true).unwrap();
    assert_eq!(working.files.len(), 1);
    assert_eq!(working.files[0].additions, 1);
}

#[test]
fn lost_commits_are_the_loose_tips() {
    let world = World::seeded();
    assert_eq!(
        world.git.lost_commits(&world.repo).unwrap().commits.len(),
        0
    );
    world.commit_file("b.txt", "b\n", "lost one");
    let tip = world.commit_file("c.txt", "c\n", "lost tip");
    world.run(&["reset", "-q", "--hard", "HEAD~2"]);
    world.write("a.txt", "stashed\n");
    world.run(&["stash", "push", "-q"]);
    world.write("a.txt", "stashed again\n");
    world.run(&["stash", "push", "-q"]);

    let lost = world.git.lost_commits(&world.repo).unwrap();
    assert_eq!(lost.commits.len(), 1, "{:?}", lost.commits);
    assert_eq!(lost.commits[0].sha, tip);
    assert_eq!(lost.commits[0].message, "lost tip");
}

#[test]
fn squash_stages_everything_and_refuses_what_would_get_stuck() {
    let world = forked();
    let squash = GitAction::SquashMerge {
        branch: "other".to_owned(),
    };
    let head = world.head();
    assert_eq!(world.fails(&squash), GitProblem::Conflicts);
    assert_eq!(world.state().conflicts.len(), 0);
    assert_eq!(world.read("a.txt"), "mine\n");

    world.run(&["reset", "-q", "--hard", "HEAD~1"]);
    world.write("x.txt", "x\n");
    world.run(&["add", "x.txt"]);
    assert_eq!(world.fails(&squash), GitProblem::DirtyTree);
    world.run(&["rm", "-q", "-f", "x.txt"]);
    let base = world.head();
    world.done(&squash);
    assert_eq!(world.head(), base);
    assert_ne!(head, base);
    assert_eq!(names(&world.state().staged), ["a.txt", "new.txt"]);
    assert_eq!(world.state().operation, None);
}

#[test]
fn several_commits_are_copied_and_a_stop_can_be_continued() {
    let world = forked();
    let shas: Vec<String> = world
        .run(&["rev-list", "--reverse", "main..other"])
        .lines()
        .map(str::to_owned)
        .collect();
    let pick = GitAction::CherryPickMany { shas };
    assert_eq!(world.fails(&pick), GitProblem::Conflicts);
    assert_eq!(world.state().operation, Some(Operation::CherryPick));
    world.write("a.txt", "both\n");
    world.done(GitAction::Stage {
        paths: paths(&["a.txt"]),
    });
    world.done(GitAction::ContinueOperation);
    assert_eq!(world.run(&["log", "-1", "--format=%s"]), "new");

    world.run(&["switch", "-q", "-c", "side", "HEAD~2"]);
    world.commit_file("s.txt", "s\n", "s");
    world.run(&["merge", "-q", "--no-edit", "-X", "theirs", "other"]);
    let merge = world.head();
    world.run(&["switch", "-q", "main"]);
    assert_eq!(
        world.fails(GitAction::CherryPickMany { shas: vec![merge] }),
        GitProblem::NotPossible
    );
}

#[test]
fn a_file_is_restored_with_a_copy_of_what_was_there() {
    let world = World::seeded();
    let old = world.head();
    world.commit_file("a.txt", "two\n", "two");
    let restore = |sha: &str, path: &str| GitAction::RestoreFile {
        sha: sha.to_owned(),
        path: path.to_owned(),
    };
    assert_eq!(
        world.fails(restore(&old, "nothing.txt")),
        GitProblem::Changed
    );
    world.write("a.txt", "unsaved\n");
    world.done(restore(&old, "a.txt"));
    assert_eq!(world.read("a.txt"), "one\n");
    assert_eq!(world.state().staged.len(), 0);

    let copy = world.state().stashes[0].sha.clone();
    world.done(GitAction::StashApply {
        sha: copy,
        remove: true,
    });
    assert_eq!(world.read("a.txt"), "unsaved\n");

    // Un ignorado no tendría copia.
    world.run(&["checkout", "-q", "a.txt"]);
    world.run(&["rm", "-q", "a.txt"]);
    world.run(&["commit", "-q", "-m", "gone"]);
    world.write(".git/info/exclude", "a.txt\n");
    world.write("a.txt", "mine\n");
    assert_eq!(
        world.fails(restore(&old, "a.txt")),
        GitProblem::IgnoredFiles
    );
    assert_eq!(world.read("a.txt"), "mine\n");
}

#[test]
fn ignoring_appends_one_escaped_line_and_keeps_the_rest() {
    let world = World::seeded();
    let ignore = |path: &str, scope, untrack| GitAction::Ignore {
        path: path.to_owned(),
        scope,
        untrack,
    };
    world.write(".gitignore", "keep\r\nlast");
    world.write("dir/we[1]?.log", "x\n");
    world.done(ignore("dir/we[1]?.log", IgnoreScope::File, false));
    assert_eq!(
        world.read(".gitignore"),
        "keep\r\nlast\r\n/dir/we\\[1\\]\\?.log"
    );
    world.done(ignore("dir/we[1]?.log", IgnoreScope::File, false));
    world.done(ignore("dir/we[1]?.log", IgnoreScope::Folder, false));
    world.done(ignore("dir/we[1]?.log", IgnoreScope::Extension, false));
    assert_eq!(
        world.read(".gitignore"),
        "keep\r\nlast\r\n/dir/we\\[1\\]\\?.log\r\n/dir/\r\n*.log"
    );
    assert_eq!(names(&world.state().unstaged), [".gitignore"]);

    for (path, scope) in [
        (".env", IgnoreScope::Extension),
        ("a.txt", IgnoreScope::Folder),
    ] {
        assert_eq!(world.fails(ignore(path, scope, false)), GitProblem::Invalid);
    }
    world.done(ignore("a.txt", IgnoreScope::File, true));
    assert_eq!(world.run(&["ls-files"]), "");
    assert!(world.repo.join("a.txt").exists());

    let world = World::seeded();
    let outside = world.root.join("outside");
    fs::write(&outside, "safe\n").unwrap();
    symlink(&outside, world.repo.join(".gitignore")).unwrap();
    assert_eq!(
        world.fails(ignore("a.txt", IgnoreScope::File, true)),
        GitProblem::NotPossible
    );
    assert_eq!(fs::read_to_string(outside).unwrap(), "safe\n");
    assert_eq!(world.run(&["ls-files"]), "a.txt");
}

#[test]
fn a_remote_branch_is_deleted_only_as_it_was_seen_and_never_the_main_one() {
    let world = World::seeded();
    let (bare, other) = world.with_remote();
    let delete = |name: &str| GitAction::DeleteRemoteBranch {
        name: name.to_owned(),
        any_key: false,
    };
    for branch in ["old", "moving"] {
        world.run(&["push", "-q", "origin", &format!("main:{branch}")]);
    }
    world.run(&["remote", "set-head", "origin", "main"]);
    assert_eq!(world.fails(delete("origin/main")), GitProblem::NotPossible);
    world.done(delete("origin/old"));
    assert_eq!(
        world.run_in(&bare, &["for-each-ref", "--format=%(refname)"]),
        "refs/heads/main\nrefs/heads/moving"
    );

    world.run_in(&other, &["fetch", "-q"]);
    world.run_in(&other, &["switch", "-q", "moving"]);
    world.push_from(&other, "theirs.txt");
    assert_eq!(
        world.fails(delete("origin/moving")),
        GitProblem::RemoteAhead
    );
    assert!(
        world
            .run_in(&bare, &["for-each-ref", "--format=%(refname)"])
            .contains("moving")
    );
}

#[test]
fn an_empty_agent_does_not_connect_to_delete() {
    let (world, marker) = super::ssh_world(1);
    world.run(&["update-ref", "refs/remotes/origin/old", "HEAD"]);
    assert_eq!(
        world.fails(GitAction::DeleteRemoteBranch {
            name: "origin/old".to_owned(),
            any_key: false,
        }),
        GitProblem::AgentEmpty
    );
    assert!(!marker.exists());
}

#[test]
fn worktrees_are_added_listed_and_removed_only_when_nothing_is_lost() {
    let world = World::seeded();
    assert_eq!(world.state().worktrees.len(), 0);
    world.run(&["branch", "feature/x"]);
    let parent = world.root.join("trees");
    fs::create_dir_all(&parent).unwrap();
    let never = AtomicBool::new(false);
    let add = |branch: &str| {
        world
            .git
            .add_worktree(&world.repo, branch, &parent, &never)
            .map_err(|failure| failure.problem)
    };
    add("feature/x").unwrap();
    let folder = parent.join("repo-feature-x");
    assert!(folder.join("a.txt").exists());
    assert_eq!(add("feature/x"), Err(GitProblem::NotPossible));
    assert_eq!(add("main"), Err(GitProblem::NotPossible));

    let trees = world.state().worktrees;
    assert_eq!(trees.len(), 2);
    assert!(trees[0].main && trees[0].current);
    assert_eq!(trees[1].branch.as_deref(), Some("feature/x"));
    let id = trees[1].id.clone();
    assert_eq!(
        world.git.worktree_folder(&world.repo, &id).unwrap(),
        folder.canonicalize().unwrap()
    );
    let remove = |id: &str| GitAction::RemoveWorktree {
        worktree: id.to_owned(),
    };
    assert_eq!(world.fails(remove(&trees[0].id)), GitProblem::NotPossible);

    fs::write(folder.join("new.txt"), "n").unwrap();
    assert_eq!(world.fails(remove(&id)), GitProblem::DirtyTree);
    fs::remove_file(folder.join("new.txt")).unwrap();
    world.write(".git/info/exclude", "local.env\n");
    fs::write(folder.join("local.env"), "mine").unwrap();
    assert_eq!(world.fails(remove(&id)), GitProblem::IgnoredFiles);
    fs::remove_file(folder.join("local.env")).unwrap();
    world.run_in(&folder, &["update-index", "--assume-unchanged", "a.txt"]);
    fs::write(folder.join("a.txt"), "hidden").unwrap();
    assert_eq!(world.fails(remove(&id)), GitProblem::NotPossible);
    world.run_in(&folder, &["update-index", "--no-assume-unchanged", "a.txt"]);
    world.run_in(&folder, &["checkout", "-q", "a.txt"]);
    world.run_in(&folder, &["switch", "-q", "--detach"]);
    world.run_in(
        &folder,
        &["commit", "-q", "--allow-empty", "-m", "only here"],
    );
    assert_eq!(world.fails(remove(&id)), GitProblem::NotPossible);
    world.run_in(&folder, &["switch", "-q", "feature/x"]);

    world.done(remove(&id));
    assert!(!folder.exists());
    assert_eq!(world.state().worktrees.len(), 0);
}
