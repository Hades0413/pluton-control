//! La lista, los ids y el turno, con un git falso.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;

use pluton_domain::git::extra::{CommitHelp, ImagePair, ImageSource, PullPreview};
use pluton_domain::git::lockfiles::Declared;
use pluton_domain::git::review::{
    Advisory, AffectedRange, Package, PackageEcosystem, Review, ReviewScope,
};
use pluton_domain::git::{
    Area, Blame, CloneOutcome, CodeSearch, Compare, ConflictFile, FileDiff, Found, GitAction,
    GitProblem, GitResult, History, LocalCommitDetail, LostCommits, MergePreview, Outcome,
    RebasePlan, RepoState, RepoSummary, Rewind, StoredRepo,
};

use super::{CheckDependencies, LocalGit, LocalGitError};
use crate::error::AppError;
use crate::ports::{
    Advisories, AdvisorySource, DataError, FetchError, GitWorkspace, LocalRepoStore,
};

#[derive(Default)]
struct Fake {
    /// Lo que se le ha pedido.
    acted: Mutex<usize>,
    looked: Mutex<usize>,
    cloned: Mutex<Vec<(String, PathBuf)>>,
    /// Si está, `act` espera a que la prueba diga.
    gate: Option<Mutex<(mpsc::Sender<()>, mpsc::Receiver<()>)>>,
}

impl GitWorkspace for Fake {
    fn version(&self) -> Option<String> {
        Some("2.0.0".to_owned())
    }
    fn summary(&self, _repo: &Path) -> RepoSummary {
        *self.looked.lock().unwrap() += 1;
        RepoSummary::default()
    }
    fn state(&self, _repo: &Path) -> GitResult<RepoState> {
        Ok(RepoState::default())
    }
    fn history(&self, _: &Path, _: u32, _: Option<&str>, _: bool) -> GitResult<History> {
        Ok(History {
            commits: Vec::new(),
            truncated: false,
        })
    }
    fn commit(&self, _: &Path, _: &str) -> GitResult<LocalCommitDetail> {
        Err(GitProblem::Changed.into())
    }
    fn diff(&self, _: &Path, _: Area, _: &str, _: bool) -> GitResult<FileDiff> {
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
    fn commit_help(&self, _: &Path) -> GitResult<CommitHelp> {
        Ok(CommitHelp::default())
    }
    fn pull_preview(&self, _: &Path, _: &str) -> GitResult<PullPreview> {
        Err(GitProblem::Changed.into())
    }
    fn images(&self, _: &Path, _: &ImageSource, _: &str, _: Option<&str>) -> GitResult<ImagePair> {
        Err(GitProblem::Changed.into())
    }
    fn init(&self, target: &Path, _: &AtomicBool) -> GitResult<()> {
        self.cloned
            .lock()
            .unwrap()
            .push(("init".to_owned(), target.to_owned()));
        Ok(())
    }
    fn compare(&self, _: &Path, _: &str, _: Option<&str>, _: bool) -> GitResult<Compare> {
        Err(GitProblem::Changed.into())
    }
    fn lost_commits(&self, _: &Path) -> GitResult<LostCommits> {
        Err(GitProblem::Changed.into())
    }
    fn search_code(&self, _: &Path, _: &str) -> GitResult<CodeSearch> {
        Ok(CodeSearch {
            shas: Vec::new(),
            searched: 1,
            complete: true,
        })
    }
    fn save_patch(&self, _: &Path, _: &str, _: &Path) -> GitResult<String> {
        Ok("a.patch".to_owned())
    }
    fn apply_patch(&self, _: &Path, _: &Path, _: &AtomicBool) -> GitResult<()> {
        Ok(())
    }
    fn add_worktree(&self, _: &Path, _: &str, _: &Path, _: &AtomicBool) -> GitResult<()> {
        Ok(())
    }
    fn worktree_folder(&self, _: &Path, _: &str) -> GitResult<PathBuf> {
        Err(GitProblem::Changed.into())
    }
    fn review(&self, _: &Path, _: ReviewScope) -> GitResult<Review> {
        Err(GitProblem::Changed.into())
    }
    fn packages(&self, _: &Path) -> GitResult<Declared> {
        let package = Package {
            ecosystem: PackageEcosystem::Npm,
            name: "example".to_owned(),
            version: "1.0.0".to_owned(),
        };
        Ok(Declared {
            packages: [(package, ["package-lock.json".to_owned()].into())].into(),
            skipped: 2,
            complete: true,
        })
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
                    group: None,
                });
            }
        }
        Ok(())
    }
    fn remove_local_repo(&self, id: &str) -> Result<(), DataError> {
        self.0.lock().unwrap().retain(|repo| repo.id != id);
        Ok(())
    }
    fn group_local_repos(&self, ids: &[String], group: Option<&str>) -> Result<(), DataError> {
        for repo in self.0.lock().unwrap().iter_mut() {
            if ids.contains(&repo.id) {
                repo.group = group.map(str::to_owned);
            }
        }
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
    assert_eq!(
        git.diff("r1", Area::Staged, "../x", true).map(drop),
        invalid
    );
    assert_eq!(git.blame("r1", "/etc/passwd").map(drop), invalid);
    assert_eq!(git.history("r1", 1, Some("a\0"), false).map(drop), invalid);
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

struct Source(Result<Advisories, FetchError>, Mutex<usize>);

impl AdvisorySource for Source {
    fn advisories(
        &self,
        _: &[Package],
    ) -> impl Future<Output = Result<Advisories, FetchError>> + Send {
        *self.1.lock().unwrap() += 1;
        std::future::ready(self.0.clone())
    }
}

fn run<T>(future: impl Future<Output = T>) -> T {
    let runtime = tokio::runtime::Builder::new_current_thread().build();
    runtime.unwrap().block_on(future)
}

fn declared() -> Declared {
    Fake::default().packages(Path::new("/x")).unwrap()
}

#[test]
fn dependencies_are_matched_by_version_and_incomplete_is_said() {
    let advisory = |ghsa: &str, range: &str| Advisory {
        ghsa: ghsa.to_owned(),
        cve: None,
        severity: None,
        summary: String::new(),
        url: String::new(),
        malware: false,
        affected: vec![AffectedRange {
            ecosystem: PackageEcosystem::Npm,
            name: "example".to_owned(),
            range: range.to_owned(),
            fixed: Some("2.0.0".to_owned()),
        }],
    };
    let check = |list: Vec<Advisory>, complete: bool| {
        let source = Source(
            Ok(Advisories {
                list,
                asked: 1,
                complete,
            }),
            Mutex::new(0),
        );
        run(CheckDependencies { source: &source }.execute(declared())).unwrap()
    };

    let report = check(
        vec![advisory("GHSA-a", "< 2.0.0"), advisory("GHSA-b", "< 1.0.0")],
        true,
    );
    assert_eq!(
        (report.packages, report.skipped, report.complete),
        (1, 2, true)
    );
    assert_eq!(report.vulnerabilities.len(), 1);
    assert_eq!(report.vulnerabilities[0].paths, ["package-lock.json"]);
    assert!(!check(Vec::new(), false).complete);
    assert!(!check(vec![advisory("GHSA-c", "~> 1")], true).complete);
}

#[test]
fn without_public_packages_nothing_is_asked_and_errors_pass_through() {
    let error = FetchError::Unavailable;
    let source = Source(Err(error), Mutex::new(0));
    let check = CheckDependencies { source: &source };
    let empty = Declared {
        complete: true,
        ..Declared::default()
    };

    assert!(run(check.execute(empty)).unwrap().complete);
    assert_eq!(*source.1.lock().unwrap(), 0);
    assert_eq!(run(check.execute(declared())), Err(AppError::Source(error)));
}

#[test]
fn repositories_are_put_in_a_group_and_taken_out_of_it() {
    let git = git(Fake::default());
    let found = git.find(Some(Path::new("/home/someone/a"))).unwrap();
    let ids: Vec<String> = found.repos.iter().map(|repo| repo.id.clone()).collect();
    let id = git.add(&ids).unwrap().repos[0].id.clone();
    let ids = [id];
    let group = |name: Option<&str>| {
        git.group(&ids, name)
            .map(|list| list.repos[0].group.clone())
    };

    assert_eq!(group(Some("  Aurora ")), Ok(Some("Aurora".to_owned())));
    assert_eq!(group(Some("")), Ok(Some(String::new())));
    assert_eq!(group(None), Ok(None));
    for bad in ["a\nb", &"x".repeat(41)] {
        assert_eq!(
            group(Some(bad)),
            Err(LocalGitError::Git(GitProblem::Invalid))
        );
    }
}

#[test]
fn a_new_repository_needs_a_plain_name_and_a_folder() {
    let git = git(Fake::default());
    let parent = Path::new("/home/someone");
    assert_eq!(git.create("app", None), CloneOutcome::NoFolder);
    for bad in ["", "..", ".git", "a/b", "../x", "-x", "a\nb", "a b/"] {
        assert!(
            matches!(
                git.create(bad, Some(parent)),
                CloneOutcome::Failed {
                    problem: GitProblem::Invalid,
                    ..
                }
            ),
            "{bad}"
        );
    }
    let CloneOutcome::Done(repo) = git.create(" mi-app ", Some(parent)) else {
        panic!("not created");
    };
    assert_eq!(repo.name, "mi-app");
}

/// Cambiar la lista no cambia los repositorios: solo se mira el que no se conocía.
#[test]
fn grouping_and_removing_look_at_no_repository_again() {
    let git = git(Fake::default());
    let paths = ["/srv/a", "/srv/b", "/srv/c"].map(PathBuf::from);
    git.store.add_local_repos(&paths).unwrap();
    let looked = || *git.workspace.looked.lock().unwrap();

    git.list().unwrap();
    assert_eq!(looked(), 3);
    let grouped = git.group(&["r1".to_owned()], Some("Tienda")).unwrap();
    assert_eq!(grouped.repos[0].group.as_deref(), Some("Tienda"));
    assert_eq!(git.remove("r2").unwrap().repos.len(), 2);
    assert_eq!(looked(), 3);
    let found = git.find(Some(Path::new("/srv/new"))).unwrap();
    git.add(&[found.repos[0].id.clone()]).unwrap();
    assert_eq!(looked(), 4);
    // Pedirla sí mira todos.
    git.list().unwrap();
    assert_eq!(looked(), 7);
}

#[test]
fn code_and_patches_are_checked_before_reaching_git() {
    let git = git(Fake::default());
    git.store
        .add_local_repos(&[PathBuf::from("/srv/app")])
        .unwrap();
    let invalid = || LocalGitError::Git(GitProblem::Invalid);
    for bad in ["", "a", "  a ", "a\nb", &"x".repeat(201)] {
        assert_eq!(git.search_code("r1", bad), Err(invalid()), "{bad:?}");
    }
    assert!(git.search_code("r1", "total(").is_ok());
    assert_eq!(git.save_patch("r1", "HEAD", None), Err(invalid()));
    // Cerrar el selector no es un fallo.
    assert_eq!(git.save_patch("r1", &"a".repeat(40), None), Ok(None));
}
