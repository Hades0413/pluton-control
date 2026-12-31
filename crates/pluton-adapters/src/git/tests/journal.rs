//! Deshacer y rehacer, con el diario de la aplicación y `git` de verdad.

use std::path::PathBuf;

use pluton_application::LocalGit;
use pluton_application::ports::{DataError, LocalRepoStore};
use pluton_domain::git::{Outcome, State, StepKind, StoredRepo};

use super::*;

struct One(PathBuf);

impl LocalRepoStore for One {
    fn local_repos(&self) -> Result<Vec<StoredRepo>, DataError> {
        Ok(vec![StoredRepo {
            id: "r".to_owned(),
            path: self.0.clone(),
            group: None,
        }])
    }
    fn add_local_repos(&self, _: &[PathBuf]) -> Result<(), DataError> {
        Ok(())
    }
    fn remove_local_repo(&self, _: &str) -> Result<(), DataError> {
        Ok(())
    }
    fn group_local_repos(&self, _: &[String], _: Option<&str>) -> Result<(), DataError> {
        Ok(())
    }
}

pub(super) struct Desk<'a> {
    world: &'a World,
    app: LocalGit<GitCli, One>,
}

impl<'a> Desk<'a> {
    pub(super) fn new(world: &'a World) -> Self {
        let git = GitCli::new(world.git.env.clone());
        Self {
            world,
            app: LocalGit::new(git, One(world.repo.clone()), None),
        }
    }

    fn state(&self) -> State {
        match self.app.state("r").unwrap() {
            Outcome::Done(state) => *state,
            Outcome::Failed { problem, .. } => panic!("{problem:?}"),
        }
    }

    pub(super) fn act(&self, action: &GitAction) -> Option<GitProblem> {
        match self.app.act("r", action).unwrap() {
            Outcome::Done(_) => None,
            Outcome::Failed { problem, .. } => Some(problem),
        }
    }

    pub(super) fn done(&self, action: &GitAction) {
        // Si falla, que se lea qué contestó git.
        if let Outcome::Failed {
            problem, output, ..
        } = self.app.act("r", action).unwrap()
        {
            panic!("{problem:?} {output:?}");
        }
    }

    pub(super) fn undo(&self) -> Option<GitAction> {
        self.state()
            .undo
            .map(|step| GitAction::Undo { token: step.token })
    }

    fn redo(&self) -> Option<GitAction> {
        self.state()
            .redo
            .map(|step| GitAction::Redo { token: step.token })
    }

    /// Commits, ramas, índice y archivos: todo lo que no se puede perder.
    fn snapshot(&self) -> String {
        let world = self.world;
        let head = world.command(&world.repo, &["symbolic-ref", "-q", "HEAD"]);
        let mut shot = String::from_utf8_lossy(&head.stdout).into_owned();
        for args in [
            &["rev-parse", "-q", "--verify", "HEAD"][..],
            &[
                "for-each-ref",
                "--format=%(refname) %(objectname) %(upstream)",
            ],
            &["ls-files", "-s"],
        ] {
            shot.push_str(&String::from_utf8_lossy(
                &world.command(&world.repo, args).stdout,
            ));
        }
        let mut files: Vec<_> = fs::read_dir(&world.repo)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.is_file())
            .collect();
        files.sort();
        for file in files {
            let content = fs::read_to_string(&file).unwrap();
            shot.extend([&file.display().to_string(), "=", &content, "\n"]);
        }
        shot
    }

    /// Deshace y rehace una acción comprobando que los dos extremos vuelven exactos.
    fn round_trip(&self, action: &GitAction, step: StepKind) {
        let before = self.snapshot();
        self.done(action);
        let after = self.snapshot();
        assert_eq!(self.state().undo.unwrap().step, step);
        self.done(&self.undo().unwrap());
        let undone = self.snapshot();
        // Lo confirmado vuelve a estar preparado: lo demás, igual.
        if !matches!(
            step,
            StepKind::Commit | StepKind::Amend | StepKind::UndoCommit
        ) {
            assert_eq!(undone, before, "{step:?}");
        }
        self.done(&self.redo().unwrap());
        assert_eq!(self.snapshot(), after, "{step:?}");
        self.done(&self.undo().unwrap());
        assert_eq!(self.snapshot(), undone, "{step:?}");
        self.done(&self.redo().unwrap());
    }
}

fn create(name: &str, switch: bool) -> GitAction {
    GitAction::CreateBranch {
        name: name.to_owned(),
        from: None,
        switch,
    }
}

fn switch(name: &str) -> GitAction {
    GitAction::SwitchBranch {
        name: name.to_owned(),
    }
}

fn merge(branch: &str) -> GitAction {
    GitAction::Merge {
        branch: branch.to_owned(),
    }
}

#[test]
fn every_step_is_undone_and_redone() {
    let world = World::seeded();
    let desk = Desk::new(&world);
    assert!(desk.undo().is_none());

    world.write("b.txt", "b\n");
    world.run(&["add", "b.txt"]);
    desk.round_trip(&commit("b"), StepKind::Commit);
    world.write("b.txt", "bb\n");
    world.run(&["add", "b.txt"]);
    let amend = GitAction::Commit {
        message: "b2".to_owned(),
        amend: true,
        allow_secrets: false,
        co_authors: Vec::new(),
    };
    desk.round_trip(&amend, StepKind::Amend);
    desk.round_trip(&GitAction::UndoCommit, StepKind::UndoCommit);
    world.run(&["commit", "-q", "-m", "b again"]);

    // Algo sin guardar acompaña a todo.
    world.write("a.txt", "unsaved\n");
    desk.round_trip(&create("work", true), StepKind::CreateBranch);
    desk.round_trip(&switch("main"), StepKind::SwitchBranch);
    let rename = GitAction::RenameBranch {
        name: "work".to_owned(),
        new_name: "kept".to_owned(),
    };
    desk.round_trip(&rename, StepKind::RenameBranch);
    world.run(&["config", "branch.kept.remote", "."]);
    world.run(&["config", "branch.kept.merge", "refs/heads/main"]);
    let delete = GitAction::DeleteBranch {
        name: "kept".to_owned(),
        force: true,
    };
    desk.round_trip(&delete, StepKind::DeleteBranch);

    world.run(&["switch", "-q", "-c", "side"]);
    world.commit_file("s.txt", "s\n", "side");
    world.run(&["switch", "-q", "main"]);
    let side = world.run(&["rev-parse", "side"]);
    desk.round_trip(&merge("side"), StepKind::Merge);
    desk.round_trip(&GitAction::Revert { sha: side.clone() }, StepKind::Revert);
    world.run(&["switch", "-q", "-c", "pick", "HEAD~2"]);
    world.commit_file("p.txt", "p\n", "p");
    let picked = GitAction::CherryPick { sha: side };
    desk.round_trip(&picked, StepKind::CherryPick);
    // Recolocar exige no tener nada sin guardar.
    world.run(&["checkout", "-q", "a.txt"]);
    desk.round_trip(
        &GitAction::Rebase {
            onto: "main".to_owned(),
        },
        StepKind::Rebase,
    );
    world.write("a.txt", "unsaved\n");
    for mode in [ResetMode::Soft, ResetMode::Mixed] {
        let sha = world.run(&["rev-parse", "HEAD~1"]);
        desk.done(&GitAction::ResetTo { sha, mode });
        assert_eq!(desk.state().undo.unwrap().step, StepKind::Reset);
        desk.done(&desk.undo().unwrap());
        world.run(&["reset", "-q", "HEAD"]);
    }
    assert_eq!(world.read("a.txt"), "unsaved\n");
}

#[test]
fn leaving_a_detached_head_is_undone_back_to_the_same_commit() {
    let world = World::seeded();
    let desk = Desk::new(&world);
    world.commit_file("b.txt", "b\n", "b");
    world.run(&["switch", "-q", "--detach", "HEAD~1"]);
    desk.round_trip(&switch("main"), StepKind::SwitchBranch);
    world.run(&["switch", "-q", "--detach", "HEAD~1"]);
    desk.round_trip(&create("from-there", true), StepKind::CreateBranch);
}

#[test]
fn the_first_commit_can_be_undone_and_redone() {
    let world = World::new();
    let desk = Desk::new(&world);
    world.write("a.txt", "a\n");
    world.run(&["add", "a.txt"]);
    desk.done(&commit("first"));
    let head = world.head();
    desk.done(&desk.undo().unwrap());
    assert_eq!(world.state().head, None);
    assert_eq!(names(&world.state().staged), ["a.txt"]);
    desk.done(&desk.redo().unwrap());
    assert_eq!(world.head(), head);
}

#[test]
fn an_outside_change_or_a_stale_token_offers_nothing() {
    let world = World::seeded();
    let desk = Desk::new(&world);
    desk.done(&create("x", true));
    let old = desk.undo().unwrap();
    world.run(&["commit", "-q", "--allow-empty", "-m", "outside"]);
    assert!(desk.undo().is_none());
    assert_eq!(desk.act(&old), Some(GitProblem::Changed));
    world.run(&["reset", "-q", "--hard", "HEAD~1"]);
    desk.done(&old);
    assert_eq!(desk.act(&old), Some(GitProblem::Changed));
    // Una acción nueva borra lo rehacible.
    assert!(desk.redo().is_some());
    desk.done(&create("y", false));
    assert!(desk.redo().is_none());
}

#[test]
fn undoing_never_drops_what_was_staged_afterwards() {
    let world = World::seeded();
    let desk = Desk::new(&world);
    world.run(&["switch", "-q", "-c", "side"]);
    world.commit_file("s.txt", "s\n", "side");
    world.run(&["switch", "-q", "main"]);
    desk.done(&merge("side"));
    world.write("a.txt", "staged\n");
    world.run(&["add", "a.txt"]);
    let undo = desk.undo().unwrap();
    assert_eq!(desk.act(&undo), Some(GitProblem::DirtyTree));
    assert_eq!(names(&world.state().staged), ["a.txt"]);
}

/// Una mezcla que se para por un conflicto.
fn clashing() -> World {
    let world = World::seeded();
    world.run(&["switch", "-q", "-c", "other"]);
    world.commit_file("a.txt", "theirs\n", "theirs");
    world.run(&["switch", "-q", "main"]);
    world.commit_file("a.txt", "mine\n", "mine");
    world
}

#[test]
fn a_merge_finished_after_conflicts_counts_as_one_and_an_abandoned_one_is_forgotten() {
    for finish_by_commit in [false, true] {
        let world = clashing();
        let desk = Desk::new(&world);
        let head = world.head();
        assert_eq!(desk.act(&merge("other")), Some(GitProblem::Conflicts));
        assert!(desk.undo().is_none());
        world.write("a.txt", "both\n");
        desk.done(&GitAction::Stage {
            paths: paths(&["a.txt"]),
        });
        desk.done(&if finish_by_commit {
            commit("merged")
        } else {
            GitAction::ContinueOperation
        });
        assert_eq!(desk.state().undo.unwrap().step, StepKind::Merge);
        desk.done(&desk.undo().unwrap());
        assert_eq!(world.head(), head);
    }
    let world = clashing();
    let desk = Desk::new(&world);
    assert_eq!(desk.act(&merge("other")), Some(GitProblem::Conflicts));
    desk.done(&GitAction::AbortOperation);
    assert!(desk.undo().is_none());
}

#[test]
fn something_pushed_has_to_be_confirmed() {
    let world = World::seeded();
    world.with_remote();
    let desk = Desk::new(&world);
    world.write("b.txt", "b\n");
    world.run(&["add", "b.txt"]);
    desk.done(&commit("b"));
    assert!(!desk.state().undo.unwrap().pushed);
    world.run(&["push", "-q"]);
    assert!(desk.state().undo.unwrap().pushed);
}

struct Random(u64);

impl Random {
    fn below(&mut self, limit: usize) -> usize {
        // xorshift: repetible y sin dependencias.
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 % u64::try_from(limit).unwrap()).unwrap()
    }
}

fn random_action(world: &World, random: &mut Random, number: usize) -> GitAction {
    let branches: Vec<String> = world
        .run(&["for-each-ref", "--format=%(refname:short)", "refs/heads"])
        .lines()
        .map(str::to_owned)
        .collect();
    let commits: Vec<String> = world
        .run(&["rev-list", "--all", "--no-merges", "-n20"])
        .lines()
        .map(str::to_owned)
        .collect();
    let branch = branches[random.below(branches.len())].clone();
    let sha = commits[random.below(commits.len())].clone();
    match random.below(12) {
        0 | 1 => {
            world.write(&format!("f{}.txt", random.below(4)), format!("{number}\n"));
            world.run(&["add", "-A"]);
            commit(&format!("c{number}"))
        }
        2 => GitAction::UndoCommit,
        3 => create(&format!("b{number}"), random.below(2) == 0),
        4 => switch(&branch),
        5 => GitAction::DeleteBranch {
            name: branch,
            force: true,
        },
        6 => GitAction::RenameBranch {
            name: branch,
            new_name: format!("r{number}"),
        },
        7 => merge(&branch),
        8 => GitAction::CherryPick { sha },
        9 => GitAction::Revert { sha },
        10 => GitAction::ResetTo {
            sha,
            mode: if random.below(2) == 0 {
                ResetMode::Soft
            } else {
                ResetMode::Mixed
            },
        },
        _ => GitAction::Rebase { onto: branch },
    }
}

#[test]
fn two_hundred_random_sequences_undo_and_redo_to_the_same_place() {
    let world = World::seeded();
    let mut random = Random(0x9e37_79b9_7f4a_7c15);
    let mut undone_in_total = 0;
    for sequence in 0..200 {
        world.run(&["reset", "-q", "--hard"]);
        // Un diario nuevo por secuencia.
        let desk = Desk::new(&world);
        for number in 0..=random.below(4) {
            let action = random_action(&world, &mut random, sequence * 10 + number);
            desk.act(&action);
            if desk.state().repo.operation.is_some() {
                desk.done(&GitAction::AbortOperation);
            }
        }
        // Trabajo sin guardar, seguido y sin seguir.
        world.write("a.txt", format!("unsaved {sequence}\n"));
        world.write("loose.txt", format!("loose {sequence}\n"));
        let before = desk.snapshot();
        let mut undone = 0;
        while let Some(undo) = desk.undo() {
            if desk.act(&undo).is_some() {
                break;
            }
            undone += 1;
            assert_eq!(world.read("loose.txt"), format!("loose {sequence}\n"));
            assert_eq!(world.read("a.txt"), format!("unsaved {sequence}\n"));
        }
        for _ in 0..undone {
            let redo = desk.redo().expect("lo deshecho se puede rehacer");
            assert_eq!(desk.act(&redo), None, "{sequence}");
        }
        assert_eq!(desk.snapshot(), before, "{sequence}");
        undone_in_total += undone;
        fs::remove_file(world.repo.join("loose.txt")).unwrap();
    }
    assert!(undone_in_total > 100, "{undone_in_total}");
}
