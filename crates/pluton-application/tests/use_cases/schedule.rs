//! El planificador con el reloj de Tokio en pausa: nada espera de verdad.

#![expect(
    clippy::unwrap_used,
    reason = "las ayudas de las pruebas fallan igual que las pruebas"
)]

use std::sync::atomic::{AtomicI64, Ordering};
use std::time::Duration;

use pluton_application::ports::{Clock, FetchError, RepoResource, SecretError};
use pluton_application::{PassOutcome, Scheduler, SchedulerStatus, SyncData};
use pluton_domain::ci::RunStatus;
use pluton_domain::id::{AccountId, RepoId};
use pluton_domain::sync::{Resource, SyncError, SyncState};
use pluton_domain::time::Timestamp;
use tokio::sync::watch;
use tokio::time::{Instant, advance};

use crate::fakes::{FakeConfig, FakeData, FakeGitHub, FakeSecrets, World, repo, run, success};

const HOUR: i64 = 3600;
const DAY: i64 = 24 * HOUR;

/// La hora real: la del reloj en pausa más lo que el equipo haya estado suspendido.
struct WallClock {
    start: Instant,
    epoch: i64,
    suspended: AtomicI64,
}

impl Clock for WallClock {
    fn now(&self) -> Timestamp {
        let awake = i64::try_from(self.start.elapsed().as_secs()).unwrap();
        Timestamp(self.epoch + awake + self.suspended.load(Ordering::Relaxed))
    }
}

type TestScheduler =
    Scheduler<'static, FakeGitHub, FakeGitHub, FakeSecrets, FakeData, FakeConfig, WallClock>;

/// El mundo y su reloj viven lo que la prueba, para poder crear tareas.
struct Rig {
    world: &'static World,
    clock: &'static WallClock,
}

impl Rig {
    fn new(world: World) -> Self {
        let epoch = *world.clock.0.lock().unwrap();
        let clock = WallClock {
            start: Instant::now(),
            epoch,
            suspended: AtomicI64::new(0),
        };
        Self {
            world: Box::leak(Box::new(world)),
            clock: Box::leak(Box::new(clock)),
        }
    }

    fn scheduler(&self) -> TestScheduler {
        let world = self.world;
        let sync = SyncData {
            identity: &world.github,
            github: &world.github,
            secrets: &world.secrets,
            data: &world.data,
            config: &world.config,
            clock: self.clock,
        };
        Scheduler::new(sync, world.ctx.clone())
    }

    fn calls(&self, call: &str) -> usize {
        let calls = &self.world.remote().calls;
        calls.iter().filter(|c| *c == call).count()
    }

    fn forget_calls(&self) {
        self.world.remote().calls.clear();
    }

    /// `ticks` miradas separadas por 5 segundos.
    async fn tick_for(&self, scheduler: &mut TestScheduler, ticks: u32, visible: bool) {
        for _ in 0..ticks {
            scheduler.tick(visible).await;
            advance(Duration::from_secs(5)).await;
        }
    }
}

/// Una cuenta con un repositorio en marcha, uno activo y uno parado.
fn three_levels() -> World {
    let world = World::new();
    world.add_owner(1, "example-user");
    let mut running = repo(1, 1, "example-user", "running");
    running.last_activity = Some(Timestamp(0));
    let mut active = repo(2, 1, "example-user", "active");
    active.last_activity = Some(Timestamp(10_000_000 - 6 * DAY));
    let mut resting = repo(3, 1, "example-user", "resting");
    resting.last_activity = Some(Timestamp(10_000_000 - 30 * DAY));
    world.remote().repos = vec![running, active, resting];
    world.remote().runs = vec![run(10, 1, RunStatus::InProgress), success(1, 3)];
    world.connect("example-user").unwrap();
    world.sync().unwrap();
    world.remote().calls.clear();
    world
}

#[tokio::test(start_paused = true)]
async fn polls_each_repository_at_its_own_pace() {
    let rig = Rig::new(three_levels());
    let mut scheduler = rig.scheduler();

    rig.tick_for(&mut scheduler, 720, true).await;

    // Los datos ya estaban en caché: la primera vez es al cumplirse su plazo.
    let near = |call: &str, expected: usize| {
        let calls = rig.calls(call);
        assert!((expected - 1..=expected).contains(&calls), "{call} {calls}");
    };
    near("Runs:running", 360);
    near("Runs:active", 30);
    near("Runs:resting", 4);
    near("PullRequests:running", 12);
    near("DependabotAlerts:active", 12);
    near("Deployments:resting", 1);
    near("identify:example-user", 13);
}

#[tokio::test(start_paused = true)]
async fn a_hidden_window_slows_down_but_does_not_stop() {
    let rig = Rig::new(three_levels());
    let mut scheduler = rig.scheduler();

    rig.tick_for(&mut scheduler, 120, false).await;

    let calls = rig.calls("Runs:running");
    assert!((9..=10).contains(&calls), "{calls}");
    assert_eq!(rig.calls("Runs:active"), 4);
}

/// Cuántas peticiones de datos hace la siguiente pasada.
async fn next_pass(rig: &Rig, scheduler: &mut TestScheduler) -> usize {
    rig.forget_calls();
    scheduler.tick(true).await;
    let calls = &rig.world.remote().calls;
    calls
        .iter()
        .filter(|call| call.starts_with(char::is_uppercase))
        .count()
}

#[tokio::test(start_paused = true)]
async fn neither_starting_nor_waking_up_causes_a_storm() {
    let world = World::new();
    world.add_owner(1, "example-user");
    world.remote().repos = (1..=200)
        .map(|id| repo(id, 1, "example-user", &format!("project-{id}")))
        .collect();
    world.connect("example-user").unwrap();
    let rig = Rig::new(world);
    let mut scheduler = rig.scheduler();

    // Sin caché, la primera pasada solo descubre los repositorios.
    assert_eq!(next_pass(&rig, &mut scheduler).await, 0);
    advance(Duration::from_secs(5)).await;
    assert_eq!(next_pass(&rig, &mut scheduler).await, 50);
    // Las ejecuciones van primero.
    assert_eq!(
        rig.world
            .remote()
            .calls
            .iter()
            .filter(|c| c.starts_with("Runs:"))
            .count(),
        50
    );
    rig.tick_for(&mut scheduler, 30, true).await;
    assert_eq!(next_pass(&rig, &mut scheduler).await, 0);

    // Tres horas suspendido: vence todo, pero se reparte.
    rig.clock.suspended.fetch_add(3 * HOUR, Ordering::Relaxed);
    assert_eq!(next_pass(&rig, &mut scheduler).await, 50);
}

#[tokio::test(start_paused = true)]
async fn restarting_does_not_ask_again_for_what_is_recent() {
    let rig = Rig::new(three_levels());
    let mut scheduler = rig.scheduler();

    assert_eq!(next_pass(&rig, &mut scheduler).await, 0);
    assert_eq!(rig.calls("repos:example-user"), 1);
}

#[tokio::test(start_paused = true)]
async fn a_rate_limit_pauses_only_that_account_for_longer_each_time() {
    let world = three_levels();
    world.add_owner(2, "example-org");
    world
        .remote()
        .repos
        .push(repo(4, 2, "example-org", "other"));
    world.remote().runs.push(run(40, 4, RunStatus::InProgress));
    world.connect("example-org").unwrap();
    world.sync().unwrap();
    world.remote().errors.insert(
        (RepoId(1), RepoResource::Runs),
        FetchError::Failed(SyncError::RateLimited),
    );
    let rig = Rig::new(world);
    let mut scheduler = rig.scheduler();
    rig.forget_calls();

    // 10 minutos: la cuenta limitada se prueba a los 0, 1, 3 y 7 minutos.
    rig.tick_for(&mut scheduler, 120, true).await;

    let limited = rig.calls("Runs:running");
    assert!((3..=4).contains(&limited), "{limited}");
    let other = rig.calls("Runs:other");
    assert!((59..=60).contains(&other), "{other}");
    assert_eq!(rig.calls("Runs:active"), 0);
}

#[tokio::test(start_paused = true)]
async fn a_locked_keyring_is_not_retried_in_a_loop() {
    let world = three_levels();
    world.keyring().failure = Some(SecretError::Locked);
    let rig = Rig::new(world);
    let mut scheduler = rig.scheduler();
    let before = rig.world.keyring().uses;

    // Una hora: intentos a los 0, 5, 15 y 35 minutos.
    rig.tick_for(&mut scheduler, 720, true).await;

    assert_eq!(rig.world.keyring().uses - before, 4);
}

#[tokio::test(start_paused = true)]
async fn a_hanging_source_times_out_and_the_next_pass_still_happens() {
    let world = three_levels();
    world.remote().hang = true;
    let rig = Rig::new(world);
    let mut scheduler = rig.scheduler();
    let started = Instant::now();

    let outcome = scheduler.tick(true).await;

    assert_eq!(outcome, Some(PassOutcome::TimedOut));
    assert_eq!(started.elapsed(), Duration::from_mins(2));
    rig.world.remote().hang = false;
    assert!(matches!(
        scheduler.tick(true).await,
        Some(PassOutcome::Done(_))
    ));
}

/// Deja correr la tarea del planificador hasta que no tenga nada más que hacer.
async fn settle() {
    for _ in 0..50 {
        tokio::task::yield_now().await;
    }
}

async fn wait(secs: u64) {
    for _ in 0..secs {
        advance(Duration::from_secs(1)).await;
        settle().await;
    }
}

#[tokio::test(start_paused = true)]
async fn runs_in_its_own_task_follows_the_window_and_stops_when_dropped() {
    let rig = Rig::new(three_levels());
    let (window, visible) = watch::channel(true);
    let (status, seen) = watch::channel(SchedulerStatus::default());
    let task = tokio::spawn(rig.scheduler().run(visible, status));
    settle().await;
    assert_eq!(seen.borrow().passes, 1);

    wait(60).await;
    let shown = rig.calls("Runs:running");
    assert!((5..=6).contains(&shown), "{shown}");
    window.send(false).unwrap();
    rig.forget_calls();
    wait(180).await;
    // Uno por minuto en lugar de uno cada 10 segundos.
    let hidden = rig.calls("Runs:running");
    assert!((2..=3).contains(&hidden), "{hidden}");

    drop(window);
    settle().await;
    assert!(task.is_finished());
}

#[tokio::test(start_paused = true)]
async fn dropping_the_window_channel_cancels_a_pass_in_progress() {
    let world = three_levels();
    world.remote().hang = true;
    let rig = Rig::new(world);
    let (window, visible) = watch::channel(true);
    let (status, seen) = watch::channel(SchedulerStatus::default());
    let task = tokio::spawn(rig.scheduler().run(visible, status));
    settle().await;
    // Cambiar la visibilidad no interrumpe la pasada ni empieza otra.
    window.send(false).unwrap();
    settle().await;
    assert!(!task.is_finished());

    drop(window);
    settle().await;

    assert!(task.is_finished());
    assert_eq!(seen.borrow().passes, 0);
}

fn source(rig: &Rig, resource: Resource) -> SyncState {
    let found = rig
        .world
        .db()
        .sync
        .iter()
        .find(|s| s.account_id == AccountId(1) && s.resource == resource)
        .copied();
    found.unwrap()
}

#[tokio::test(start_paused = true)]
async fn a_partial_pass_dates_a_source_by_its_oldest_data() {
    let rig = Rig::new(three_levels());
    let mut scheduler = rig.scheduler();
    let synced_at = rig.clock.now();

    rig.tick_for(&mut scheduler, 30, true).await;

    // El repositorio parado no se ha vuelto a pedir: la fuente es tan antigua como él.
    assert_eq!(source(&rig, Resource::Runs).last_ok, Some(synced_at));
    assert_eq!(source(&rig, Resource::Runs).last_error, None);
}

#[tokio::test(start_paused = true)]
async fn a_failed_repository_keeps_the_source_failing_until_it_succeeds() {
    let rig = Rig::new(three_levels());
    rig.world.remote().errors.insert(
        (RepoId(3), RepoResource::Runs),
        FetchError::Failed(SyncError::Server),
    );
    let mut scheduler = rig.scheduler();

    // A los 15 minutos falla el parado; los demás siguen bien.
    rig.tick_for(&mut scheduler, 200, true).await;
    let failing = source(&rig, Resource::Runs);
    assert!(!failing.last_attempt_succeeded(), "{failing:?}");

    // En su siguiente intento responde y la fuente vuelve a estar bien cuando se refresca todo.
    rig.world.remote().errors.clear();
    rig.tick_for(&mut scheduler, 200, true).await;
    let recovered = source(&rig, Resource::Runs);
    assert!(recovered.last_attempt_succeeded(), "{recovered:?}");
}

#[tokio::test(start_paused = true)]
async fn what_failed_is_retried_sooner_than_its_slow_pace() {
    let rig = Rig::new(three_levels());
    rig.world.remote().errors.insert(
        (RepoId(3), RepoResource::Runs),
        FetchError::Failed(SyncError::Network),
    );
    let mut scheduler = rig.scheduler();

    // Falla a los 15 minutos y se reintenta a los 20 y a los 25, no a los 30.
    rig.tick_for(&mut scheduler, 12 * 27, true).await;

    assert_eq!(rig.calls("Runs:resting"), 3);
}

#[test]
fn every_piece_of_data_says_how_old_it_is() {
    let world = three_levels();
    let first = world.clock.now();
    world.advance(100);
    let later = world.clock.now();
    world.remote().errors.insert(
        (RepoId(1), RepoResource::PullRequests),
        FetchError::NoPermission,
    );
    world.sync().unwrap();

    let health = world.health(&world.ctx).unwrap();
    let running = health.iter().find(|o| o.repo.name == "running").unwrap();
    let updated = running.health.updated;
    assert_eq!(updated.repo, Some(later));
    assert_eq!(updated.runs, Some(later));
    assert_eq!(updated.secrets, Some(later));
    // Sin permiso se conserva el dato anterior y su fecha.
    assert_eq!(updated.pull_requests, Some(first));

    world.remote().errors.insert(
        (RepoId(1), RepoResource::Runs),
        FetchError::Failed(SyncError::Network),
    );
    world.advance(100);
    let snapshot = world.watch(None).unwrap();
    let dates: Vec<_> = snapshot
        .runs
        .iter()
        .map(|w| (w.repo.name.as_str(), w.updated_at))
        .collect();
    assert_eq!(
        dates,
        [
            ("running", Some(later)),
            ("resting", Some(world.clock.now()))
        ]
    );

    let detail = world.detail(1, 10).unwrap();
    assert_eq!(detail.jobs_updated_at, Some(world.clock.now()));
    let read_at = world.clock.now();
    world.remote().jobs_error = Some(FetchError::Failed(SyncError::Network));
    world.advance(100);
    assert_eq!(world.detail(1, 10).unwrap().jobs_updated_at, Some(read_at));
}

#[test]
fn a_running_pass_never_creates_accounts() {
    let world = World::synced();
    world.db().fail_save_account = true;

    assert_eq!(world.sync().unwrap().failures, []);
}
