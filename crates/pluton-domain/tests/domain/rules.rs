//! CI, PR en verde y despliegues.

use std::collections::HashMap;
use std::time::Duration;

use crate::fixtures::{deployment, pull_request, repo, run};
use pluton_domain::ci::{
    Conclusion, Job, LONG_RUN_WARNING, Run, RunStatus, RunnerOrigin, Step, broken_since,
    default_branch_status, estimate_duration, estimate_durations,
};
use pluton_domain::deployment::{DeploymentState, failed_deployments, latest_by_environment};
use pluton_domain::id::{JobId, RepoId, RunId};
use pluton_domain::pull_request::{CommitCi, commit_ci};
use pluton_domain::repo::CiStatus;
use pluton_domain::time::Timestamp;

fn lasting(id: u64, secs: i64) -> Run {
    let mut run = run(id, 1, Conclusion::Success);
    run.ended_at = run.started_at.map(|start| Timestamp(start.0 + secs));
    run
}

fn estimate(history: &[Run]) -> Option<u64> {
    estimate_duration(history, RepoId(1), "build").map(|d| d.as_secs())
}

#[test]
fn estimates_with_the_median() {
    assert_eq!(estimate(&[]), None);
    assert_eq!(
        estimate(&[lasting(1, 10), lasting(2, 90), lasting(3, 20)]),
        Some(20)
    );
    assert_eq!(estimate(&[lasting(1, 10), lasting(2, 20)]), Some(15));
}

#[test]
fn estimates_from_the_last_ten_successful_runs_only() {
    let mut history: Vec<Run> = (3..=12).map(|id| lasting(id, 100)).collect();
    history.extend([lasting(1, 1), lasting(2, 1)]);
    let mut failed = lasting(20, 5000);
    failed.status = RunStatus::Completed(Conclusion::Failure);
    let mut other_workflow = lasting(21, 5000);
    other_workflow.workflow = "release".to_owned();
    let mut other_repo = lasting(22, 5000);
    other_repo.repo_id = RepoId(2);
    let mut unfinished = lasting(23, 5000);
    unfinished.ended_at = None;
    history.extend([failed, other_workflow, other_repo, unfinished]);

    assert_eq!(estimate(&history), Some(100));
}

/// La definición, sin atajos: ordenar todo, quedarse con las 10 más recientes y sacar su mediana.
fn reference(history: &[Run], repo: RepoId, workflow: &str) -> Option<Duration> {
    let mut samples: Vec<(Timestamp, Duration)> = history
        .iter()
        .filter(|run| run.repo_id == repo && run.workflow == workflow)
        .filter(|run| run.status == RunStatus::Completed(Conclusion::Success))
        .filter_map(|run| Some((run.started_at?, run.reliable_end()?.since(run.started_at?))))
        .collect();
    samples.sort_unstable_by(|a, b| b.cmp(a));
    samples.truncate(10);
    let mut durations: Vec<Duration> = samples.into_iter().map(|(_, d)| d).collect();
    durations.sort_unstable();
    let middle = durations.len() / 2;
    let upper = *durations.get(middle)?;
    if durations.len() % 2 == 1 {
        Some(upper)
    } else {
        Some((durations[middle - 1] + upper) / 2)
    }
}

#[test]
fn estimating_all_flows_at_once_gives_the_same_as_the_definition() {
    // Desordenadas, con instantes repetidos, sin fechas y de varios flujos y repositorios.
    let mut seed = 7_u64;
    let mut next = move |bound: u64| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        (seed >> 33) % bound
    };
    let history: Vec<Run> = (1..=600)
        .map(|id| {
            let mut run = run(id, 1 + next(3), Conclusion::Success);
            run.workflow = format!("flow-{}", next(4));
            let start = next(40).cast_signed();
            run.started_at = (next(20) != 0).then_some(Timestamp(start));
            run.ended_at = Some(Timestamp(start + next(1000).cast_signed()));
            if next(5) == 0 {
                run.status = RunStatus::Completed(Conclusion::Failure);
            }
            run
        })
        .collect();

    let all: HashMap<_, _> = estimate_durations(&history);

    assert_eq!(all.len(), 12);
    for repo in 1..=3 {
        for flow in 0..4 {
            let (repo, flow) = (RepoId(repo), format!("flow-{flow}"));
            let expected = reference(&history, repo, &flow);
            assert_eq!(all.get(&(repo, flow.as_str())).copied(), expected);
            assert_eq!(estimate_duration(&history, repo, &flow), expected);
        }
    }
}

#[test]
fn shows_the_latest_deployment_of_each_environment() {
    let mut staging = deployment(3, 1, DeploymentState::Failure);
    staging.environment = "staging".to_owned();
    let history = [
        deployment(2, 1, DeploymentState::InProgress),
        staging,
        deployment(1, 1, DeploymentState::Success),
    ];

    let latest: Vec<u64> = latest_by_environment(&history)
        .iter()
        .map(|deployment| deployment.id.0)
        .collect();

    assert_eq!(latest, [2, 3]);
}

#[test]
fn warns_about_runs_longer_than_twenty_minutes() {
    let mut running = run(1, 1, Conclusion::Success);
    running.status = RunStatus::InProgress;
    running.started_at = Some(Timestamp(0));
    let limit = i64::try_from(LONG_RUN_WARNING.as_secs()).unwrap();

    assert!(!running.is_running_long(Timestamp(limit)));
    assert!(running.is_running_long(Timestamp(limit + 1)));

    running.started_at = None;
    assert_eq!(running.elapsed(Timestamp(limit)), None);
    assert!(!running.is_running_long(Timestamp(limit)));
}

#[test]
fn elapsed_stops_when_the_run_ends() {
    let mut done = lasting(1, 30);

    assert_eq!(
        done.elapsed(Timestamp(999_999)),
        Some(Duration::from_secs(30))
    );
    assert!(!done.is_running_long(Timestamp(999_999)));
    done.ended_at = None;
    assert_eq!(done.elapsed(Timestamp(999_999)), None);
}

#[test]
fn finds_the_current_step() {
    let step = |number, status| Step {
        number,
        name: format!("step {number}"),
        status,
        started_at: None,
        ended_at: None,
    };
    let mut job = Job {
        id: JobId(1),
        run_id: RunId(1),
        name: "test".to_owned(),
        origin: RunnerOrigin::SelfHosted,
        runner: None,
        status: RunStatus::InProgress,
        started_at: None,
        ended_at: None,
        steps: vec![
            step(1, RunStatus::Completed(Conclusion::Success)),
            step(2, RunStatus::InProgress),
        ],
    };

    assert_eq!(job.current_step().map(|s| s.number), Some(2));
    job.steps.pop();
    assert_eq!(job.current_step(), None);
}

#[test]
fn default_branch_status_uses_the_latest_decisive_run_of_each_workflow() {
    let repo = repo(1, "sample");
    let status = |runs: &[Run]| default_branch_status(&repo, runs);
    let ok = run(2, 1, Conclusion::Success);
    let old_failure = run(1, 1, Conclusion::Failure);

    assert_eq!(status(&[]), CiStatus::NoRuns);
    assert_eq!(
        status(&[ok.clone(), old_failure.clone()]),
        CiStatus::Passing
    );
    assert_eq!(
        status(&[old_failure.clone(), ok.clone()]),
        CiStatus::Passing
    );

    // Una ejecución cancelada o en marcha no tapa un fallo anterior.
    let cancelled = run(3, 1, Conclusion::Cancelled);
    let mut running = run(4, 1, Conclusion::Success);
    running.status = RunStatus::InProgress;
    assert_eq!(status(&[old_failure, cancelled, running]), CiStatus::Broken);

    let mut other_workflow = run(1, 1, Conclusion::StartupFailure);
    other_workflow.workflow = "release".to_owned();
    assert_eq!(status(&[ok, other_workflow]), CiStatus::Broken);
}

#[test]
fn default_branch_status_ignores_other_branches_repos_and_pull_requests() {
    let repo = repo(1, "sample");
    let mut branch = run(1, 1, Conclusion::Failure);
    branch.branch = "feature/sample".to_owned();
    let mut fork = run(2, 1, Conclusion::Failure);
    fork.event = "pull_request".to_owned();
    let other = run(3, 2, Conclusion::Failure);

    assert_eq!(
        default_branch_status(&repo, &[branch, fork, other]),
        CiStatus::NoRuns
    );
}

#[test]
fn a_failed_dependabot_update_does_not_break_the_main_branch() {
    let repo = repo(1, "sample");
    let mut update = run(2, 1, Conclusion::Failure);
    update.event = "dynamic".to_owned();
    update.actor = "dependabot[bot]".to_owned();
    // Un `push` suyo (al fusionar) o un flujo dinámico de otro (GitHub Pages) sí cuentan.
    let mut push = update.clone();
    push.event = "push".to_owned();
    let mut pages = update.clone();
    pages.actor = "someone".to_owned();

    assert_eq!(default_branch_status(&repo, [&update]), CiStatus::NoRuns);
    assert_eq!(default_branch_status(&repo, [&push]), CiStatus::Broken);
    assert_eq!(default_branch_status(&repo, [&pages]), CiStatus::Broken);
}

#[test]
fn a_pull_request_is_green_only_if_every_run_of_its_head_succeeded() {
    let mut pr = pull_request(1, 1, "abc");
    let ok = run(1, 1, Conclusion::Success);

    assert!(pr.is_green([&ok]));
    assert!(!pr.is_green([]));

    for conclusion in [
        Conclusion::Failure,
        Conclusion::Skipped,
        Conclusion::Cancelled,
    ] {
        assert!(
            !pr.is_green([&ok, &run(2, 1, conclusion)]),
            "{conclusion:?}"
        );
    }
    let mut pending = run(2, 1, Conclusion::Success);
    pending.status = RunStatus::Queued;
    assert!(!pr.is_green([&ok, &pending]));

    let mut old_commit = run(3, 1, Conclusion::Failure);
    old_commit.sha = "old".to_owned();
    assert!(pr.is_green([&ok, &old_commit, &run(4, 2, Conclusion::Failure)]));

    pr.draft = true;
    assert!(!pr.is_green([&ok]));
}

#[test]
fn a_deployment_fails_only_if_the_latest_result_of_its_environment_failed() {
    use DeploymentState::{Error, Failure, InProgress, Inactive, Success};

    let failed = |states: &[DeploymentState]| {
        let deployments: Vec<_> = states
            .iter()
            .zip(1..)
            .map(|(&state, id)| deployment(id, 1, state))
            .collect();
        failed_deployments(&deployments).len()
    };
    assert_eq!(failed(&[Failure, Success]), 0);
    assert_eq!(failed(&[Success, Failure]), 1);
    assert_eq!(failed(&[Error, InProgress]), 1);
    assert_eq!(failed(&[Failure, Inactive]), 0);
    assert_eq!(failed(&[Inactive, Failure]), 1);

    let mut staging = deployment(2, 1, Success);
    staging.environment = "staging".to_owned();
    let both = [staging, deployment(1, 1, Failure)];
    assert_eq!(failed_deployments(&both).len(), 1);
}

#[test]
fn a_broken_branch_is_dated_by_the_first_failure_of_the_streak_only_if_known() {
    let repo = repo(1, "sample");
    let started = |id: i64| Some(Timestamp(id * 1000));
    let streak = [
        run(1, 1, Conclusion::Success),
        run(2, 1, Conclusion::Failure),
        run(3, 1, Conclusion::Cancelled),
        run(4, 1, Conclusion::Failure),
    ];

    assert_eq!(broken_since(&repo, &streak, "build"), started(2));
    // Sin un éxito anterior en la caché no se sabe cuándo empezó.
    assert_eq!(broken_since(&repo, &streak[1..], "build"), None);
}

#[test]
fn the_ci_of_a_commit_lets_a_failure_win_over_what_is_still_running() {
    let ci = |runs: &[Run]| commit_ci(RepoId(1), "abc", runs);
    let ok = run(1, 1, Conclusion::Success);
    let skipped = run(2, 1, Conclusion::Skipped);
    let failed = run(3, 1, Conclusion::Failure);
    let running = Run {
        status: RunStatus::InProgress,
        ..run(4, 1, Conclusion::Success)
    };

    assert_eq!(ci(&[]), CommitCi::NoRuns);
    assert_eq!(ci(std::slice::from_ref(&ok)), CommitCi::Passing);
    assert_eq!(ci(&[ok.clone(), skipped.clone()]), CommitCi::Inconclusive);
    assert_eq!(ci(&[skipped, running.clone()]), CommitCi::Running);
    assert_eq!(ci(&[running, failed, ok]), CommitCi::Failing);
}
