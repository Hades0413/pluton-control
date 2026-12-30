//! Lo que se pide al mirar una ejecución y el grafo de ramas.

use pluton_application::ports::FetchError;
use pluton_application::{
    AppError, GetBranchGraph, GetCommit, GetRepoOverview, GetRunHistory, GetRunInsight,
    GetWorkflowFile, ListPullRequests,
};
use pluton_domain::ci::{Conclusion, Job, RunStatus};
use pluton_domain::commit::CommitDetail;
use pluton_domain::detail::CodeLine;
use pluton_domain::graph::{BranchHead, BranchList, Commit};
use pluton_domain::id::{JobId, PullRequestId, RepoId, RunId};
use pluton_domain::insight::{
    Annotation, AnnotationLevel, Diagnosis, OutlineJob, RunInfo, RunInsight, WorkflowRead,
    WorkflowSource,
};
use pluton_domain::labels::Scope;
use pluton_domain::link::GitHubUrl;
use pluton_domain::profile::RepoProfile;
use pluton_domain::pull_request::{CommitCi, PullRequest};
use pluton_domain::time::Timestamp;

use crate::fakes::{FakeConfig, FakeData, FakeGitHub, FakeSecrets, World, block_on, job, run};

const MAIN: &str = ".github/workflows/ci.yml";
const CALLED: &str = ".github/workflows/called.yml";

macro_rules! use_case {
    ($name:ident, $world:expr) => {
        $name {
            github: &$world.github,
            secrets: &$world.secrets,
            data: &$world.data,
            config: &$world.config,
        }
    };
}

fn file(world: &World) -> GetWorkflowFile<'_, FakeGitHub, FakeSecrets, FakeData, FakeConfig> {
    use_case!(GetWorkflowFile, world)
}

fn detail(world: &World) -> pluton_application::RunDetail {
    let Ok(detail) = world.detail(10, 1) else {
        panic!("the run is not cached");
    };
    detail
}

fn info() -> RunInfo {
    RunInfo {
        title: "Example change".to_owned(),
        number: 4,
        attempt: 2,
        workflow_path: Some(MAIN.to_owned()),
        workflow_id: 9,
        branch: "feature/a".to_owned(),
        sha: "a".repeat(40),
        commit_message: Some("Example change (#7)".to_owned()),
        author: None,
        pull_request: None,
    }
}

fn job_of(id: u64, name: &str, conclusion: Conclusion) -> Job {
    Job {
        name: name.to_owned(),
        status: RunStatus::Completed(conclusion),
        started_at: Some(Timestamp(1100)),
        ended_at: Some(Timestamp(1100 + i64::try_from(id).unwrap_or_default())),
        ..job(id, 1)
    }
}

fn understood(jobs: &[(&str, &[&str], Option<&str>)]) -> WorkflowSource {
    WorkflowSource {
        read: WorkflowRead::Understood(
            jobs.iter()
                .map(|(id, needs, uses)| OutlineJob {
                    id: (*id).to_owned(),
                    name: None,
                    needs: needs.iter().map(|need| (*need).to_owned()).collect(),
                    uses: uses.map(str::to_owned),
                })
                .collect(),
        ),
        content: Ok(vec![CodeLine {
            number: 1,
            text: "jobs:".to_owned(),
            flagged: false,
        }]),
    }
}

/// Una ejecución fallida ya en caché, con lo que contestaría GitHub.
fn world(jobs: Vec<Job>) -> World {
    let world = World::synced();
    world.remote().runs = vec![run(1, 10, RunStatus::Completed(Conclusion::Failure))];
    world.advance(3600);
    assert!(world.sync().is_ok());
    {
        let mut remote = world.remote();
        remote.jobs = jobs;
        remote.info = Some(info());
        remote.workflows.insert(
            MAIN.to_owned(),
            understood(&[
                ("build", &[], None),
                ("test", &["build"], None),
                ("call", &["test"], Some("./.github/workflows/called.yml")),
            ]),
        );
        remote
            .workflows
            .insert(CALLED.to_owned(), understood(&[("inner", &[], None)]));
        remote.calls.clear();
    }
    world
}

fn insight(world: &World) -> RunInsight {
    let detail = detail(world);
    world.remote().calls.clear();
    block_on(use_case!(GetRunInsight, world).execute(&world.ctx, &detail))
}

fn warning(job: u64, message: &str, path: &str) -> Annotation {
    Annotation {
        job: JobId(job),
        level: AnnotationLevel::Failure,
        path: Some(path.to_owned()),
        line: Some(1),
        message: message.to_owned(),
    }
}

#[test]
fn jobs_are_linked_and_noise_gives_way_to_better_annotations() {
    let world = world(vec![
        job_of(2, "build", Conclusion::Success),
        job_of(3, "test (a, 1)", Conclusion::Failure),
        job_of(4, "test (b, 2)", Conclusion::Success),
        job_of(5, "call / inner", Conclusion::Success),
    ]);
    world.remote().annotations = vec![
        warning(3, "Process completed with exit code 101.", ".github"),
        warning(3, "assertion failed", "src/lib.rs"),
    ];

    let insight = insight(&world);

    let needs = insight.needs.unwrap();
    assert_eq!(needs[&JobId(2)], []);
    assert_eq!(needs[&JobId(3)], [JobId(2)]);
    assert_eq!(needs[&JobId(4)], [JobId(2)]);
    assert_eq!(needs[&JobId(5)], [JobId(3), JobId(4)]);
    assert_eq!(
        insight.annotations,
        [warning(3, "assertion failed", "src/lib.rs")]
    );
    assert!(insight.annotations_available && insight.diagnosis.is_none());
    // El PR sale del mensaje cuando GitHub no lo dice.
    assert_eq!(insight.info.unwrap().pull_request, Some(7));
    assert_eq!(
        world.remote().calls,
        [
            "annotations:alpha#3".to_owned(),
            "run_info:alpha#1".to_owned(),
            format!("workflow:{MAIN}@{}", "a".repeat(40)),
        ]
    );
}

#[test]
fn a_job_that_cannot_be_matched_leaves_the_graph_out_and_the_end_comes_from_the_jobs() {
    let world = world(vec![job_of(2, "unknown", Conclusion::Success)]);

    let detail = world.detail(10, 1).unwrap();
    assert_eq!(detail.run.ended_at, Some(Timestamp(1102)));
    assert_eq!(insight(&world).needs, None);
}

#[test]
fn only_five_failed_jobs_are_asked_and_no_permission_is_not_a_failure() {
    let world = world(
        (1..=7)
            .map(|id| job_of(id, "build", Conclusion::Failure))
            .collect(),
    );
    insight(&world);
    let asked = |world: &World| {
        let calls = world.remote().calls.clone();
        calls
            .iter()
            .filter(|c| c.starts_with("annotations:"))
            .count()
    };
    assert_eq!(asked(&world), 5);

    world.remote().annotations_error = Some(FetchError::NoPermission);
    let refused = insight(&world);

    assert!(!refused.annotations_available && refused.info.is_some());
    assert_eq!(asked(&world), 1);
}

#[test]
fn a_run_without_jobs_is_diagnosed_from_its_files() {
    let world = world(Vec::new());
    assert_eq!(
        insight(&world).diagnosis,
        Some(Diagnosis::NeverStarted {
            path: MAIN.to_owned()
        })
    );

    // El flujo que llama está mal escrito.
    world.remote().workflows.insert(
        CALLED.to_owned(),
        WorkflowSource {
            read: WorkflowRead::Invalid {
                line: Some(3),
                message: "bad".to_owned(),
            },
            content: Ok(Vec::new()),
        },
    );
    assert_eq!(
        insight(&world).diagnosis,
        Some(Diagnosis::InvalidWorkflow {
            path: CALLED.to_owned(),
            line: Some(3),
            message: "bad".to_owned()
        })
    );

    // Sin el archivo no se afirma nada.
    world.remote().workflows.clear();
    assert_eq!(insight(&world).diagnosis, None);
}

#[test]
fn without_fresh_jobs_nothing_else_is_asked() {
    let world = world(Vec::new());
    world.remote().jobs_error = Some(FetchError::NoPermission);

    let insight = insight(&world);

    assert_eq!(insight, RunInsight::default());
    assert_eq!(world.remote().calls, [] as [String; 0]);
}

#[test]
fn the_workflow_file_only_serves_its_own_paths() {
    let world = world(Vec::new());
    let get = |path| block_on(file(&world).execute(&world.ctx, RepoId(10), RunId(1), path));

    let (_, main) = get(None).unwrap();
    assert_eq!((main.path.as_str(), main.paths.len()), (MAIN, 2));
    assert_eq!(get(Some(CALLED)).unwrap().1.path, CALLED);
    for path in ["README.md", ".github/workflows/other.yml", "../secret"] {
        assert_eq!(get(Some(path)).unwrap_err(), AppError::NotFound, "{path}");
    }
}

#[test]
fn nothing_is_asked_about_hidden_or_excluded_repositories() {
    let world = world(Vec::new());
    let detail = world.detail(10, 1).unwrap();
    world.hide("example-user");
    world
        .rules()
        .excluded
        .push(Scope::Owner("example-org".to_owned()));
    world.remote().calls.clear();

    for repo in [RepoId(10), RepoId(20)] {
        let graph = block_on(use_case!(GetBranchGraph, world).execute(&world.ctx, repo));
        let history = block_on(use_case!(GetRunHistory, world).execute(&world.ctx, repo, RunId(1)));
        let code = block_on(file(&world).execute(&world.ctx, repo, RunId(1), None));

        assert_eq!(graph.unwrap_err(), AppError::NotFound);
        assert_eq!(history.unwrap_err(), AppError::NotFound);
        assert_eq!(code.unwrap_err(), AppError::NotFound);
    }
    let hidden = block_on(use_case!(GetRunInsight, world).execute(&world.ctx, &detail));

    assert_eq!(hidden, RunInsight::default());
    assert_eq!(world.remote().calls, [] as [String; 0]);
}

#[test]
fn unreadable_labels_stop_everything() {
    let world = world(Vec::new());
    *world.config.broken.lock().unwrap() = true;

    let graph = block_on(use_case!(GetBranchGraph, world).execute(&world.ctx, RepoId(10)));

    assert!(matches!(graph, Err(AppError::Config(_))), "{graph:?}");
    assert_eq!(world.remote().calls, [] as [String; 0]);
}

#[test]
fn the_history_asks_for_the_flow_and_branch_of_the_run() {
    let world = world(Vec::new());

    let (_, history) =
        block_on(use_case!(GetRunHistory, world).execute(&world.ctx, RepoId(10), RunId(1)))
            .unwrap();

    assert!(history.runs.is_empty() && history.streak.is_none());
    assert_eq!(
        world.remote().calls,
        ["run_info:alpha#1", "flow_runs:alpha#9@feature/a"]
    );
    let missing =
        block_on(use_case!(GetRunHistory, world).execute(&world.ctx, RepoId(10), RunId(99)));
    assert_eq!(missing.unwrap_err(), AppError::NotFound);
}

fn commit(sha: &str, parents: &[&str], date: i64) -> Commit {
    Commit {
        sha: sha.to_owned(),
        parents: parents.iter().map(|p| (*p).to_owned()).collect(),
        message: sha.to_owned(),
        author: None,
        date: Some(Timestamp(date)),
    }
}

#[test]
fn the_graph_stays_within_its_requests_and_skips_gone_branches() {
    let world = world(Vec::new());
    {
        let mut remote = world.remote();
        remote.branches = BranchList {
            branches: (0..20)
                .map(|n| BranchHead {
                    name: format!("feature/{n}"),
                    sha: format!("sha{n}"),
                    protected: None,
                })
                .collect(),
            more: false,
        };
        // La principal no está en la lista: se pide por su nombre.
        remote
            .commits
            .insert("main".to_owned(), vec![commit("m", &[], 10)]);
        remote.commits.insert(
            "sha0".to_owned(),
            vec![commit("sha0", &["m"], 20), commit("m", &[], 10)],
        );
    }

    let (_, graph) =
        block_on(use_case!(GetBranchGraph, world).execute(&world.ctx, RepoId(10))).unwrap();

    assert_eq!(world.remote().calls.len(), 11);
    let names: Vec<&str> = graph.branches.iter().map(|b| b.name.as_str()).collect();
    assert_eq!(names, ["main", "feature/0"]);
    assert_eq!(graph.branches[0].sha, "m");
    assert_eq!(
        (graph.branches[1].ahead, graph.branches[1].behind),
        (Some(1), Some(0))
    );
    assert!(graph.more_branches && !graph.truncated);
}

#[test]
fn an_empty_repository_has_an_empty_graph() {
    let world = world(Vec::new());

    let (_, graph) =
        block_on(use_case!(GetBranchGraph, world).execute(&world.ctx, RepoId(10))).unwrap();

    assert!(graph.branches.is_empty() && graph.commits.is_empty() && !graph.more_branches);
    assert_eq!(world.remote().calls, ["branches:alpha", "tags:alpha"]);
}

fn detail_of(sha: &str) -> CommitDetail {
    CommitDetail {
        sha: sha.to_owned(),
        title: "Example change".to_owned(),
        body: String::new(),
        body_truncated: false,
        author: None,
        committed_at: None,
        additions: 0,
        deletions: 0,
        files: Vec::new(),
        more_files: false,
        verified: None,
        parents: Vec::new(),
    }
}

#[test]
fn a_commit_needs_a_whole_identifier_and_a_visible_repository() {
    let world = world(Vec::new());
    let sha = "a".repeat(40);
    world.remote().commit_detail = Some(detail_of(&sha));
    let get =
        |sha: &str| block_on(use_case!(GetCommit, world).execute(&world.ctx, RepoId(10), sha));

    for bad in [
        "",
        "main",
        "abc123",
        "../../user",
        &"g".repeat(40),
        &"a".repeat(41),
    ] {
        assert_eq!(get(bad).unwrap_err(), AppError::NotFound, "{bad}");
    }
    assert_eq!(world.remote().calls, [] as [String; 0]);
    assert_eq!(get(&sha).unwrap().1.sha, sha);

    world.remote().commit_detail = None;
    assert_eq!(get(&sha).unwrap_err(), AppError::NotFound);
    world.hide("example-user");
    world.remote().calls.clear();
    assert_eq!(get(&sha).unwrap_err(), AppError::NotFound);
    assert_eq!(world.remote().calls, [] as [String; 0]);
}

#[test]
fn the_overview_is_only_asked_for_visible_repositories() {
    let world = world(Vec::new());
    world.remote().profile = Some(RepoProfile::default());
    let get = || block_on(use_case!(GetRepoOverview, world).execute(&world.ctx, RepoId(10)));

    assert_eq!(get().unwrap().1, RepoProfile::default());
    world
        .rules()
        .excluded
        .push(Scope::Owner("example-user".to_owned()));
    world.remote().calls.clear();
    assert_eq!(get().unwrap_err(), AppError::NotFound);
    assert_eq!(world.remote().calls, [] as [String; 0]);
}

#[test]
fn the_graph_carries_its_tags_and_comes_out_without_them_too() {
    let world = world(Vec::new());
    {
        let mut remote = world.remote();
        remote.branches = BranchList {
            branches: vec![BranchHead {
                name: "main".to_owned(),
                sha: "m".to_owned(),
                protected: None,
            }],
            more: false,
        };
        remote
            .commits
            .insert("m".to_owned(), vec![commit("m", &[], 10)]);
        remote.tags = vec![
            ("v1".to_owned(), "m".to_owned()),
            ("elsewhere".to_owned(), "z".to_owned()),
        ];
    }
    let tags = || {
        let found = block_on(use_case!(GetBranchGraph, world).execute(&world.ctx, RepoId(10)));
        found.unwrap().1.commits[0].tags.clone()
    };

    assert_eq!(tags(), ["v1"]);
    world.remote().tags_error = Some(FetchError::NoPermission);
    assert_eq!(tags(), [] as [String; 0]);
}

#[test]
fn open_pull_requests_come_from_the_cache_newest_first() {
    let world = World::new();
    world.add_owner(1, "example-user");
    world.add_owner(2, "example-org");
    let pull = |id: u64, repo: u64, number: u32, at: Option<i64>| PullRequest {
        id: PullRequestId(id),
        repo_id: RepoId(repo),
        number,
        title: "Example change".to_owned(),
        author: "someone".to_owned(),
        draft: false,
        branch: "feature/example".to_owned(),
        sha: "a1".to_owned(),
        url: GitHubUrl::token_settings(),
        created_at: at.map(Timestamp),
    };
    {
        let mut remote = world.remote();
        remote.repos = vec![
            crate::fakes::repo(10, 1, "example-user", "alpha"),
            crate::fakes::repo(20, 2, "example-org", "beta"),
        ];
        remote.pull_requests = vec![
            pull(1, 10, 1, None),
            pull(2, 10, 2, Some(100)),
            pull(3, 20, 3, Some(200)),
        ];
    }
    assert!(world.connect("example-user").is_ok());
    assert!(world.connect("example-org").is_ok());
    assert!(world.sync().is_ok());
    world.remote().calls.clear();
    let list = || {
        let use_case = ListPullRequests {
            data: &world.data,
            config: &world.config,
        };
        block_on(use_case.execute(&world.ctx)).unwrap()
    };
    let numbers = || {
        list()
            .iter()
            .map(|open| open.pull.number)
            .collect::<Vec<_>>()
    };

    assert_eq!(numbers(), [3, 2, 1]);
    assert_eq!(list()[0].ci, CommitCi::NoRuns);
    world.hide("example-org");
    assert_eq!(numbers(), [2, 1]);
    world
        .rules()
        .excluded
        .push(Scope::Owner("example-user".to_owned()));
    assert_eq!(numbers(), [] as [u32; 0]);
    assert_eq!(world.remote().calls, [] as [String; 0]);
}
