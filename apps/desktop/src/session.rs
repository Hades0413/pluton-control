//! El estado de la aplicación en marcha: el núcleo (cuando abre), el único planificador, la visibilidad de la ventana y
//! las ejecuciones que se miran.

use std::collections::BTreeMap;
use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use pluton_application::{
    Announcement, Conditions, Context, LiveRuns, Refresh, RefreshRequests, Scheduler,
    SchedulerStatus, SecretString, SyncActivity, SyncData,
};
use pluton_contract::{
    AppStatusDto, ConnectedAccountDto, ErrorCodeDto, FeatureCodeDto, RemoteDoneDto,
    RemovedAccountDto, RunUpdateDto,
};
use pluton_domain::id::{AccountId, RepoId, RunId};
use pluton_domain::link::GitHubUrl;
use pluton_domain::remote::RemoteAction;
use pluton_domain::triage::Postpone;
use tauri::async_runtime;
use tokio::sync::{Notify, watch};
use tokio::task::JoinHandle;

use crate::backend::{Backend, Core, Ports, run_update};
use crate::insights::Insights;
use crate::planning;

/// Ejecuciones que se pueden mirar a la vez; al pasarse se suelta la más antigua.
pub const MAX_WATCHES: usize = 4;
/// Lo que se espera al planificador al salir.
const SHUTDOWN: Duration = Duration::from_secs(3);
/// Lo que se espera a una renovación de la sesión de GitHub en marcha al salir: cortarla la perdería.
const SETTLE: Duration = Duration::from_secs(25);
/// Las direcciones de GitHub son mucho más cortas.
const MAX_URL: usize = 2048;
/// Tras relanzar o cancelar una ejecución: cuánto se espera antes de cada relectura.
const RUN_SETTLES: [Duration; 2] = [Duration::from_secs(4), Duration::from_secs(8)];

type Notifier = Box<dyn Fn() + Send + Sync>;
type Opener = fn(&str) -> io::Result<()>;

/// El núcleo abierto y con lo que se habla con el planificador.
pub struct Running {
    pub backend: Arc<dyn Backend>,
    live: LiveRuns,
    refresh: RefreshRequests,
}

/// `None` mientras se abre.
type Startup = Option<Result<Arc<Running>, ErrorCodeDto>>;

struct Window {
    /// Al soltarlo, el planificador termina.
    visible: Option<watch::Sender<bool>>,
    scheduler: Option<async_runtime::JoinHandle<()>>,
}

#[derive(Default)]
struct Watches {
    last: u32,
    tasks: BTreeMap<u32, JoinHandle<()>>,
}

pub struct Session {
    startup: watch::Sender<Startup>,
    window: Mutex<Window>,
    /// La ventana ha cambiado: hay que volver a mirar si se ve.
    pub window_changed: Notify,
    watches: Mutex<Watches>,
    on_change: OnceLock<Notifier>,
    /// Hay datos que la ventana aún no sabe que han cambiado.
    unseen: AtomicBool,
    on_activity: OnceLock<Notifier>,
    opener: Opener,
    /// Conectar y desconectar van de uno en uno.
    accounts: tokio::sync::Mutex<()>,
    /// Lo que se hace en GitHub, también.
    actions: tokio::sync::Mutex<()>,
}

/// Los cerrojos son cortos y protegen datos sustituibles: envenenados, se siguen usando.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Session {
    pub fn new(opener: Opener) -> Self {
        Self {
            startup: watch::Sender::new(None),
            window: Mutex::new(Window {
                visible: Some(watch::Sender::new(true)),
                scheduler: None,
            }),
            window_changed: Notify::new(),
            watches: Mutex::default(),
            on_change: OnceLock::new(),
            unseen: AtomicBool::new(false),
            on_activity: OnceLock::new(),
            opener,
            accounts: tokio::sync::Mutex::default(),
            actions: tokio::sync::Mutex::default(),
        }
    }

    /// A quién avisar cuando cambian los datos. Solo cuenta la primera vez.
    pub fn on_change(&self, notify: impl Fn() + Send + Sync + 'static) {
        if self.on_change.set(Box::new(notify)).is_err() {
            tracing::warn!("the change listener was already set");
        }
    }

    pub fn changed(&self) {
        if let Some(notify) = self.on_change.get() {
            notify();
        }
    }

    /// Hay algo nuevo que enseñar. Dice si hay que avisar ya a la ventana: oculta no lo pintaría y volvería a pedirlo
    /// todo en cada vuelta, así que se le dice al volver a verse, una vez.
    pub fn news_for_window(&self) -> bool {
        self.unseen.store(true, Ordering::SeqCst);
        self.is_visible() && self.take_news()
    }

    /// Igual con el estado de la sincronización, que al volver a verse se pide con todo lo demás.
    pub fn activity_for_window(&self) -> bool {
        if self.is_visible() {
            return true;
        }
        self.news_for_window()
    }

    /// Se llama después de [`Self::set_visible`]: en ese orden no se pierde un cambio que llegue a la vez.
    pub fn take_news(&self) -> bool {
        self.unseen.swap(false, Ordering::SeqCst)
    }

    fn is_visible(&self) -> bool {
        lock(&self.window)
            .visible
            .as_ref()
            .is_some_and(|visible| *visible.borrow())
    }

    /// A quién avisar cuando empieza o acaba una sincronización. Solo cuenta la primera vez.
    pub fn on_activity(&self, notify: impl Fn() + Send + Sync + 'static) {
        if self.on_activity.set(Box::new(notify)).is_err() {
            tracing::warn!("the activity listener was already set");
        }
    }

    fn activity_changed(&self) {
        if let Some(notify) = self.on_activity.get() {
            notify();
        }
    }

    pub async fn sync_activity(&self) -> Result<SyncActivity, ErrorCodeDto> {
        Ok(self.running().await?.refresh.activity())
    }

    /// Abre el núcleo en un hilo propio (bloquea: ni el hilo principal ni el `runtime`) y arranca el planificador.
    pub fn start<P: Ports>(
        self: &Arc<Self>,
        open: impl FnOnce() -> Result<Core<P>, ErrorCodeDto> + Send + 'static,
    ) {
        let session = Arc::clone(self);
        let starting = thread::Builder::new()
            .name("pluton-start".to_owned())
            .spawn(move || match open() {
                Ok(core) => {
                    let mut window = lock(&session.window);
                    // Sin emisor, la aplicación ya se está cerrando.
                    if let Some(visible) = &window.visible {
                        let visible = visible.subscribe();
                        window.scheduler = Some(async_runtime::spawn(schedule(
                            Arc::clone(&session),
                            Arc::new(core),
                            visible,
                        )));
                    }
                }
                Err(code) => {
                    session.startup.send_replace(Some(Err(code)));
                }
            });
        if starting.is_err() {
            self.startup
                .send_replace(Some(Err(ErrorCodeDto::StartupFailed)));
        }
    }

    pub fn serve(&self, backend: Arc<dyn Backend>, live: LiveRuns, refresh: RefreshRequests) {
        self.startup.send_replace(Some(Ok(Arc::new(Running {
            backend,
            live,
            refresh,
        }))));
    }

    /// El núcleo si ya se sabe cómo acabó de abrirse.
    pub fn ready(&self) -> Option<Result<Arc<Running>, ErrorCodeDto>> {
        self.startup.borrow().clone()
    }

    /// Espera a que termine de abrirse.
    pub async fn running(&self) -> Result<Arc<Running>, ErrorCodeDto> {
        let mut startup = self.startup.subscribe();
        let state = startup
            .wait_for(Option::is_some)
            .await
            .map_err(|_| ErrorCodeDto::Internal)?;
        state.clone().unwrap_or(Err(ErrorCodeDto::Internal))
    }

    pub async fn app_status(&self) -> AppStatusDto {
        match self.running().await {
            Ok(running) => AppStatusDto {
                startup_error: None,
                cache_recreated: running.backend.cache_recreated(),
            },
            Err(code) => AppStatusDto {
                startup_error: Some(code),
                cache_recreated: false,
            },
        }
    }

    pub async fn connect(
        &self,
        owner: &str,
        token: SecretString,
    ) -> Result<ConnectedAccountDto, ErrorCodeDto> {
        let running = self.running().await?;
        let _turn = self.accounts.lock().await;
        let connected = running.backend.connect(owner, token).await?;
        running.refresh.request();
        self.changed();
        Ok(connected)
    }

    pub async fn connect_with_github(
        &self,
        owner: &str,
    ) -> Result<ConnectedAccountDto, FeatureCodeDto> {
        let running = self.running().await.map_err(FeatureCodeDto::from)?;
        let _turn = self.accounts.lock().await;
        let connected = running.backend.connect_with_github(owner).await?;
        running.refresh.request();
        self.changed();
        Ok(connected)
    }

    /// Conecta otro propietario con el token de una cuenta que ya está.
    pub async fn connect_same_token(
        &self,
        account: AccountId,
        owner: &str,
    ) -> Result<ConnectedAccountDto, ErrorCodeDto> {
        let running = self.running().await?;
        let _turn = self.accounts.lock().await;
        let connected = running.backend.connect_same_token(account, owner).await?;
        running.refresh.request();
        self.changed();
        Ok(connected)
    }

    /// De una en una y sin cola: una segunda pulsación no debe acabar en un segundo envío. Haya salido como haya salido, se vuelve a leer ese repositorio.
    pub async fn act_on_github(
        &self,
        repo: RepoId,
        action: RemoteAction,
    ) -> Result<RemoteDoneDto, ErrorCodeDto> {
        let running = self.running().await?;
        let Ok(_turn) = self.actions.try_lock() else {
            return Err(ErrorCodeDto::RemoteBusy);
        };
        let about_run = action.pull().is_none() && action.target().is_some();
        let done = running.backend.act_on_github(repo, action).await;
        running.refresh.touch(repo);
        if about_run {
            // GitHub tarda unos segundos en dar por movida una ejecución: con una lectura no basta.
            let refresh = running.refresh.clone();
            tokio::spawn(async move {
                for wait in RUN_SETTLES {
                    tokio::time::sleep(wait).await;
                    refresh.touch(repo);
                }
            });
        }
        done
    }

    pub async fn disconnect(&self, account: &str) -> Result<RemovedAccountDto, ErrorCodeDto> {
        let account = AccountId(parse_id(account)?);
        let running = self.running().await?;
        let _turn = self.accounts.lock().await;
        let removed = running.backend.disconnect(account).await;
        if let Ok(removed) = &removed
            && running.backend.forget_owner(&removed.owner).await.is_err()
        {
            tracing::warn!("what was postponed for that owner could not be forgotten");
        }
        // Aun fallando puede haberse borrado el token.
        self.changed();
        removed
    }

    pub async fn postpone(&self, keys: Vec<String>, how: Postpone) -> Result<u32, ErrorCodeDto> {
        check_keys(&keys)?;
        let running = self.running().await?;
        let done = running.backend.postpone(keys, how).await?;
        self.changed();
        Ok(done)
    }

    pub async fn restore(&self, keys: Vec<String>) -> Result<(), ErrorCodeDto> {
        check_keys(&keys)?;
        self.running().await?.backend.restore(keys).await?;
        self.changed();
        Ok(())
    }

    /// Tras cambiar `labels.toml`: lo excluido se borra ya y lo que vuelve se pide enseguida.
    pub async fn labels_changed(&self) -> Result<(), ErrorCodeDto> {
        let running = self.running().await?;
        let _turn = self.accounts.lock().await;
        let forgotten = running.backend.forget_excluded().await;
        running.refresh.request();
        self.changed();
        forgotten
    }

    /// Qué avisar ahora. No coincide con un borrado, que también toca lo recordado.
    pub async fn announce(&self, conditions: Conditions) -> Option<Announcement> {
        let running = self.running().await.ok()?;
        let _turn = self.accounts.lock().await;
        match running.backend.announce(conditions).await {
            Ok(announcement) => Some(announcement),
            Err(code) => {
                tracing::debug!(?code, "nothing can be announced now");
                None
            }
        }
    }

    pub async fn sync_now(&self) -> Result<Refresh, ErrorCodeDto> {
        Ok(self.running().await?.refresh.request())
    }

    /// Solo `https://github.com/...`, con el navegador del sistema.
    pub fn open_link(&self, url: &str) -> Result<(), ErrorCodeDto> {
        if url.len() > MAX_URL {
            return Err(ErrorCodeDto::InvalidLink);
        }
        let url = GitHubUrl::parse(url).map_err(|_| ErrorCodeDto::InvalidLink)?;
        (self.opener)(url.as_str()).map_err(|error| {
            tracing::warn!(kind = %error.kind(), "the browser could not be opened");
            ErrorCodeDto::OpenLinkFailed
        })
    }

    /// Entrega a `send` cada novedad de la ejecución hasta que termine, `send` devuelva `false` o se llame a
    /// [`Self::unwatch_run`]. Devuelve con qué soltarla.
    pub async fn watch_run(
        &self,
        repo: &str,
        run: &str,
        send: impl Fn(RunUpdateDto) -> bool + Send + 'static,
    ) -> Result<u32, ErrorCodeDto> {
        let (repo, run) = (RepoId(parse_id(repo)?), RunId(parse_id(run)?));
        let running = self.running().await?;
        let mut updates = running.live.watch(repo, run);
        let backend = Arc::clone(&running.backend);
        let task = tokio::spawn(async move {
            let mut insights = Insights::default();
            loop {
                let current = updates.borrow_and_update().clone();
                if let Some(latest) = current.latest {
                    let detail = latest.as_ref().ok();
                    if let Some(known) = insights.meanwhile(detail)
                        && !send(run_update(latest.clone(), known, false, backend.now()))
                    {
                        break;
                    }
                    let insight = insights.of(backend.as_ref(), detail).await;
                    if !send(run_update(latest, insight, current.finished, backend.now())) {
                        break;
                    }
                }
                if current.finished || updates.changed().await.is_err() {
                    break;
                }
            }
        });
        let mut watches = lock(&self.watches);
        watches.tasks.retain(|_, task| !task.is_finished());
        watches.last = watches.last.wrapping_add(1);
        let id = watches.last;
        watches.tasks.insert(id, task);
        while watches.tasks.len() > MAX_WATCHES {
            if let Some((_, oldest)) = watches.tasks.pop_first() {
                oldest.abort();
            }
        }
        Ok(id)
    }

    /// Soltar lo que no existe no es un error.
    pub fn unwatch_run(&self, id: u32) {
        if let Some(task) = lock(&self.watches).tasks.remove(&id) {
            task.abort();
        }
    }

    /// Al recargar la página, lo que miraba la anterior ya no lo ve nadie.
    pub fn clear_watches(&self) {
        let mut watches = lock(&self.watches);
        for task in std::mem::take(&mut watches.tasks).into_values() {
            task.abort();
        }
    }

    #[cfg(test)]
    pub fn watch_count(&self) -> usize {
        lock(&self.watches).tasks.len()
    }

    /// Si la ventana se ve. Devuelve `false` si la aplicación ya se está cerrando.
    pub fn set_visible(&self, shown: bool) -> bool {
        match &lock(&self.window).visible {
            Some(visible) => {
                visible.send_if_modified(|current| std::mem::replace(current, shown) != shown);
                true
            }
            None => false,
        }
    }

    /// Cancela el planificador y la pasada en curso, y suelta el núcleo (la caché se cierra).
    pub async fn shutdown(&self) {
        self.clear_watches();
        let scheduler = {
            let mut window = lock(&self.window);
            window.visible = None;
            window.scheduler.take()
        };
        if let Some(scheduler) = scheduler
            && tokio::time::timeout(SHUTDOWN, scheduler).await.is_err()
        {
            tracing::warn!("the scheduler did not stop in time");
        }
        let running = self.startup.borrow().clone();
        if let Some(Ok(running)) = running {
            running.backend.settle_session(SETTLE).await.ok();
        }
        self.startup.send_replace(Some(Err(ErrorCodeDto::Internal)));
    }
}

/// El único muestreador de la aplicación.
async fn schedule<P: Ports>(
    session: Arc<Session>,
    core: Arc<Core<P>>,
    visible: watch::Receiver<bool>,
) {
    let sync = SyncData {
        identity: &core.github,
        github: &core.github,
        secrets: &core.secrets,
        data: &core.data,
        config: &core.config,
        clock: &core.clock,
    };
    let mut scheduler = Scheduler::new(sync, Context::local());
    if let Err(error) = scheduler.resume().await {
        tracing::warn!(%error, "the last discovery could not be read");
    }
    let backend: Arc<dyn Backend> = Arc::<Core<P>>::clone(&core);
    let backend_for_note = Arc::clone(&backend);
    let backend_for_audit = Arc::clone(&backend);
    session.serve(backend, scheduler.live_runs(), scheduler.refresh_requests());
    session.changed();
    let (status, mut passes) = watch::channel(SchedulerStatus::default());
    let mut activity = scheduler.refresh_requests().subscribe();
    let mut refreshes = scheduler.refresh_requests().subscribe();
    // La nota va en su propia tarea, una sola: una carpeta que no contesta no retrasa el sondeo ni acumula esperas.
    let due = Arc::new(Notify::new());
    let waiting = Arc::clone(&due);
    let notes = async_runtime::spawn(async move {
        let started = Instant::now();
        let mut noted: Option<Instant> = None;
        loop {
            waiting.notified().await;
            // La foto de hoy para «Tendencias», con lo que acaba de llegar. Recalcula la salud de todo, y es un punto
            // por día: al principio, mientras se completa, siempre; después, de vez en cuando. Al abrir la pantalla se
            // vuelve a anotar.
            let fresh = noted.is_some_and(|at| at.elapsed() < TREND_EVERY);
            if started.elapsed() < TREND_EVERY || !fresh {
                match backend_for_note.record_trend().await {
                    Ok(()) => noted = Some(Instant::now()),
                    Err(error) => {
                        tracing::debug!(?error, "today could not be added to the trends");
                    }
                }
            }
            // Sin la nota automática activada solo se lee la configuración. Ya deja en el registro lo que falle.
            backend_for_note.write_note_if_due().await.ok();
        }
    });
    // El auditor va aparte y despacio: unas pocas veces al día, con la ventana a la vista o no.
    let audits = async_runtime::spawn(planning::run_audits(
        Arc::clone(&session),
        backend_for_audit,
    ));
    let polling = async {
        // Al cerrar acaba el planificador; los avisos no esperan a su siguiente turno.
        tokio::select! {
            () = scheduler.run(visible, status) => {}
            () = async {
                // Solo se avisa: la interfaz vuelve a pedir lo que esté mostrando. La primera vuelta, al momento;
                // mientras llegan más, cada `SETTLED`: cada aviso rehace la pantalla, la bandeja y los del escritorio.
                while passes.changed().await.is_ok() {
                    session.changed();
                    due.notify_one();
                    tokio::select! {
                        () = tokio::time::sleep(SETTLED) => {}
                        () = served(&mut refreshes) => {}
                    }
                }
            } => {}
        }
    };
    tokio::select! {
        () = polling => {}
        // El mando vive en la sesión: este aviso no acaba solo.
        () = async {
            while activity.changed().await.is_ok() {
                session.activity_changed();
            }
        } => {}
    }
    notes.abort();
    audits.abort();
}

/// Cada cuánto se rehace la foto del día.
const TREND_EVERY: Duration = Duration::from_mins(15);
/// Cuánto se agrupan los avisos de datos nuevos.
const SETTLED: Duration = Duration::from_secs(10);

/// Acaba de atenderse un «Actualizar ahora»: el resultado se enseña sin esperar.
async fn served(activity: &mut watch::Receiver<SyncActivity>) {
    for refreshing in [true, false] {
        if activity
            .wait_for(|activity| activity.refreshing == refreshing)
            .await
            .is_err()
        {
            return std::future::pending().await;
        }
    }
}

/// Más que elementos puede tener una bandeja real.
const MAX_KEYS: usize = 5000;
const MAX_KEY: usize = 600;

fn check_keys(keys: &[String]) -> Result<(), ErrorCodeDto> {
    let fits = keys.len() <= MAX_KEYS && keys.iter().all(|key| key.len() <= MAX_KEY);
    fits.then_some(()).ok_or(ErrorCodeDto::InvalidId)
}

/// Los identificadores llegan como texto.
pub fn parse_id(text: &str) -> Result<u64, ErrorCodeDto> {
    Some(text)
        .filter(|text| text.bytes().all(|byte| byte.is_ascii_digit()))
        .and_then(|text| text.parse().ok())
        .ok_or(ErrorCodeDto::InvalidId)
}
