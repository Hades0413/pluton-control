//! El planificador con el reloj de Tokio en pausa: nada espera de verdad.

#![expect(
    clippy::unwrap_used,
    reason = "las ayudas de las pruebas fallan igual que las pruebas"
)]

use std::sync::atomic::{AtomicI64, Ordering};
use std::time::Duration;

use pluton_application::ports::{Clock, FetchError, RepoResource, SecretError};
use pluton_application::{
    GetDataStatus, PassOutcome, Refresh, RefreshRequests, RefreshStep, Scheduler, SchedulerStatus,
    SyncActivity, SyncData,
};
use pluton_domain::ci::RunStatus;
use pluton_domain::id::{AccountId, RepoId};
use pluton_domain::labels::Scope;
use pluton_domain::sync::{Resource, SyncError, SyncState};
use pluton_domain::time::Timestamp;
use tokio::sync::watch;
use tokio::time::{Instant, advance};

use crate::fakes::{FakeConfig, FakeData, FakeGitHub, FakeSecrets, World, repo, run, success};

const HOUR: i64 = 3600;
const DAY: i64 = 24 * HOUR;

/// La hora real: la del reloj en pausa más lo que el equipo haya estado suspendido.
pub struct WallClock {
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

pub type TestScheduler =
    Scheduler<'static, FakeGitHub, FakeGitHub, FakeSecrets, FakeData, FakeConfig, WallClock>;

/// El mundo y su reloj viven lo que la prueba, para poder crear tareas.
pub struct Rig {
    pub world: &'static World,
    clock: &'static WallClock,
}

impl Rig {
    pub fn new(world: World) -> Self {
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

    pub fn scheduler(&self) -> TestScheduler {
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

    pub fn calls(&self, call: &str) -> usize {
        let calls = &self.world.remote().calls;
        calls.iter().filter(|c| *c == call).count()
    }

    pub fn forget_calls(&self) {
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
pub fn three_levels() -> World {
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
    assert!((4..=5).contains(&calls), "{calls}");
    assert!((1..=2).contains(&rig.calls("Runs:active")));
}

/// Abrir la ventana con una pasada a medias no la deja al ritmo de oculta.
#[tokio::test(start_paused = true)]
async fn opening_the_window_during_a_pass_is_noticed_when_it_ends() {
    let world = three_levels();
    world.remote().hang = true;
    let rig = Rig::new(world);
    let (window, visible) = watch::channel(false);
    let (status, _seen) = watch::channel(SchedulerStatus::default());
    let _task = tokio::spawn(rig.scheduler().run(visible, status));
    settle().await;
    window.send(true).unwrap();
    settle().await;
    rig.world.remote().hang = false;
    // La pasada colgada se corta a los dos minutos.
    wait(121).await;
    rig.forget_calls();
    wait(25).await;

    assert!(rig.calls("Runs:running") >= 2);
}

/// Con la ventana oculta, lo que vence a la vez se pide seguido y después se duerme.
#[tokio::test(start_paused = true)]
async fn a_hidden_window_catches_up_in_one_go() {
    let world = World::new();
    world.add_owner(1, "example-user");
    world.remote().repos = (1..=60)
        .map(|id| repo(id, 1, "example-user", &format!("project-{id}")))
        .collect();
    world.connect("example-user").unwrap();
    let rig = Rig::new(world);
    let (_window, visible) = watch::channel(false);
    let (status, seen) = watch::channel(SchedulerStatus::default());
    let _task = tokio::spawn(rig.scheduler().run(visible, status));
    settle().await;

    // 60 repositorios caben en un minuto y pico, no en una hora de tandas cada dos minutos.
    wait(90).await;
    let done = seen.borrow().passes;
    assert!(done > 5, "{done}");
    rig.forget_calls();
    wait(100).await;
    assert_eq!(seen.borrow().passes, done);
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
    assert_eq!(next_pass(&rig, &mut scheduler).await, 60);
    // Las ejecuciones van primero.
    assert_eq!(
        rig.world
            .remote()
            .calls
            .iter()
            .filter(|c| c.starts_with("Runs:"))
            .count(),
        60
    );
    rig.tick_for(&mut scheduler, 40, true).await;
    assert_eq!(next_pass(&rig, &mut scheduler).await, 0);

    // Tres horas suspendido: vence todo, pero se reparte.
    rig.clock.suspended.fetch_add(3 * HOUR, Ordering::Relaxed);
    assert_eq!(next_pass(&rig, &mut scheduler).await, 60);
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
pub async fn settle() {
    for _ in 0..50 {
        tokio::task::yield_now().await;
    }
}

pub async fn wait(secs: u64) {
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
    // Uno cada dos minutos en lugar de uno cada 10 segundos.
    let hidden = rig.calls("Runs:running");
    assert!((1..=2).contains(&hidden), "{hidden}");
    // Al volver a verse se mira en el acto, sin esperar a la siguiente vuelta.
    rig.forget_calls();
    window.send(true).unwrap();
    settle().await;
    assert_eq!(rig.calls("Runs:running"), 1);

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
async fn a_solved_failure_clears_without_waiting_for_the_resting_repositories() {
    let rig = Rig::new(three_levels());
    let synced_at = rig.clock.now();
    let key = (RepoId(2), RepoResource::Deployments);
    let failure = FetchError::Failed(SyncError::Server);
    rig.world.remote().errors.insert(key, failure);
    let mut scheduler = rig.scheduler();

    // Falla a los 5 minutos.
    rig.tick_for(&mut scheduler, 62, true).await;
    assert!(!source(&rig, Resource::Deployments).last_attempt_succeeded());

    // A los 10 se reintenta y responde; el repositorio parado no toca hasta la hora.
    rig.world.remote().errors.clear();
    rig.forget_calls();
    rig.tick_for(&mut scheduler, 60, true).await;

    assert_eq!(rig.calls("Deployments:active"), 1);
    assert_eq!(rig.calls("Deployments:resting"), 0);
    let recovered = source(&rig, Resource::Deployments);
    assert!(recovered.last_attempt_succeeded(), "{recovered:?}");
    assert_eq!(recovered.last_error, None);
    assert_eq!(recovered.last_ok, Some(synced_at));
}

#[tokio::test(start_paused = true)]
async fn a_network_blip_on_discovery_clears_with_the_next_discovery() {
    let rig = Rig::new(three_levels());
    rig.world.remote().identity_error = Some(FetchError::Failed(SyncError::Network));
    let mut scheduler = rig.scheduler();
    scheduler.tick(true).await;
    assert_eq!(rig.world.failing(1).len(), 6);
    rig.world.remote().identity_error = None;

    rig.tick_for(&mut scheduler, 62, true).await;

    assert_eq!(rig.world.failing(1), []);
    // Sin pedir nada antes de su plazo.
    assert_eq!(rig.calls("PullRequests:resting"), 0);
    assert_eq!(rig.calls("Runs:resting"), 0);
}

/// Arrancar en la bandeja antes de que haya red no deja la lista de repositorios sin pedir un cuarto de hora.
#[tokio::test(start_paused = true)]
async fn a_failed_discovery_is_retried_soon_with_the_window_hidden() {
    let rig = Rig::new(three_levels());
    rig.world.remote().identity_error = Some(FetchError::Failed(SyncError::Network));
    let mut scheduler = rig.scheduler();
    scheduler.tick(false).await;
    rig.world.remote().identity_error = None;
    rig.forget_calls();

    rig.tick_for(&mut scheduler, 62, false).await;

    assert_eq!(rig.calls("identify:example-user"), 1);
}

#[tokio::test(start_paused = true)]
async fn an_unsolved_failure_survives_a_restart() {
    let rig = Rig::new(three_levels());
    let key = (RepoId(2), RepoResource::Deployments);
    let failure = FetchError::Failed(SyncError::Server);
    rig.world.remote().errors.insert(key, failure);
    rig.tick_for(&mut rig.scheduler(), 62, true).await;
    rig.world.remote().errors.clear();

    // Otra pasada, sin nada en memoria, que no toca lo que falló.
    rig.world.sync_only(&[1], &[(1, RepoResource::Runs)]);
    assert_eq!(rig.world.failing(1), [Resource::Deployments]);

    // Otro proceso: se pone al día, pide lo fallido porque está vencido y queda resuelto.
    let mut restarted = rig.scheduler();
    restarted.resume().await.unwrap();
    catch_up(&mut restarted).await;
    assert_eq!(rig.world.failing(1), []);
    assert_eq!(rig.calls("Deployments:resting"), 0);
}

#[tokio::test(start_paused = true)]
async fn a_failure_is_not_lost_when_the_pass_is_cut_by_time() {
    let rig = Rig::new(three_levels());
    rig.clock.suspended.store(2 * HOUR, Ordering::Relaxed);
    let failed = (RepoId(1), RepoResource::Deployments);
    let failure = FetchError::Failed(SyncError::Server);
    rig.world.remote().errors.insert(failed, failure);
    // El último recurso de la pasada no llega a anotarse.
    let hung = (RepoId(3), RepoResource::Deployments);
    rig.world.remote().stall.insert(hung);
    let mut scheduler = rig.scheduler();

    let outcome = scheduler.tick(true).await;

    assert_eq!(outcome, Some(PassOutcome::TimedOut));
    assert_eq!(rig.world.failing(1), [Resource::Deployments]);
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

/// Una cuenta conectada con `count` repositorios, sin sincronizar nada todavía.
fn connected(count: u64) -> World {
    let world = World::new();
    world.add_owner(1, "example-user");
    world.remote().repos = (0..count)
        .map(|n| repo(100 + n, 1, "example-user", &format!("repo-{n}")))
        .collect();
    world.connect("example-user").unwrap();
    world.remote().calls.clear();
    world
}

/// Pone al día hasta que no queda nada; falla si no termina.
async fn catch_up(scheduler: &mut TestScheduler) -> Vec<RefreshStep> {
    let mut steps = Vec::new();
    while let Some(step) = scheduler.refresh_step().await {
        steps.push(step);
        assert!(steps.len() < 20, "the catch up does not end: {steps:?}");
    }
    steps
}

fn item_calls(rig: &Rig) -> Vec<String> {
    let calls = &rig.world.remote().calls;
    let mut items: Vec<String> = calls
        .iter()
        .filter(|call| call.starts_with(|c: char| c.is_uppercase()))
        .cloned()
        .collect();
    items.sort();
    items
}

#[tokio::test(start_paused = true)]
async fn catching_up_takes_several_passes_and_asks_for_each_datum_once() {
    let world = connected(30);
    // Una ejecución en marcha vence cada 10 s: aun así se pide una sola vez.
    world.remote().runs = vec![run(1, 100, RunStatus::InProgress)];
    let rig = Rig::new(world);
    let mut scheduler = rig.scheduler();
    scheduler.resume().await.unwrap();

    let mut steps = Vec::new();
    while let Some(step) = scheduler.refresh_step().await {
        steps.push((step.requested, step.remaining));
        advance(Duration::from_secs(30)).await;
        assert!(steps.len() < 20, "{steps:?}");
    }

    assert_eq!(steps, [(0, 0), (60, 90), (60, 30), (30, 0)]);
    let mut calls = item_calls(&rig);
    assert_eq!(calls.len(), 150);
    calls.dedup();
    assert_eq!(calls.len(), 150);
    assert!(rig.world.today(&rig.world.ctx).unwrap().all_good);
}

#[tokio::test(start_paused = true)]
async fn a_recent_list_of_repositories_is_not_discovered_again() {
    let rig = Rig::new(connected(1));
    catch_up(&mut rig.scheduler()).await;
    rig.forget_calls();
    advance(Duration::from_secs(60)).await;

    let mut resumed = rig.scheduler();
    resumed.resume().await.unwrap();

    assert_eq!(catch_up(&mut resumed).await, []);
    assert_eq!(rig.calls("identify:example-user"), 0);
}

#[tokio::test(start_paused = true)]
async fn without_a_network_it_gives_up_on_the_account_after_one_pass() {
    let world = connected(30);
    let rig = Rig::new(world);
    catch_up(&mut rig.scheduler()).await;
    rig.forget_calls();
    advance(Duration::from_hours(2)).await;
    for id in 100..130 {
        for resource in RepoResource::ALL {
            rig.world.remote().errors.insert(
                (RepoId(id), resource),
                FetchError::Failed(SyncError::Network),
            );
        }
    }
    rig.world.remote().identity_error = Some(FetchError::Failed(SyncError::Network));

    let mut scheduler = rig.scheduler();
    scheduler.resume().await.unwrap();
    let steps = catch_up(&mut scheduler).await;

    assert_eq!(steps.len(), 1, "{steps:?}");
    assert!(!rig.world.today(&rig.world.ctx).unwrap().all_good);
}

#[tokio::test(start_paused = true)]
async fn a_rejected_token_is_not_tried_for_the_rest_of_the_data() {
    let world = connected(30);
    for id in 100..130 {
        for resource in RepoResource::ALL {
            world.remote().errors.insert(
                (RepoId(id), resource),
                FetchError::Failed(SyncError::Unauthorized),
            );
        }
    }
    let rig = Rig::new(world);

    catch_up(&mut rig.scheduler()).await;

    assert_eq!(item_calls(&rig).len(), 1);
}

#[tokio::test(start_paused = true)]
async fn a_pass_cut_by_time_that_made_progress_retries_what_was_left() {
    let world = connected(2);
    world
        .remote()
        .stall
        .insert((RepoId(100), RepoResource::Deployments));
    let rig = Rig::new(world);

    let steps = catch_up(&mut rig.scheduler()).await;

    assert!(
        steps
            .iter()
            .any(|step| step.outcome == PassOutcome::TimedOut),
        "{steps:?}"
    );
    assert!(rig.world.today(&rig.world.ctx).unwrap().all_good);
}

#[tokio::test(start_paused = true)]
async fn a_pass_cut_by_time_without_progress_ends_the_catch_up() {
    let world = connected(1);
    let rig = Rig::new(world);
    let mut scheduler = rig.scheduler();
    // Descubrimiento hecho; la primera petición de datos (la primera que se hace) no responde.
    scheduler.refresh_step().await.unwrap();
    rig.world
        .remote()
        .stall
        .insert((RepoId(100), RepoResource::DependabotAlerts));

    let steps = catch_up(&mut scheduler).await;

    assert_eq!(steps.len(), 1, "{steps:?}");
    assert_eq!(steps[0].outcome, PassOutcome::TimedOut);
    assert!(!rig.world.today(&rig.world.ctx).unwrap().all_good);
}

#[tokio::test(start_paused = true)]
async fn a_newly_found_repository_is_not_all_good_until_it_is_asked() {
    let rig = Rig::new(connected(1));
    catch_up(&mut rig.scheduler()).await;
    assert!(rig.world.today(&rig.world.ctx).unwrap().all_good);

    // Las fuentes siguen correctas, pero hay un repositorio del que no se sabe nada.
    rig.world
        .db()
        .repos
        .push(repo(200, 1, "example-user", "brand-new"));

    let status = GetDataStatus {
        data: &rig.world.data,
        config: &rig.world.config,
    }
    .execute(&rig.world.ctx, &Resource::ALL)
    .await
    .unwrap();
    assert!(!rig.world.today(&rig.world.ctx).unwrap().all_good);
    assert_eq!(status.pending_repos, 1);
    assert!(!status.is_complete());
    assert!(status.updated_at().is_some());
}

#[tokio::test(start_paused = true)]
async fn a_refresh_request_asks_again_without_piling_up() {
    let rig = Rig::new(three_levels());
    let scheduler = rig.scheduler();
    let requests = scheduler.refresh_requests();
    let (_window, visible) = watch::channel(true);
    let (status, _) = watch::channel(SchedulerStatus::default());
    let task = tokio::spawn(scheduler.run(visible, status));
    wait(1).await;
    assert_eq!(rig.calls("Deployments:resting"), 0);

    assert_eq!(requests.request(), Refresh::Accepted);
    wait(1).await;
    assert_eq!(rig.calls("Deployments:resting"), 1);
    assert_eq!(rig.calls("PullRequests:active"), 1);
    // Ya atendida: nada en marcha.
    assert_eq!(requests.activity(), SyncActivity::default());

    // Insistir enseguida no repite nada, y se dice cuánto falta.
    assert_eq!(
        requests.request(),
        Refresh::TooSoon {
            retry_after: Duration::from_secs(29)
        }
    );
    wait(10).await;
    assert_eq!(rig.calls("Deployments:resting"), 1);

    wait(30).await;
    requests.request();
    wait(1).await;
    assert_eq!(rig.calls("Deployments:resting"), 2);
    task.abort();
}

#[tokio::test(start_paused = true)]
async fn what_is_excluded_is_forgotten_even_while_nothing_can_be_asked() {
    let rig = Rig::new(three_levels());
    let mut scheduler = rig.scheduler();
    // El llavero bloqueado deja el planificador en pausa.
    rig.world.keyring().failure = Some(SecretError::Locked);
    wait(400).await;
    scheduler.tick(true).await;
    rig.world.rules().excluded.push(Scope::Repo {
        owner: "example-user".to_owned(),
        name: "running".to_owned(),
    });
    wait(5).await;

    scheduler.tick(true).await;

    assert!(rig.world.db().repos.iter().all(|repo| repo.id != RepoId(1)));
}

/// Cuántos avisos se han publicado.
fn notices(seen: &watch::Receiver<SchedulerStatus>) -> u64 {
    seen.borrow().passes
}

#[tokio::test(start_paused = true)]
async fn broken_rules_are_notified_once_and_the_fix_at_once() {
    // Un repositorio parado y ya sincronizado: tras arreglar el archivo no hay nada que pedir.
    let rig = Rig::new(World::synced());
    let (visible, shown) = watch::channel(true);
    let (status, seen) = watch::channel(SchedulerStatus::default());
    let task = tokio::spawn(rig.scheduler().run(shown, status));
    wait(1).await;
    let start = notices(&seen);

    *rig.world.config.broken.lock().unwrap() = true;
    wait(60).await;
    assert_eq!(notices(&seen), start + 1);
    visible.send(false).unwrap();
    wait(60).await;
    visible.send(true).unwrap();
    wait(1).await;
    assert_eq!(notices(&seen), start + 1);

    // Arreglado: se avisa en la siguiente vuelta, haya algo que pedir o no.
    *rig.world.config.broken.lock().unwrap() = false;
    wait(5).await;
    assert_eq!(notices(&seen), start + 2);
    assert_eq!(seen.borrow().last, None);
    wait(20).await;
    assert_eq!(notices(&seen), start + 2);

    // Y si se vuelve a romper, también.
    *rig.world.config.broken.lock().unwrap() = true;
    wait(20).await;
    assert_eq!(notices(&seen), start + 3);
    task.abort();
}

#[tokio::test(start_paused = true)]
async fn what_is_being_done_is_said_while_it_lasts() {
    let rig = Rig::new(three_levels());
    let scheduler = rig.scheduler();
    let requests = scheduler.refresh_requests();
    let (_window, visible) = watch::channel(true);
    let (status, _) = watch::channel(SchedulerStatus::default());
    // La lista de repositorios no responde.
    rig.world.remote().hang = true;
    let task = tokio::spawn(scheduler.run(visible, status));
    wait(1).await;
    assert!(requests.activity().syncing);
    assert!(!requests.activity().refreshing);

    requests.request();
    wait(1).await;
    assert!(requests.activity().refreshing);
    task.abort();
    wait(1).await;
    assert!(!requests.activity().syncing);
}

/// Lo que pide el planificador en marcha, segundo a segundo, hasta acabar la puesta al día.
async fn by_second(rig: &Rig, requests: &RefreshRequests, press_at: Option<u64>) -> Vec<usize> {
    let mut seconds = Vec::new();
    for second in 0..120 {
        if press_at == Some(second) {
            assert_eq!(requests.request(), Refresh::Accepted);
        }
        // Con el reloj en pausa, dormir avanza de temporizador en temporizador; saltar un segundo se comería respuestas.
        tokio::time::sleep(Duration::from_secs(1)).await;
        seconds.push(item_calls(rig).len());
        if second > 10 && requests.activity().total == 0 {
            break;
        }
    }
    seconds
}

#[tokio::test(start_paused = true)]
async fn a_long_catch_up_says_how_far_it_is_and_respects_the_pace() {
    // Como una cuenta real: 113 repositorios, 565 datos.
    let rig = Rig::new(connected(113));
    let scheduler = rig.scheduler();
    let requests = scheduler.refresh_requests();
    let (_window, visible) = watch::channel(true);
    let (status, _) = watch::channel(SchedulerStatus::default());
    let task = tokio::spawn(scheduler.run(visible, status));
    wait(8).await;
    let SyncActivity { done, total, .. } = requests.activity();
    assert!(
        total == 565 && (60..565).contains(&done),
        "{done} de {total}"
    );

    let seconds = by_second(&rig, &requests, None).await;

    assert_eq!(seconds.last(), Some(&565));
    assert!(seconds.len() < 60, "tarda {} s", seconds.len());
    // GitHub admite 900 peticiones por minuto, y un dato puede necesitar más de una.
    for start in 0..seconds.len() {
        let end = (start + 60).min(seconds.len() - 1);
        assert!(seconds[end] - seconds[start] <= 660);
    }
    task.abort();
}

#[tokio::test(start_paused = true)]
async fn asking_during_a_catch_up_does_not_start_it_again() {
    let rig = Rig::new(connected(113));
    let scheduler = rig.scheduler();
    let requests = scheduler.refresh_requests();
    let (_window, visible) = watch::channel(true);
    let (status, _) = watch::channel(SchedulerStatus::default());
    let task = tokio::spawn(scheduler.run(visible, status));

    let seconds = by_second(&rig, &requests, Some(20)).await;
    wait(10).await;

    assert!(seconds.last() >= Some(&565));
    assert_eq!(item_calls(&rig).len(), 565, "nada se pide dos veces");
    assert!(!requests.activity().refreshing);
    task.abort();
}

#[tokio::test(start_paused = true)]
async fn active_repositories_are_read_before_the_resting_ones() {
    let world = connected(30);
    {
        let mut remote = world.remote();
        let now = world.clock.0.lock().unwrap().to_owned();
        for (at, repo) in remote.repos.iter_mut().enumerate() {
            let age = if at >= 27 { DAY } else { 100 * DAY };
            repo.last_activity = Some(Timestamp(now - age));
        }
    }
    let rig = Rig::new(world);
    let mut scheduler = rig.scheduler();
    scheduler.tick(true).await;
    advance(Duration::from_secs(5)).await;
    rig.forget_calls();

    scheduler.tick(true).await;

    for repo in ["repo-27", "repo-28", "repo-29"] {
        let read = item_calls(&rig);
        assert_eq!(
            read.iter()
                .filter(|call| call.ends_with(&format!(":{repo}")))
                .count(),
            5
        );
    }
}

#[tokio::test(start_paused = true)]
async fn several_repositories_are_read_at_once() {
    let rig = Rig::new(connected(113));
    // Lo medido en una cuenta real. De uno en uno serían casi 4 minutos solo de esperas.
    rig.world.remote().latency = Duration::from_millis(400);
    let scheduler = rig.scheduler();
    let requests = scheduler.refresh_requests();
    let (_window, visible) = watch::channel(true);
    let (status, _) = watch::channel(SchedulerStatus::default());
    let task = tokio::spawn(scheduler.run(visible, status));

    let seconds = by_second(&rig, &requests, None).await;

    assert_eq!(seconds.last(), Some(&565));
    assert!(seconds.len() <= 80, "tarda {} s", seconds.len());
    task.abort();
}

#[tokio::test(start_paused = true)]
async fn one_that_never_answers_does_not_hold_back_the_others() {
    let rig = Rig::new(connected(12));
    rig.world
        .remote()
        .stall
        .insert((RepoId(100), RepoResource::DependabotAlerts));
    let mut scheduler = rig.scheduler();
    scheduler.tick(true).await;
    advance(Duration::from_secs(5)).await;

    let outcome = scheduler.tick(true).await;

    assert_eq!(outcome, Some(PassOutcome::TimedOut));
    let alerts = item_calls(&rig)
        .iter()
        .filter(|call| call.starts_with("DependabotAlerts:"))
        .count();
    assert_eq!(alerts, 11);
}

#[tokio::test(start_paused = true)]
async fn what_the_person_changed_is_read_again_alone_and_at_once() {
    let rig = Rig::new(connected(5));
    let scheduler = rig.scheduler();
    let requests = scheduler.refresh_requests();
    let (_window, visible) = watch::channel(true);
    let (status, _) = watch::channel(SchedulerStatus::default());
    let task = tokio::spawn(scheduler.run(visible, status));
    wait(30).await;
    rig.forget_calls();

    requests.touch(RepoId(102));
    wait(2).await;

    assert_eq!(item_calls(&rig), ["PullRequests:repo-2", "Runs:repo-2"]);
    task.abort();
}
