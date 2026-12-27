//! Detalle en vivo, con el reloj de Tokio en pausa: nada espera de verdad.

#![expect(
    clippy::unwrap_used,
    reason = "las ayudas de las pruebas fallan igual que las pruebas"
)]

use std::time::Duration;

use pluton_application::ports::{FetchError, RepoResource, SecretError};
use pluton_application::{AppError, LiveRun, LiveRuns, SchedulerStatus};
use pluton_domain::ci::{Conclusion, RunStatus};
use pluton_domain::id::{RepoId, RunId};
use pluton_domain::sync::SyncError;
use tokio::sync::watch;
use tokio::task::JoinHandle;

use crate::fakes::{World, job, run};
use crate::schedule::{Rig, settle, three_levels, wait};

const REPO: RepoId = RepoId(1);
const RUN: RunId = RunId(10);
const JOBS: &str = "jobs:running";

struct Live {
    rig: Rig,
    runs: LiveRuns,
    window: watch::Sender<bool>,
    task: JoinHandle<()>,
}

/// El planificador en marcha sobre el mundo de tres repositorios, con la ejecución 10 en marcha.
async fn start(world: World) -> Live {
    world.remote().jobs = vec![job(7, 10)];
    let rig = Rig::new(world);
    let scheduler = rig.scheduler();
    let runs = scheduler.live_runs();
    let (window, visible) = watch::channel(true);
    let (status, _) = watch::channel(SchedulerStatus::default());
    let task = tokio::spawn(scheduler.run(visible, status));
    settle().await;
    Live {
        rig,
        runs,
        window,
        task,
    }
}

impl Live {
    fn world(&self) -> &World {
        self.rig.world
    }

    fn jobs_read(&self) -> usize {
        self.rig.calls(JOBS)
    }

    fn finish_the_run(&self) {
        self.world().remote().runs[0] = run(10, 1, RunStatus::Completed(Conclusion::Success));
    }
}

fn error(state: &LiveRun) -> Option<AppError> {
    state.latest.clone().unwrap().unwrap().refresh_error
}

#[tokio::test(start_paused = true)]
async fn a_watched_run_updates_at_least_every_fifteen_seconds() {
    let live = start(three_levels()).await;
    wait(30).await;
    assert_eq!(live.jobs_read(), 0, "nadie la mira");

    let mut seen = live.runs.watch(REPO, RUN);
    settle().await;
    assert_eq!(live.jobs_read(), 1);
    let first = seen.borrow_and_update().latest.clone().unwrap().unwrap();
    assert_eq!(first.jobs.len(), 1);
    assert_eq!(first.refresh_error, None);

    for _ in 0..4 {
        wait(15).await;
        assert!(seen.has_changed().unwrap());
        seen.borrow_and_update();
    }
    assert_eq!(live.jobs_read(), 7);
}

#[tokio::test(start_paused = true)]
async fn several_views_of_a_run_share_one_source() {
    let live = start(three_levels()).await;

    let mut first = live.runs.watch(REPO, RUN);
    let second = live.runs.watch(REPO, RUN);
    wait(59).await;
    // Las dos reciben lo mismo de la misma fuente.
    assert!(first.borrow_and_update().latest.is_some());
    assert!(second.borrow().latest.is_some());
    wait(10).await;
    assert!(first.has_changed().unwrap());
    assert_eq!(live.jobs_read(), 7);
    drop(first);
    wait(20).await;
    assert_eq!(live.jobs_read(), 9);
    drop(second);
    wait(60).await;
    assert_eq!(live.jobs_read(), 9, "sin vistas no se pide");

    // Volver a mirarla la lee enseguida.
    let _again = live.runs.watch(REPO, RUN);
    settle().await;
    assert_eq!(live.jobs_read(), 10);
}

#[tokio::test(start_paused = true)]
async fn a_hidden_window_stops_the_detail_and_showing_it_resumes_at_once() {
    let live = start(three_levels()).await;
    let _seen = live.runs.watch(REPO, RUN);
    settle().await;

    live.window.send(false).unwrap();
    settle().await;
    live.rig.forget_calls();
    wait(120).await;
    assert_eq!(live.jobs_read(), 0);
    // El planificador sigue, más despacio.
    assert!(live.rig.calls("Runs:running") >= 1);

    live.window.send(true).unwrap();
    settle().await;
    assert_eq!(live.jobs_read(), 1);
}

#[tokio::test(start_paused = true)]
async fn a_finished_run_is_read_one_last_time() {
    let live = start(three_levels()).await;
    let mut seen = live.runs.watch(REPO, RUN);
    settle().await;

    live.finish_the_run();
    // El planificador la ve terminada y el detalle hace su última lectura.
    wait(30).await;
    live.rig.forget_calls();
    wait(120).await;

    assert_eq!(live.jobs_read(), 0);
    let last = seen.borrow_and_update().clone();
    assert!(last.finished);
    let detail = last.latest.unwrap().unwrap();
    assert_eq!(detail.run.status, RunStatus::Completed(Conclusion::Success));
    assert_eq!(detail.refresh_error, None);
    assert!(seen.changed().await.is_err(), "no habrá más");
}

#[tokio::test(start_paused = true)]
async fn a_last_read_that_keeps_failing_gives_up() {
    let world = three_levels();
    world.remote().runs[0] = run(10, 1, RunStatus::Completed(Conclusion::Success));
    world.sync().unwrap();
    world.remote().jobs_error = Some(FetchError::Failed(SyncError::Server));
    let live = start(world).await;

    let seen = live.runs.watch(REPO, RUN);
    wait(120).await;

    assert_eq!(live.jobs_read(), 3);
    assert!(seen.borrow().finished);
}

#[tokio::test(start_paused = true)]
async fn a_refused_run_is_not_asked_again() {
    for refusal in [
        FetchError::NoPermission,
        FetchError::Failed(SyncError::Unauthorized),
    ] {
        let world = three_levels();
        world.remote().jobs_error = Some(refusal);
        let live = start(world).await;

        let seen = live.runs.watch(REPO, RUN);
        wait(60).await;

        assert_eq!(live.jobs_read(), 1, "{refusal:?}");
        assert!(seen.borrow().finished);
        assert_eq!(error(&seen.borrow()), Some(AppError::Source(refusal)));
    }
}

#[tokio::test(start_paused = true)]
async fn an_unknown_run_ends_without_asking() {
    let live = start(three_levels()).await;

    let seen = live.runs.watch(REPO, RunId(999));
    settle().await;

    assert!(seen.borrow().finished);
    assert!(matches!(
        seen.borrow().latest,
        Some(Err(AppError::NotFound))
    ));
    assert_eq!(live.jobs_read(), 0);
}

#[tokio::test(start_paused = true)]
async fn a_rate_limit_of_the_detail_pauses_the_scheduler_too() {
    let world = three_levels();
    let limited = FetchError::Failed(SyncError::RateLimited);
    world.remote().jobs_error = Some(limited);
    let live = start(world).await;
    live.rig.forget_calls();

    let seen = live.runs.watch(REPO, RUN);
    wait(55).await;

    assert_eq!(live.jobs_read(), 1);
    assert_eq!(live.rig.calls("Runs:running"), 0);
    assert_eq!(error(&seen.borrow()), Some(AppError::Source(limited)));
    assert!(!seen.borrow().finished);

    live.world().remote().jobs_error = None;
    wait(30).await;
    assert!(live.jobs_read() >= 2);
    assert_eq!(error(&seen.borrow()), None);
}

#[tokio::test(start_paused = true)]
async fn a_rate_limit_of_the_scheduler_pauses_the_detail_too() {
    let world = three_levels();
    world.remote().errors.insert(
        (REPO, RepoResource::Runs),
        FetchError::Failed(SyncError::RateLimited),
    );
    let live = start(world).await;
    // A los 10 s toca el repositorio en marcha y choca con el límite.
    wait(12).await;
    live.rig.forget_calls();

    let seen = live.runs.watch(REPO, RUN);
    wait(40).await;

    assert_eq!(live.jobs_read(), 0);
    // Lo que había en caché se enseña, con el motivo.
    assert_eq!(
        error(&seen.borrow()),
        Some(AppError::Source(FetchError::Failed(SyncError::RateLimited)))
    );
}

#[tokio::test(start_paused = true)]
async fn a_locked_keyring_is_not_asked_every_ten_seconds() {
    let live = start(three_levels()).await;
    live.world().keyring().failure = Some(SecretError::Locked);
    let before = live.world().keyring().uses;

    let seen = live.runs.watch(REPO, RUN);
    wait(240).await;

    assert_eq!(live.world().keyring().uses - before, 1);
    assert_eq!(live.jobs_read(), 0);
    assert_eq!(
        error(&seen.borrow()),
        Some(AppError::Secret(SecretError::Locked))
    );
}

#[tokio::test(start_paused = true)]
async fn a_hanging_request_times_out_and_is_cancelled_when_unwatched() {
    let world = three_levels();
    world.remote().hang_jobs = true;
    let live = start(world).await;

    let seen = live.runs.watch(REPO, RUN);
    wait(11).await;
    assert_eq!(
        error(&seen.borrow()),
        Some(AppError::Source(FetchError::Failed(SyncError::Network)))
    );

    // La siguiente queda colgada; al dejar de mirar se cancela y otra ejecución no espera por ella.
    wait(5).await;
    drop(seen);
    live.world().remote().hang_jobs = false;
    let other = live.runs.watch(RepoId(3), RunId(1));
    settle().await;
    assert!(other.borrow().latest.is_some());
}

#[tokio::test(start_paused = true)]
async fn stopping_the_scheduler_closes_the_channels() {
    let live = start(three_levels()).await;
    let mut seen = live.runs.watch(REPO, RUN);
    settle().await;
    seen.borrow_and_update();

    drop(live.window);
    settle().await;

    assert!(live.task.is_finished());
    assert!(seen.changed().await.is_err());
    let mut late = live.runs.watch(REPO, RUN);
    assert!(late.changed().await.is_err());
    tokio::time::advance(Duration::from_secs(60)).await;
}
