//! Líneas sueltas, bloques descartados y el editor de conflictos.

use std::os::unix::fs::symlink;

use pluton_domain::git::ConflictFile;
use pluton_domain::git::tools::{ConflictBlock, ConflictPiece};

use super::*;

fn hunks(world: &World, area: Area, path: &str) -> Vec<String> {
    world.git.diff(&world.repo, area, path, true).unwrap().hunks
}

fn staged(world: &World, path: &str) -> String {
    let output = world.command(&world.repo, &["cat-file", "blob", &format!(":0:{path}")]);
    String::from_utf8(output.stdout).unwrap()
}

fn stage_lines(world: &World, path: &str, lines: &[u32]) -> GitAction {
    GitAction::StageLines {
        path: path.to_owned(),
        hunk: hunks(world, Area::Unstaged, path)[0].clone(),
        lines: lines.to_vec(),
    }
}

fn unstage_lines(world: &World, path: &str, lines: &[u32]) -> GitAction {
    GitAction::UnstageLines {
        path: path.to_owned(),
        hunk: hunks(world, Area::Staged, path)[0].clone(),
        lines: lines.to_vec(),
    }
}

#[test]
fn single_lines_are_staged_and_unstaged_keeping_endings() {
    // (antes, después, líneas elegidas, preparado, quitadas de lo preparado, preparado al final)
    for eol in ["\n", "\r\n"] {
        let world = World::seeded();
        let lines = |list: &[&str]| [list.join(eol).as_str(), eol].concat();
        world.commit_file("f.txt", &lines(&["a", "b", "c"]), "f");
        world.write("f.txt", lines(&["a", "B", "c", "d"]));
        // ` a`, `-b`, `+B`, ` c`, `+d`.
        world.done(stage_lines(&world, "f.txt", &[4]));
        assert_eq!(staged(&world, "f.txt"), lines(&["a", "b", "c", "d"]));
        world.done(stage_lines(&world, "f.txt", &[1, 2]));
        assert_eq!(staged(&world, "f.txt"), lines(&["a", "B", "c", "d"]));
        world.done(unstage_lines(&world, "f.txt", &[4]));
        assert_eq!(staged(&world, "f.txt"), lines(&["a", "B", "c"]));
        assert_eq!(world.read("f.txt"), lines(&["a", "B", "c", "d"]));
    }
}

#[test]
fn a_file_without_a_final_newline_survives() {
    let world = World::seeded();
    world.commit_file("f.txt", "a\nb", "f");
    world.write("f.txt", "a\nb\nc");
    // ` a`, `-b`, `+b`, `+c`: solo la última.
    world.done(stage_lines(&world, "f.txt", &[3]));
    assert_eq!(staged(&world, "f.txt"), "a\nb\nc");
    // El salto de `b` es parte del cambio: se quita todo junto.
    world.done(unstage_lines(&world, "f.txt", &[1, 2, 3]));
    assert_eq!(staged(&world, "f.txt"), "a\nb");
}

#[test]
fn context_lines_and_stale_blocks_are_refused() {
    let world = World::seeded();
    world.write("a.txt", "one\ntwo\n");
    let stale = stage_lines(&world, "a.txt", &[1]);
    assert_eq!(
        world.fails(stage_lines(&world, "a.txt", &[0])),
        GitProblem::Invalid
    );
    assert_eq!(
        world.fails(stage_lines(&world, "a.txt", &[7])),
        GitProblem::Invalid
    );
    world.write("a.txt", "one\nthree\n");
    assert_eq!(world.fails(stale), GitProblem::Changed);
    assert_eq!(staged(&world, "a.txt"), "one\n");
}

#[test]
fn a_discarded_block_can_be_brought_back() {
    let world = World::seeded();
    let before = (0..30)
        .map(|n| n.to_string())
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    world.commit_file("f.txt", &before, "f");
    let after = before
        .replace("\n2\n", "\nTWO\n")
        .replace("\n25\n", "\nX\n");
    world.write("f.txt", &after);
    let second = hunks(&world, Area::Unstaged, "f.txt")[1].clone();

    world.done(GitAction::DiscardHunk {
        path: "f.txt".to_owned(),
        hunk: second,
    });

    assert_eq!(world.read("f.txt"), before.replace("\n2\n", "\nTWO\n"));
    let copy = world.state().stashes[0].clone();
    assert!(copy.backup);
    let back = GitAction::StashApply {
        sha: copy.sha,
        remove: true,
    };
    world.write("f.txt", "other\n");
    assert_eq!(world.fails(&back), GitProblem::DirtyTree);
    world.write("f.txt", before.replace("\n2\n", "\nTWO\n"));
    world.done(back);
    assert_eq!(world.read("f.txt"), after);
}

/// `main` y `other` cambian la misma línea; queda la mezcla a medias.
fn conflicted(base: &str, ours: &str, theirs: &str) -> World {
    let world = World::seeded();
    world.commit_file("f.txt", base, "base");
    world.run(&["switch", "-q", "-c", "other"]);
    world.commit_file("f.txt", theirs, "theirs");
    world.run(&["switch", "-q", "main"]);
    world.commit_file("f.txt", ours, "ours");
    assert!(
        !world
            .command(&world.repo, &["merge", "other"])
            .status
            .success()
    );
    world
}

fn conflict(world: &World) -> ConflictFile {
    world.git.conflict(&world.repo, "f.txt").unwrap()
}

fn save(version: &str, text: &str) -> GitAction {
    GitAction::SaveConflict {
        path: "f.txt".to_owned(),
        version: version.to_owned(),
        text: text.to_owned(),
    }
}

fn same(text: &str) -> ConflictPiece {
    ConflictPiece::Same {
        text: text.to_owned(),
    }
}

fn clash(current: &str, base: &str, incoming: &str) -> ConflictPiece {
    ConflictPiece::Conflict {
        current: current.to_owned(),
        base: Some(base.to_owned()),
        incoming: incoming.to_owned(),
    }
}

#[test]
fn a_conflict_comes_in_pieces_and_is_saved_and_staged() {
    let world = conflicted("a\nb\nc\n", "a\nMINE\nc\n", "a\nTHEIRS\nc\n");
    let file = conflict(&world);
    assert_eq!(file.block, None);
    assert_eq!(
        file.pieces,
        [same("a\n"), clash("MINE\n", "b\n", "THEIRS\n"), same("c\n")]
    );
    assert_eq!(file.current_label, "main");
    assert!(file.incoming_label.ends_with("theirs"));

    let marked = "a\n<<<<<<< x\n1\n=======\n2\n>>>>>>> y\n";
    assert_eq!(
        world.fails(save(&file.version, marked)),
        GitProblem::Conflicts
    );
    world.write("f.txt", "edited meanwhile\n");
    assert_eq!(world.fails(save(&file.version, "x\n")), GitProblem::Changed);

    let replaced = world.run(&["hash-object", "--no-filters", "f.txt"]);
    let file = conflict(&world);
    let mode = fs::Permissions::from_mode(0o755);
    fs::set_permissions(world.repo.join("f.txt"), mode).unwrap();
    world.done(save(&file.version, "a\nBOTH\nc\n"));
    assert_eq!(staged(&world, "f.txt"), "a\nBOTH\nc\n");
    assert_eq!(world.state().conflicts.len(), 0);
    // Lo que había a mano antes de guardar queda en los objetos.
    assert_eq!(
        world.run(&["cat-file", "blob", &replaced]),
        "edited meanwhile"
    );
    assert_eq!(
        fs::metadata(world.repo.join("f.txt"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o755
    );
}

#[test]
fn conflicts_keep_crlf_and_a_missing_final_newline() {
    let world = conflicted("a\r\nb", "a\r\nMINE", "a\r\nTHEIRS");
    let file = conflict(&world);
    assert_eq!(file.pieces, [same("a\r\n"), clash("MINE", "b", "THEIRS")]);
    // Como lo mandaría un cuadro de texto, con solo `\n`.
    world.done(save(&file.version, "a\nMINE"));
    assert_eq!(world.read("f.txt"), "a\r\nMINE");
}

#[test]
fn while_replaying_current_is_still_the_persons_side() {
    let world = World::seeded();
    world.commit_file("f.txt", "b\n", "base");
    world.run(&["switch", "-q", "-c", "mine"]);
    world.commit_file("f.txt", "MINE\n", "mine");
    world.run(&["switch", "-q", "main"]);
    world.commit_file("f.txt", "MAIN\n", "main work");
    world.run(&["switch", "-q", "mine"]);
    assert!(
        !world
            .command(&world.repo, &["rebase", "main"])
            .status
            .success()
    );

    let file = conflict(&world);
    assert_eq!(file.pieces, [clash("MINE\n", "b\n", "MAIN\n")]);
    assert_eq!(file.current_label, "mine");
    assert!(file.incoming_label.ends_with("main work"));
}

#[test]
fn what_cannot_be_fixed_here_is_blocked_without_showing_it() {
    let blocked = |world: &World, path: &str| {
        let file = world.git.conflict(&world.repo, path).unwrap();
        assert_eq!(file.pieces.len(), 0);
        file.block.unwrap()
    };
    let world = conflicted("b\n", "x\0\n", "y\n");
    assert_eq!(blocked(&world, "f.txt"), ConflictBlock::Binary);
    assert_eq!(
        world.fails(save(&conflict(&world).version, "z\n")),
        GitProblem::NotPossible
    );
    let token = format!("ghp_{}", "a1B2c3D4e5F6g7H8i9J0k1L2m3N4o5P6q7R8");
    let world = conflicted("b\n", &format!("{token}\n"), "y\n");
    assert_eq!(blocked(&world, "f.txt"), ConflictBlock::Sensitive);
    let big = "x".repeat(3 * 1024 * 1024);
    let world = conflicted("b\n", &big, "y\n");
    assert_eq!(blocked(&world, "f.txt"), ConflictBlock::TooBig);
    let world = conflicted("b\n", "mine\n", "y\n");
    fs::remove_file(world.repo.join("f.txt")).unwrap();
    symlink("/etc/hostname", world.repo.join("f.txt")).unwrap();
    assert_eq!(blocked(&world, "f.txt"), ConflictBlock::Special);

    let world = World::seeded();
    world.run(&["switch", "-q", "-c", "other"]);
    world.run(&["rm", "-q", "a.txt"]);
    world.run(&["commit", "-q", "-m", "removed"]);
    world.run(&["switch", "-q", "main"]);
    world.commit_file("a.txt", "changed\n", "changed");
    assert!(
        !world
            .command(&world.repo, &["merge", "other"])
            .status
            .success()
    );
    assert_eq!(blocked(&world, "a.txt"), ConflictBlock::Deleted);
}

#[test]
fn a_discarded_block_comes_back_next_to_other_staged_and_unstaged_changes() {
    for eol in ["\n", "\r\n"] {
        let world = World::seeded();
        let text = |changed: &[usize]| {
            let lines: Vec<String> = (0..40)
                .map(|n| {
                    if changed.contains(&n) {
                        format!("new {n}")
                    } else {
                        n.to_string()
                    }
                })
                .collect();
            [lines.join(eol).as_str(), eol].concat()
        };
        world.commit_file("f.txt", &text(&[]), "f");
        world.write("f.txt", text(&[2, 20, 35]));
        world.done(GitAction::StageHunk {
            path: "f.txt".to_owned(),
            hunk: hunks(&world, Area::Unstaged, "f.txt")[0].clone(),
        });
        world.done(GitAction::DiscardHunk {
            path: "f.txt".to_owned(),
            hunk: hunks(&world, Area::Unstaged, "f.txt")[0].clone(),
        });
        assert_eq!(world.read("f.txt"), text(&[2, 35]));
        let prepared = staged(&world, "f.txt");

        world.done(GitAction::StashApply {
            sha: world.state().stashes[0].sha.clone(),
            remove: true,
        });

        assert_eq!(world.read("f.txt"), text(&[2, 20, 35]));
        assert_eq!(staged(&world, "f.txt"), prepared);
        assert_eq!(world.state().stashes.len(), 0);
    }
}
