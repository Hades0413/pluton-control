//! La lista, los ids y el turno, con un git falso.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;

use pluton_domain::git::{
    Area, Blame, CloneOutcome, Compare, ConflictFile, FileDiff, Found, GitAction, GitProblem,
    GitResult, History, LocalCommitDetail, LostCommits, MergePreview, Outcome, RebasePlan,
    RepoState, RepoSummary, Rewind, StoredRepo,
};

use super::{LocalGit, LocalGitError};
use crate::ports::{DataError, GitWorkspace, LocalRepoStore};

#[derive(Default)]
struct Fake {
    /// Lo que se le ha pedido.
    acted: Mutex<usize>,
    cloned: Mutex<Vec<(String, PathBuf)>>,
    /// Si está, `act` espera a que la prueba diga.
    gate: Option<Mutex<(mpsc::Sender<()>, mpsc::Receiver<()>)>>,
}

impl GitWorkspace for Fake {
    fn version(&self) -> Option<String> {
        Some("2.0.0".to_owned())
    }
    fn summary(&self, _repo: &Path) -> RepoSummary {
        RepoSummary::default()
    }
    fn state(&self, _repo: &Path) -> GitResult<RepoState> {
        Ok(RepoState::default())
    }
    fn history(&self, _: &Path, _: u32, _: Option<&str>) -> GitResult<History> {
        Ok(History {
            commits: Vec::new(),
            truncated: false,
        })
    }
    fn commit(&self, _: &Path, _: &str) -> GitResult<LocalCommitDetail> {
        Err(GitProblem::Changed.into())
    }
    fn diff(&self, _: &Path, _: Area, _: &str) -> GitResult<FileDiff> {
        Err(GitProblem::Changed.into())
    }
    fn blame(&self, _: &Path, _: &str) -> GitResult<Blame> {
        Ok(Blame::default())
    }
    fn act(&self, _: &Path, _: &GitAction, cancel: &AtomicBool) -> GitResult<()> {
        *self.acted.lock().unwrap() += 1;
        if let Some(gate) = &self.gate {
            let gate = gate.lock().unwrap();
            gate.0.send(()).unwrap();
            gate.1.recv().unwrap();
        }
        if cancel.load(Ordering::Relaxed) {
            return Err(GitProblem::Cancelled.into());
        }
        Ok(())
    }
    fn clone_into(&self, url: &str, target: &Path, _: &AtomicBool) -> GitResult<()> {
        self.cloned
            .lock()
            .unwrap()
            .push((url.to_owned(), target.to_owned()));
        Ok(())
    }
    fn find(&self, folder: &Path) -> Found {
        Found {
            paths: vec![folder.join("app")],
            truncated: false,
        }
    }
    fn rebase_plan(&self, _: &Path, _: &str) -> GitResult<RebasePlan> {
        Err(GitProblem::Changed.into())
    }
    fn conflict(&self, _: &Path, _: &str) -> GitResult<ConflictFile> {
        Err(GitProblem::Changed.into())
    }
    fn preview_merge(&self, _: &Path, _: &str) -> GitResult<MergePreview> {
        Err(GitProblem::Changed.into())
    }
    fn compare(&self, _: &Path, _: &str, _: Option<&str>) -> GitResult<Compare> {
        Err(GitProblem::Changed.into())
    }
    fn lost_commits(&self, _: &Path) -> GitResult<LostCommits> {
        Err(GitProblem::Changed.into())
    }
    fn add_worktree(&self, _: &Path, _: &str, _: &Path, _: &AtomicBool) -> GitResult<()> {
        Ok(())
    }
    fn worktree_folder(&self, _: &Path, _: &str) -> GitResult<PathBuf> {
        Err(GitProblem::Changed.into())
    }
    fn rewind(&self, _: &Path, _: &Rewind, _: &AtomicBool) -> GitResult<()> {
        Ok(())
    }
}

#[derive(Default)]
struct Store(Mutex<Vec<StoredRepo>>);

impl LocalRepoStore for Store {
    fn local_repos(&self) -> Result<Vec<StoredRepo>, DataError> {
        Ok(self.0.lock().unwrap().clone())
    }
    fn add_local_repos(&self, paths: &[PathBuf]) -> Result<(), DataError> {
        for path in paths {
            let mut repos = self.0.lock().unwrap();
            if !repos.iter().any(|repo| &repo.path == path) {
                let id = format!("r{}", repos.len() + 1);
                repos.push(StoredRepo {
                    id,
                    path: path.clone(),
                });
            }
        }
        Ok(())
    }
    fn remove_local_repo(&self, id: &str) -> Result<(), DataError> {
        self.0.lock().unwrap().retain(|repo| repo.id != id);
        Ok(())
    }
}

fn git(fake: Fake) -> LocalGit<Fake, Store> {
    LocalGit::new(fake, Store::default(), Some(PathBuf::from("/home/someone")))
}

#[test]
fn only_what_the_last_search_found_can_be_added() {
    let git = git(Fake::default());
    let old = git.find(Some(Path::new("/home/someone/a"))).unwrap();
    let new = git.find(Some(Path::new("/home/someone/b"))).unwrap();

    assert_eq!(new.folder.as_deref(), Some("~/b"));
    for bad in [old.repos[0].id.clone(), "/etc".to_owned()] {
        assert_eq!(
            git.add(&[new.repos[0].id.clone(), bad]),
            Err(LocalGitError::NotFound)
        );
    }
    assert_eq!(git.list().unwrap().repos.len(), 0);
    let listed = git.add(&[new.repos[0].id.clone()]).unwrap();
    assert_eq!(listed.repos[0].folder, "~/b/app");
    assert!(git.find(Some(Path::new("/home/someone/b"))).unwrap().repos[0].added);
    assert_eq!(git.remove(&listed.repos[0].id).unwrap().repos.len(), 0);
    assert_eq!(git.find(None).unwrap().folder, None);
}

#[test]
fn an_unknown_id_or_an_invalid_input_never_reaches_git() {
    let git = git(Fake::default());
    git.store
        .add_local_repos(&[PathBuf::from("/srv/app")])
        .unwrap();

    assert_eq!(git.state("/srv/app"), Err(LocalGitError::NotFound));
    let invalid = Err(LocalGitError::Git(GitProblem::Invalid));
    assert_eq!(git.diff("r1", Area::Staged, "../x").map(drop), invalid);
    assert_eq!(git.blame("r1", "/etc/passwd").map(drop), invalid);
    assert_eq!(git.history("r1", 1, Some("a\0")).map(drop), invalid);
    assert_eq!(git.commit("r1", "HEAD").map(drop), invalid);
    for action in [
        GitAction::SwitchBranch {
            name: "--force".to_owned(),
        },
        GitAction::Stage {
            paths: vec!["../x".to_owned()],
        },
        GitAction::Revert {
            sha: "-n".to_owned(),
        },
        GitAction::TrackBranch {
            remote_branch: "origin/-x".to_owned(),
        },
    ] {
        let outcome = git.act("r1", &action).unwrap();
        assert!(matches!(
            outcome,
            Outcome::Failed {
                problem: GitProblem::Invalid,
                ..
            }
        ));
    }
    assert_eq!(*git.workspace.acted.lock().unwrap(), 0);
}

#[test]
fn one_action_at_a_time_and_it_can_be_cancelled() {
    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let git = git(Fake {
        gate: Some(Mutex::new((entered_tx, release_rx))),
        ..Fake::default()
    });
    git.store
        .add_local_repos(&[PathBuf::from("/srv/app")])
        .unwrap();

    std::thread::scope(|scope| {
        let first = scope.spawn(|| git.act("r1", &GitAction::StageAll).unwrap());
        entered_rx.recv().unwrap();
        let second = git.act("r1", &GitAction::StageAll).unwrap();
        assert!(matches!(
            second,
            Outcome::Failed {
                problem: GitProblem::Locked,
                ..
            }
        ));
        git.cancel("r1");
        release_tx.send(()).unwrap();
        assert!(matches!(
            first.join().unwrap(),
            Outcome::Failed {
                problem: GitProblem::Cancelled,
                ..
            }
        ));
    });
    assert_eq!(*git.workspace.acted.lock().unwrap(), 1);
}

#[test]
fn a_clone_needs_a_folder_and_plain_names() {
    let git = git(Fake::default());

    assert_eq!(
        git.clone_repo("1", "example-org", "app", true, None),
        CloneOutcome::NoFolder
    );
    let parent = Some(Path::new("/srv"));
    for name in ["..", ".", "a/b", "-x"] {
        assert!(matches!(
            git.clone_repo("1", "example-org", name, false, parent),
            CloneOutcome::Failed {
                problem: GitProblem::Invalid,
                ..
            }
        ));
    }
    assert!(matches!(
        git.clone_repo("1", "example-org", ".github", true, parent),
        CloneOutcome::Done(_)
    ));
    assert_eq!(
        git.workspace.cloned.lock().unwrap()[0],
        (
            "git@github.com:example-org/.github.git".to_owned(),
            PathBuf::from("/srv/.github")
        )
    );
}
