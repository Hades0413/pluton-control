//! Planificador: decide qué datos tocan y los pide con [`SyncData`], una pasada cada vez.
//!
//! Los plazos se miden con el [`Clock`] de la aplicación (hora real), no con el reloj monótono: en Linux este no
//! avanza con el equipo suspendido y, al volver, los datos parecerían recientes. El temporizador de Tokio solo marca
//! cuándo mirar. No crea tareas ni necesita un `runtime` concreto: quien lo usa ejecuta [`Scheduler::run`] en la suya.

use std::collections::{HashMap, HashSet};
use std::pin::pin;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use pluton_domain::id::{AccountId, RepoId};
use pluton_domain::sync::{Resource, SyncError};
use pluton_domain::time::{Timestamp, days};
use tokio::sync::{Notify, watch};
use tokio::time::Instant;

use crate::context::Context;
use crate::error::AppError;
use crate::live::{LiveRuns, Sampler};
use crate::pause::{Pauses, lock};
use crate::ports::{
    AlertSource, CiSource, Clock, ConfigRepository, DataRepository, DeploymentSource,
    IdentityProvider, PullRequestSource, RepoResource, RepoSource, SecretStore,
};
use crate::scope;
use crate::sync::{SyncData, SyncReport, SyncScope};

/// Cada cuánto se mira qué toca con algo en marcha a la vista.
const TICK: Duration = Duration::from_secs(5);
/// Con la ventana a la vista y sin prisa: el plazo más corto es entonces de minutos.
const CALM_TICK: Duration = Duration::from_secs(20);
/// Con la ventana oculta. Al volver a verse se mira en el acto.
const HIDDEN_TICK: Duration = Duration::from_mins(2);
/// Datos pedidos como mucho en una pasada: con [`SPACING`], no más de 600 por minuto aun al arrancar o al volver de una
/// suspensión, cuando todo ha vencido a la vez. Un dato puede necesitar varias peticiones y GitHub admite 900 por minuto.
const MAX_PER_PASS: usize = 60;
/// Entre el principio de dos pasadas seguidas cuando queda más por pedir: lo que tarda la pasada ya cuenta.
const SPACING: Duration = Duration::from_secs(6);
/// Segundos en los que un dato leído durante la puesta al día vale como recién pedido.
const FRESH_ENOUGH: i64 = 120;
/// Y aunque la pasada haya tardado más, un respiro.
const BREATH: Duration = Duration::from_millis(250);
const PASS_TIMEOUT: Duration = Duration::from_mins(2);
/// Lo que falló se reintenta como mucho a este plazo, aunque su cadencia sea más lenta: así una caída de red no deja
/// datos viejos una hora después de recuperarse.
const RETRY: Duration = Duration::from_mins(5);
/// Token, propietario y lista de repositorios.
const DISCOVERY: Duration = Duration::from_mins(5);
const HIDDEN_DISCOVERY: Duration = Duration::from_mins(15);
/// Con actividad en este plazo, un repositorio es activo.
const ACTIVE: Duration = days(7);
/// Entre dos «sincronizar ahora» que se atienden: pulsar muchas veces no multiplica las peticiones.
const MIN_FORCE: Duration = Duration::from_secs(30);

/// Qué está haciendo el planificador.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SyncActivity {
    /// Hay una pasada pidiendo datos.
    pub syncing: bool,
    /// Se está atendiendo un «actualizar ahora».
    pub refreshing: bool,
    /// Datos leídos de los `total` de una puesta al día en varias pasadas; `total` 0, ninguna.
    pub done: u32,
    pub total: u32,
}

/// Qué se ha hecho con un «actualizar ahora».
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refresh {
    Accepted,
    /// El anterior es muy reciente: no se hace nada.
    TooSoon {
        retry_after: Duration,
    },
}

#[derive(Debug, Default)]
struct Control {
    wake: Notify,
    /// Repositorios que acaban de cambiar porque la persona ha hecho algo en ellos.
    touched: Mutex<HashSet<RepoId>>,
    nudge: Notify,
    accepted: Mutex<Option<Instant>>,
    activity: watch::Sender<SyncActivity>,
}

/// El mando del planificador: «sincronizar ahora» y en qué está. Se obtiene de [`Scheduler::refresh_requests`].
#[derive(Debug, Clone, Default)]
pub struct RefreshRequests(Arc<Control>);

impl RefreshRequests {
    /// El planificador en marcha vuelve a consultarlo todo, por tandas. No levanta las pausas por límite de
    /// peticiones y no se atiende si el anterior es muy reciente.
    pub fn request(&self) -> Refresh {
        let mut accepted = self
            .0
            .accepted
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(left) = accepted.and_then(|at| MIN_FORCE.checked_sub(at.elapsed()))
            && !left.is_zero()
        {
            return Refresh::TooSoon { retry_after: left };
        }
        *accepted = Some(Instant::now());
        drop(accepted);
        self.update(|activity| activity.refreshing = true);
        self.0.wake.notify_one();
        Refresh::Accepted
    }

    /// Vuelve a leer ya un solo repositorio, sin esperar a su turno ni pedir todo lo demás.
    pub fn touch(&self, repo: RepoId) {
        lock(&self.0.touched).insert(repo);
        self.0.nudge.notify_one();
    }

    #[must_use]
    pub fn activity(&self) -> SyncActivity {
        *self.0.activity.borrow()
    }

    /// Avisa de cada cambio de [`Self::activity`].
    #[must_use]
    pub fn subscribe(&self) -> watch::Receiver<SyncActivity> {
        self.0.activity.subscribe()
    }

    fn update(&self, change: impl FnOnce(&mut SyncActivity)) {
        self.0.activity.send_if_modified(|activity| {
            let before = *activity;
            change(activity);
            before != *activity
        });
    }
}

/// Marca la pasada mientras viva, también si se cancela.
struct Syncing(RefreshRequests);

impl Syncing {
    fn start(requests: &RefreshRequests) -> Self {
        requests.update(|activity| activity.syncing = true);
        Self(requests.clone())
    }
}

impl Drop for Syncing {
    fn drop(&mut self) {
        self.0.update(|activity| activity.syncing = false);
    }
}

/// Cuánto se mueve un repositorio.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Activity {
    /// Con alguna ejecución en cola o en marcha.
    Running,
    /// Con actividad en los últimos 7 días.
    Active,
    Resting,
}

/// Plazo entre dos consultas de un dato. Los despliegues van con las alertas y los PR. Con la ventana oculta solo hacen
/// falta los avisos, que admiten unos minutos: se pide menos y se despierta menos.
#[must_use]
pub fn period(activity: Activity, resource: RepoResource, visible: bool) -> Duration {
    match (resource, activity, visible) {
        (RepoResource::Runs, Activity::Running, true) => Duration::from_secs(10),
        (RepoResource::Runs, Activity::Running, false)
        | (RepoResource::Runs, Activity::Active, true) => Duration::from_mins(2),
        (RepoResource::Runs, Activity::Active, false)
        | (_, Activity::Running | Activity::Active, true) => Duration::from_mins(5),
        (RepoResource::Runs, Activity::Resting, true)
        | (_, Activity::Running | Activity::Active, false) => Duration::from_mins(15),
        (RepoResource::Runs, Activity::Resting, false) => Duration::from_mins(30),
        (_, Activity::Resting, _) => Duration::from_hours(1),
    }
}

/// Avisa de cómo acabó una vuelta. El mismo fallo repetido no se avisa: quien escucha volvería a pedirlo todo en cada
/// vuelta. Dejar de fallar sí, aunque no haya nada que pedir.
fn publish(status: &watch::Sender<SchedulerStatus>, outcome: Option<PassOutcome>) {
    status.send_if_modified(|status| {
        let failing = matches!(status.last, Some(PassOutcome::Failed(_)));
        let news = match &outcome {
            Some(outcome @ PassOutcome::Failed(_)) => status.last.as_ref() != Some(outcome),
            Some(_) => true,
            None => failing,
        };
        if news {
            status.passes += 1;
            status.last = outcome;
        }
        news
    });
}

/// Sin fecha, o con una posterior a ahora (reloj atrasado), toca ya.
fn is_due(last: Option<Timestamp>, now: Timestamp, period: Duration) -> bool {
    last.is_none_or(|last| now < last || now.since(last) >= period)
}

/// Cómo acabó una pasada.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PassOutcome {
    Done(SyncReport),
    Failed(AppError),
    TimedOut,
}

/// Lo que publica el planificador tras cada pasada con trabajo, salvo que repita el fallo anterior, y al dejar de
/// fallar. Quien lo mira vuelve a leer la caché. `last` es `None` tras recuperarse sin nada que pedir.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SchedulerStatus {
    pub passes: u64,
    pub last: Option<PassOutcome>,
}

#[derive(Debug, Clone, Copy)]
struct Attempt {
    at: Timestamp,
    failed: bool,
}

#[derive(Debug, Default)]
struct Plan {
    scope: SyncScope,
    /// La cuenta de cada repositorio del plan.
    accounts: HashMap<RepoId, AccountId>,
    /// Datos vencidos que no caben en esta pasada.
    remaining: usize,
}

/// Una pasada de [`Scheduler::refresh_step`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefreshStep {
    pub outcome: PassOutcome,
    /// Datos de repositorios pedidos en esta pasada.
    pub requested: usize,
    /// Datos vencidos que quedan para las siguientes. No cuenta lo que aún no se ha descubierto.
    pub remaining: usize,
}

/// Cómo quedó la última pasada, para saber cuánto esperar.
#[derive(Debug, Clone, Copy)]
enum Ended {
    /// Salió bien y hay, o puede haber, más que pedir ya.
    More,
    /// Falló entera, casi siempre por un archivo de configuración: arreglado, se nota enseguida.
    Broken,
    Settled,
}

/// El único muestreador: se crea uno por contexto. Las ejecuciones que se estén mirando ([`Self::live_runs`]) se
/// actualizan dentro de la misma tarea y con las mismas pausas.
pub struct Scheduler<'a, I, G, S, D, C, K> {
    sync: SyncData<'a, I, G, S, D, C, K>,
    ctx: Context,
    /// Último intento de cada dato. Los aciertos ya quedan en la caché; esto evita repetir enseguida lo que falla.
    attempts: HashMap<(RepoId, RepoResource), Attempt>,
    discovered: HashMap<AccountId, Attempt>,
    /// Compartidas con el detalle en vivo.
    pauses: Arc<Mutex<Pauses>>,
    live: LiveRuns,
    requests: RefreshRequests,
    /// Lo que hay que volver a leer porque la persona acaba de cambiarlo.
    touched: HashSet<(RepoId, RepoResource)>,
    /// Lo confirmado antes de este momento toca ya.
    forced: Option<Timestamp>,
    /// Queda por atender un «actualizar ahora».
    serving: bool,
    /// Desde cuándo se está poniendo al día, si no cabe en una pasada.
    catching: Option<Timestamp>,
    /// Lo más que ha llegado a faltar en esta puesta al día.
    total: usize,
    ended: Ended,
    /// Hay alguna ejecución en cola o en marcha.
    running: bool,
    /// Puesta al día de una sola vez: cada dato se pide como mucho una vez.
    once: bool,
    /// Cuentas en las que no tiene sentido seguir durante la puesta al día.
    stopped: HashSet<AccountId>,
}

impl<'a, I, G, S, D, C, K> Scheduler<'a, I, G, S, D, C, K>
where
    I: IdentityProvider,
    G: RepoSource + AlertSource + PullRequestSource + CiSource + DeploymentSource,
    S: SecretStore,
    D: DataRepository,
    C: ConfigRepository,
    K: Clock,
{
    #[must_use]
    pub fn new(sync: SyncData<'a, I, G, S, D, C, K>, ctx: Context) -> Self {
        Self {
            sync,
            ctx,
            attempts: HashMap::new(),
            discovered: HashMap::new(),
            pauses: Arc::default(),
            live: LiveRuns::default(),
            requests: RefreshRequests::default(),
            touched: HashSet::new(),
            forced: None,
            serving: false,
            catching: None,
            total: 0,
            ended: Ended::Settled,
            running: false,
            once: false,
            stopped: HashSet::new(),
        }
    }

    /// Con esto se piden las ejecuciones que se quieren ver en vivo; solo se actualizan mientras corre [`Self::run`].
    #[must_use]
    pub fn live_runs(&self) -> LiveRuns {
        self.live.clone()
    }

    /// Con esto se pide un «sincronizar ahora»; solo se atiende mientras corre [`Self::run`].
    #[must_use]
    pub fn refresh_requests(&self) -> RefreshRequests {
        self.requests.clone()
    }

    /// Sondea hasta que se suelte el emisor de `visible`, que cancela también la pasada en curso y el detalle en vivo.
    pub async fn run(self, visible: watch::Receiver<bool>, status: watch::Sender<SchedulerStatus>) {
        let sampler = Sampler {
            ci: self.sync.github,
            secrets: self.sync.secrets,
            data: self.sync.data,
            config: self.sync.config,
            clock: self.sync.clock,
            ctx: self.ctx.clone(),
            pauses: Arc::clone(&self.pauses),
        };
        let live = self.live.clone();
        let watching = visible.clone();
        tokio::select! {
            () = sampler.run(live, watching) => {}
            () = self.schedule(visible, status) => {}
        }
    }

    /// La siguiente espera empieza al acabar la pasada: nunca se solapan ni se recuperan las perdidas.
    async fn schedule(
        mut self,
        mut visible: watch::Receiver<bool>,
        status: watch::Sender<SchedulerStatus>,
    ) {
        let mut shown = *visible.borrow_and_update();
        let requests = self.requests.clone();
        loop {
            let started = Instant::now();
            let outcome = {
                let mut pass = pin!(self.tick(shown));
                loop {
                    tokio::select! {
                        outcome = &mut pass => break outcome,
                        changed = visible.changed() => if changed.is_err() {
                            return;
                        },
                    }
                }
            };
            publish(&status, outcome);
            // La ventana se ha abierto durante la pasada, que iba al ritmo de oculta: se mira ya.
            if !shown && *visible.borrow_and_update() {
                shown = true;
                lock(&self.pauses).release_keyring();
                continue;
            }
            let wait = self.pace(shown, started.elapsed());
            tokio::select! {
                () = tokio::time::sleep(wait) => {}
                () = requests.0.wake.notified() => self.force(),
                () = requests.0.nudge.notified() => {}
                changed = visible.changed() => if changed.is_err() {
                    return;
                },
            }
            let now_shown = *visible.borrow_and_update();
            if now_shown && !shown {
                lock(&self.pauses).release_keyring();
            }
            shown = now_shown;
        }
    }

    /// Cuánto esperar tras una pasada. Lo que no cupo se pide enseguida también con la ventana oculta: es menos rato
    /// despierto, y a tandas lentas lo que vence a la vez acabaría pareciendo antiguo.
    fn pace(&self, visible: bool, spent: Duration) -> Duration {
        match self.ended {
            Ended::More => SPACING.saturating_sub(spent).max(BREATH),
            Ended::Broken if visible => TICK,
            _ if visible && self.running => TICK,
            _ if visible => CALM_TICK,
            _ => HIDDEN_TICK,
        }
    }

    /// Lo que se acaba de leer en la puesta al día en curso no se vuelve a pedir. En una muy larga, lo del principio sí:
    /// ya no es de ahora.
    fn force(&mut self) {
        let now = self.sync.clock.now();
        let recent = Timestamp(now.0 - FRESH_ENOUGH);
        self.forced = Some(self.catching.map_or(now, |since| since.max(recent)));
        self.serving = true;
        self.requests.update(|activity| activity.refreshing = true);
        self.attempts.clear();
        self.discovered.clear();
        lock(&self.pauses).release_keyring();
    }

    /// Una pasada con lo que toca ahora; `None` si no toca nada.
    pub async fn tick(&mut self, visible: bool) -> Option<PassOutcome> {
        let done = self.pass(visible).await;
        // Atendido cuando no queda nada por pedir, o cuando insistir ahora no sirve.
        let pending = matches!(&done, Some((plan, PassOutcome::Done(_))) if plan.remaining > 0);
        self.ended = match &done {
            // Tras descubrir puede haber repositorios nuevos, aún sin datos.
            Some((plan, PassOutcome::Done(_))) if pending || !plan.scope.discover.is_empty() => {
                Ended::More
            }
            Some((_, PassOutcome::Failed(_))) => Ended::Broken,
            _ => Ended::Settled,
        };
        // Lo que cuenta es lo que falta, no lo que se pidió: lo que vence por el camino no hace retroceder la barra.
        if pending {
            let left = done.as_ref().map_or(0, |(plan, _)| plan.remaining);
            self.report(left);
        } else {
            self.catching = None;
            self.total = 0;
            self.report(0);
        }
        if self.serving && !pending {
            self.serving = false;
            self.requests.update(|activity| activity.refreshing = false);
        }
        done.map(|(_, outcome)| outcome)
    }

    fn report(&self, left: usize) {
        let count = |value: usize| u32::try_from(value).unwrap_or(u32::MAX);
        let (done, total) = (self.total.saturating_sub(left), self.total);
        self.requests.update(|activity| {
            activity.done = count(done);
            activity.total = count(total);
        });
    }

    /// Da por hecha la lista de repositorios que la caché dice que se pidió bien, para que un proceso recién
    /// arrancado no vuelva a descubrirla antes de tiempo.
    ///
    /// # Errors
    ///
    /// Si falla la caché.
    pub async fn resume(&mut self) -> Result<(), AppError> {
        for state in self.sync.data.sync_states(&self.ctx).await? {
            if state.resource == Resource::Repos
                && state.last_attempt_succeeded()
                && let Some(last_ok) = state.last_ok
            {
                let attempt = Attempt {
                    at: last_ok,
                    failed: false,
                };
                self.discovered.insert(state.account_id, attempt);
            }
        }
        Ok(())
    }

    /// Para quien se pone al día y termina (la CLI): se llama hasta que devuelva `None`. A diferencia de [`Self::tick`],
    /// cada dato se pide como mucho una vez, salvo que una pasada se corte por tiempo habiendo avanzado, y se deja de
    /// insistir en una cuenta sin token válido, limitada o sin red.
    pub async fn refresh_step(&mut self) -> Option<RefreshStep> {
        self.once = true;
        let started = self.sync.clock.now();
        let (plan, mut outcome) = self.pass(true).await?;
        if let Err(error) = self.conclude(&plan, &outcome, started).await {
            outcome = PassOutcome::Failed(error);
        }
        Some(RefreshStep {
            outcome,
            requested: plan.scope.items.len(),
            remaining: plan.remaining,
        })
    }

    async fn pass(&mut self, visible: bool) -> Option<(Plan, PassOutcome)> {
        let now = self.sync.clock.now();
        // Antes de mirar las pausas: planificar también borra lo excluido, y eso no espera al llavero.
        let plan = match self.plan(now, visible).await {
            Ok(plan) => plan,
            Err(error) => return Some((Plan::default(), PassOutcome::Failed(error))),
        };
        if lock(&self.pauses).keyring(now).is_some() {
            return None;
        }
        if plan.scope.discover.is_empty() && plan.scope.items.is_empty() {
            return None;
        }
        if plan.remaining > 0 || self.catching.is_some() {
            let left = plan.scope.items.len() + plan.remaining;
            self.catching.get_or_insert(now);
            self.total = self.total.max(left);
            self.report(left);
        }
        let _syncing = Syncing::start(&self.requests);
        let pass = self.sync.execute_only(&self.ctx, &plan.scope);
        let outcome = match tokio::time::timeout(PASS_TIMEOUT, pass).await {
            Ok(Ok(report)) => PassOutcome::Done(report),
            Ok(Err(error)) => PassOutcome::Failed(error),
            Err(_) => PassOutcome::TimedOut,
        };
        self.settle(&plan, &outcome);
        Some((plan, outcome))
    }

    /// Decide, tras una pasada de la puesta al día, en qué cuentas seguir y qué reintentar.
    async fn conclude(
        &mut self,
        plan: &Plan,
        outcome: &PassOutcome,
        started: Timestamp,
    ) -> Result<(), AppError> {
        let fresh: HashSet<(RepoId, RepoResource)> = self
            .sync
            .data
            .repo_data_states(&self.ctx)
            .await?
            .into_iter()
            .filter(|status| status.updated_at.is_some_and(|at| at >= started))
            .map(|status| (status.repo, status.resource))
            .collect();
        let mut progressed: HashSet<AccountId> = plan
            .scope
            .items
            .iter()
            .filter(|key| fresh.contains(key))
            .filter_map(|(repo, _)| plan.accounts.get(repo).copied())
            .collect();
        progressed.extend(
            self.sync
                .data
                .sync_states(&self.ctx)
                .await?
                .into_iter()
                .filter(|state| {
                    state.resource == Resource::Repos
                        && plan.scope.discover.contains(&state.account_id)
                        && state.last_ok.is_some_and(|at| at >= started)
                })
                .map(|state| state.account_id),
        );

        match outcome {
            PassOutcome::Done(report) => {
                for failure in &report.failures {
                    let stops = match failure.error {
                        SyncError::Unauthorized | SyncError::RateLimited => true,
                        SyncError::Network | SyncError::Slow | SyncError::Server => {
                            !progressed.contains(&failure.account_id)
                        }
                        SyncError::Forbidden | SyncError::InvalidResponse | SyncError::Keyring => {
                            false
                        }
                    };
                    if stops {
                        self.stopped.insert(failure.account_id);
                    }
                }
            }
            PassOutcome::TimedOut => {
                for &account in plan.accounts.values().chain(&plan.scope.discover) {
                    if !progressed.contains(&account) {
                        self.stopped.insert(account);
                    }
                }
                // Lo que no llegó a pedirse vuelve a tocar.
                for key in &plan.scope.items {
                    if !fresh.contains(key) {
                        self.attempts.remove(key);
                    }
                }
            }
            PassOutcome::Failed(_) => {}
        }
        Ok(())
    }

    /// Anota lo intentado y ajusta las pausas.
    fn settle(&mut self, plan: &Plan, outcome: &PassOutcome) {
        let now = self.sync.clock.now();
        let mut limited = HashSet::new();
        let mut failed = HashSet::new();
        let mut keyring = None;
        if let PassOutcome::Done(report) = outcome {
            keyring = report.keyring;
            failed.extend(
                report
                    .failures
                    .iter()
                    .map(|failure| (failure.account_id, failure.resource)),
            );
            limited.extend(
                report
                    .failures
                    .iter()
                    .filter(|failure| failure.error == SyncError::RateLimited)
                    .map(|failure| failure.account_id),
            );
        }
        {
            let mut pauses = lock(&self.pauses);
            if let PassOutcome::Done(_) = outcome {
                match keyring {
                    Some(error) => pauses.keyring_failed(error, now),
                    None => pauses.keyring_worked(now),
                }
            }
            let involved = plan.accounts.values().chain(&plan.scope.discover);
            for &account in involved.collect::<HashSet<_>>() {
                if limited.contains(&account) {
                    pauses.limit(account, now);
                } else {
                    pauses.account_worked(account, now);
                }
            }
        }
        // Con el llavero fallando no se pidió nada: se reintenta al acabar su pausa. Lo de una cuenta limitada, igual.
        if keyring.is_some() {
            return;
        }
        for &(repo, resource) in &plan.scope.items {
            if let Some(&account) = plan.accounts.get(&repo)
                && !limited.contains(&account)
            {
                self.touched.remove(&(repo, resource));
                let failed = matches!(outcome, PassOutcome::TimedOut | PassOutcome::Failed(_))
                    || failed.contains(&(account, resource.into()));
                self.attempts
                    .insert((repo, resource), Attempt { at: now, failed });
            }
        }
        for &account in &plan.scope.discover {
            if !limited.contains(&account) {
                let failed = matches!(outcome, PassOutcome::TimedOut | PassOutcome::Failed(_))
                    || failed.contains(&(account, Resource::Repos));
                self.discovered.insert(account, Attempt { at: now, failed });
            }
        }
    }

    /// Lo tocado por la persona cuenta como nunca leído hasta que se lea.
    fn take_touched(&mut self) {
        for repo in lock(&self.requests.0.touched).drain() {
            for resource in [RepoResource::Runs, RepoResource::PullRequests] {
                self.attempts.remove(&(repo, resource));
                self.touched.insert((repo, resource));
            }
        }
    }

    async fn plan(&mut self, now: Timestamp, visible: bool) -> Result<Plan, AppError> {
        self.take_touched();
        let data = self.sync.data;
        let rules = self.sync.config.label_rules(&self.ctx).await?;
        let mut accounts = scope::accounts(data, &self.ctx).await?;
        // De todas las cuentas, también de las que ahora no se pueden consultar.
        let mut repos = scope::forget_excluded(data, &self.ctx, &accounts, &rules).await?;
        let hidden = self.sync.config.preferences(&self.ctx).await?.hidden_owners;
        accounts.retain(|account| !hidden.contains(&account.owner));
        {
            let pauses = lock(&self.pauses);
            accounts.retain(|account| {
                !self.stopped.contains(&account.id) && !pauses.is_limited(account.id, now)
            });
        }
        repos.retain(|repo| accounts.iter().any(|account| account.id == repo.account_id));
        let activity: HashMap<RepoId, _> = data
            .run_activity(&self.ctx)
            .await?
            .into_iter()
            .map(|activity| (activity.repo, activity))
            .collect();
        let updated: HashMap<(RepoId, RepoResource), Timestamp> = data
            .repo_data_states(&self.ctx)
            .await?
            .into_iter()
            .filter_map(|status| Some(((status.repo, status.resource), status.updated_at?)))
            .collect();

        let discovery = if visible { DISCOVERY } else { HIDDEN_DISCOVERY };
        self.running = false;
        let mut plan = Plan::default();
        plan.scope.discover = accounts
            .iter()
            .filter(|account| {
                self.discovered.get(&account.id).is_none_or(|attempt| {
                    let wait = if attempt.failed {
                        discovery.min(RETRY)
                    } else {
                        discovery
                    };
                    is_due(Some(attempt.at), now, wait)
                })
            })
            .map(|account| account.id)
            .collect();

        // Primero lo que está en marcha, luego los repositorios activos y, en cada grupo, las ejecuciones y lo más antiguo.
        let mut due = Vec::new();
        for repo in &repos {
            let runs = activity.get(&repo.id);
            let recent = repo
                .last_activity
                .max(runs.and_then(|runs| runs.latest_start))
                .is_some_and(|at| now.since(at) <= ACTIVE);
            let level = if runs.is_some_and(|runs| runs.running) {
                self.running = true;
                Activity::Running
            } else if recent {
                Activity::Active
            } else {
                Activity::Resting
            };
            for resource in RepoResource::ALL {
                let key = (repo.id, resource);
                let period = period(level, resource, visible);
                let last = updated.get(&key).copied();
                let allowed = self.attempts.get(&key).is_none_or(|attempt| {
                    if self.once {
                        return false;
                    }
                    let wait = if attempt.failed {
                        period.min(RETRY)
                    } else {
                        period
                    };
                    is_due(Some(attempt.at), now, wait)
                });
                let forced = self
                    .forced
                    .is_some_and(|at| last.is_none_or(|last| last < at));
                let touched = self.touched.contains(&key);
                if allowed && (forced || touched || is_due(last, now, period)) {
                    let is_runs = resource == RepoResource::Runs;
                    let order = (
                        !touched,
                        !(is_runs && level == Activity::Running),
                        level == Activity::Resting,
                        !is_runs,
                        last,
                    );
                    due.push((order, key, repo.account_id));
                }
            }
        }
        due.sort_unstable_by_key(|&(order, (repo, _), _)| (order, repo));
        plan.remaining = due.len().saturating_sub(MAX_PER_PASS);
        for (_, key, account) in due.into_iter().take(MAX_PER_PASS) {
            plan.scope.items.insert(key);
            plan.accounts.insert(key.0, account);
        }
        Ok(plan)
    }
}

#[cfg(test)]
mod tests {
    use super::{Activity, is_due, period};
    use crate::ports::RepoResource;
    use pluton_domain::time::Timestamp;
    use std::time::Duration;

    #[test]
    fn follows_the_cadences_of_the_specification() {
        let secs = |activity, resource, visible| period(activity, resource, visible).as_secs();
        let runs = RepoResource::Runs;
        let pulls = RepoResource::PullRequests;

        assert_eq!(secs(Activity::Running, runs, true), 10);
        assert_eq!(secs(Activity::Running, runs, false), 120);
        assert_eq!(secs(Activity::Active, runs, true), 120);
        assert_eq!(secs(Activity::Active, runs, false), 300);
        assert_eq!(secs(Activity::Resting, runs, true), 900);
        assert_eq!(secs(Activity::Resting, runs, false), 1800);
        assert_eq!(secs(Activity::Running, pulls, true), 300);
        assert_eq!(
            secs(Activity::Active, RepoResource::SecretAlerts, true),
            300
        );
        assert_eq!(secs(Activity::Active, pulls, false), 900);
        assert_eq!(secs(Activity::Resting, pulls, true), 3600);
        assert_eq!(secs(Activity::Resting, pulls, false), 3600);
    }

    #[test]
    fn a_clock_that_goes_back_does_not_freeze_the_polling() {
        let period = Duration::from_secs(10);

        assert!(is_due(None, Timestamp(100), period));
        assert!(!is_due(Some(Timestamp(91)), Timestamp(100), period));
        assert!(is_due(Some(Timestamp(90)), Timestamp(100), period));
        assert!(is_due(Some(Timestamp(5000)), Timestamp(100), period));
    }
}
