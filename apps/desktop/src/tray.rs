//! El icono de la bandeja: color y forma según el núcleo, un menú y qué pasa al cerrar la ventana. Se actualiza con
//! los avisos del núcleo; solo hay un temporizador para cuando los datos pasen a estar caducados.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::time::Duration;

use pluton_adapters::desktop_bus;
use pluton_contract::{ErrorCodeDto, IconColorDto, TodayReportDto, views};
use pluton_domain::preferences::Language;
use tauri::image::Image;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{TrayIcon, TrayIconBuilder};
use tauri::{AppHandle, Manager, Wry};
use tokio::sync::{Notify, oneshot, watch};
use tokio::time::Instant;

use crate::session::Session;
use crate::settings::Desktop;

/// Al iniciar sesión la bandeja puede tardar en existir; pasado esto, la ventana se enseña.
const WAIT_FOR_HOST: Duration = Duration::from_secs(10);
/// Lo que se espera a que vuelva una bandeja que ha desaparecido antes de enseñar la ventana.
const HOST_GRACE: Duration = Duration::from_secs(5);
/// Con la pantalla bloqueada no se enseña nada: se vuelve a mirar más tarde.
const LOCKED_RECHECK: Duration = Duration::from_secs(30);
/// Tope entre revisiones: el temporizador no avanza con el equipo suspendido.
const MAX_WAIT: Duration = Duration::from_mins(5);
/// Lado del icono, en píxeles.
const SIDE: u16 = 32;
const SIZE: u32 = SIDE as u32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Ok,
    /// Hay elementos en «Hoy», ninguno urgente.
    Attention,
    Urgent,
    /// Datos incompletos, caducados o con fallos.
    Incomplete,
    /// La configuración no se puede usar.
    Config,
    Unavailable,
}

pub fn status(report: Result<&TodayReportDto, ErrorCodeDto>) -> Status {
    match report {
        Ok(report) => match report.icon {
            IconColorDto::Red => Status::Urgent,
            IconColorDto::Yellow if report.items.is_empty() => Status::Incomplete,
            IconColorDto::Yellow => Status::Attention,
            IconColorDto::Green => Status::Ok,
        },
        Err(ErrorCodeDto::Config) => Status::Config,
        Err(_) => Status::Unavailable,
    }
}

/// Cuánto falta para que lo que hoy está verde deje de estarlo solo por viejo.
pub fn until_stale(report: &TodayReportDto) -> Duration {
    let left = report
        .data
        .updated_at
        .map(|at| at + views::STALE_SECS - report.data.generated_at + 1)
        .and_then(|left| u64::try_from(left).ok())
        .filter(|&left| left > 0);
    left.map_or(MAX_WAIT, |left| Duration::from_secs(left).min(MAX_WAIT))
}

/// Forma distinta para cada color, con un signo dentro: círculo con marca (bien), triángulo (`!` si hay algo que
/// revisar; puntos suspensivos si no se sabe) y cuadrado con aspa (urgente).
pub fn pixels(status: Status) -> Vec<u8> {
    const GREEN: [u8; 3] = [0x3d, 0xb8, 0x6f];
    const YELLOW: [u8; 3] = [0xf2, 0xc0, 0x37];
    const RED: [u8; 3] = [0xe5, 0x48, 0x4d];
    const DARK: [u8; 3] = [0x14, 0x14, 0x14];
    const LIGHT: [u8; 3] = [0xff, 0xff, 0xff];

    // Si el punto toca el trazo que va de `from` a `to`.
    let near = |across: f32, down: f32, from: (f32, f32), to: (f32, f32)| {
        let (run, rise) = (to.0 - from.0, to.1 - from.1);
        let length = (run * run + rise * rise).max(f32::EPSILON);
        let along = (((across - from.0) * run + (down - from.1) * rise) / length).clamp(0.0, 1.0);
        (across - from.0 - along * run).hypot(down - from.1 - along * rise) <= 2.2
    };
    let mut rgba = Vec::with_capacity(usize::from(SIDE) * usize::from(SIDE) * 4);
    for row in 0..SIDE {
        for column in 0..SIDE {
            let (across, down) = (f32::from(column) + 0.5, f32::from(row) + 0.5);
            let (inside, colour, mark, ink) = match status {
                Status::Ok => (
                    (across - 16.0).hypot(down - 16.0) <= 15.0,
                    GREEN,
                    near(across, down, (9.0, 17.0), (14.0, 22.0))
                        || near(across, down, (14.0, 22.0), (23.0, 11.0)),
                    LIGHT,
                ),
                Status::Urgent => (
                    (1.0..=31.0).contains(&across) && (1.0..=31.0).contains(&down),
                    RED,
                    near(across, down, (10.0, 10.0), (22.0, 22.0))
                        || near(across, down, (22.0, 10.0), (10.0, 22.0)),
                    LIGHT,
                ),
                other => {
                    let triangle = (2.0..=30.0).contains(&down)
                        && (across - 16.0).abs() <= (down - 2.0) * 0.56;
                    let mark = if other == Status::Attention {
                        near(across, down, (16.0, 12.0), (16.0, 20.0))
                            || near(across, down, (16.0, 26.0), (16.0, 26.0))
                    } else {
                        // Puntos suspensivos: se leen a este tamaño mejor que un interrogante.
                        [10.5, 16.0, 21.5]
                            .iter()
                            .any(|&at| near(across, down, (at, 23.0), (at, 23.0)))
                    };
                    (triangle, YELLOW, mark, DARK)
                }
            };
            let [red, green, blue] = if mark { ink } else { colour };
            rgba.extend([red, green, blue, if inside { 0xff } else { 0 }]);
        }
    }
    rgba
}

pub struct Texts {
    pub status: String,
    pub open: String,
    pub quit: String,
}

/// Los textos salen de los mismos archivos de traducción que la interfaz. Lo pospuesto no cambia el icono, pero el
/// estado lo dice.
pub fn texts(language: Language, status: Status, postponed: u32) -> Texts {
    let file = match language {
        Language::Spanish => include_str!("../../../ui/src/locales/es.json"),
        Language::English => include_str!("../../../ui/src/locales/en.json"),
    };
    let all: serde_json::Value = serde_json::from_str(file).unwrap_or_default();
    let text = |group: &str, key: &str| all["tray"][group][key].as_str().unwrap_or(key).to_owned();
    let key = match status {
        Status::Ok => "ok",
        Status::Attention => "attention",
        Status::Urgent => "urgent",
        Status::Incomplete => "incomplete",
        Status::Config => "config",
        Status::Unavailable => "unavailable",
    };
    let mut state = text("status", key);
    if postponed > 0 {
        let form = if postponed == 1 {
            "postponed_one"
        } else {
            "postponed_other"
        };
        let note = text("status", form).replace("{{count}}", &postponed.to_string());
        state = format!("{state} · {note}");
    }
    Texts {
        status: state,
        open: text("menu", "open"),
        quit: text("menu", "quit"),
    }
}

/// Cuándo enseñar la ventana porque no queda icono desde el que abrirla.
#[derive(Debug, Default)]
pub struct Rescue {
    at: Option<Instant>,
}

impl Rescue {
    pub fn new(start_hidden: bool, now: Instant) -> Self {
        Self {
            at: start_hidden.then(|| now + WAIT_FOR_HOST),
        }
    }

    /// Lo que se sabe de la bandeja ahora. `hopeless`: no la habrá.
    pub fn tray(&mut self, ready: bool, changed: bool, hopeless: bool, now: Instant) {
        if ready {
            self.at = None;
        } else if changed {
            self.at = Some(now + HOST_GRACE);
        } else if hopeless && self.at.is_some() {
            self.at = Some(now);
        }
    }

    pub fn deadline(&self) -> Option<Instant> {
        self.at
    }

    pub fn due(&self, now: Instant) -> bool {
        self.at.is_some_and(|at| at <= now)
    }

    /// Con la pantalla bloqueada se aplaza; si no, queda hecho.
    pub fn surface(&mut self, locked: bool, now: Instant) -> bool {
        self.at = locked.then(|| now + LOCKED_RECHECK);
        !locked
    }
}

struct Tray {
    icon: TrayIcon,
    status: MenuItem<Wry>,
    open: MenuItem<Wry>,
    quit: MenuItem<Wry>,
    shown: Option<(Status, Language, u32)>,
}

impl Tray {
    fn build(app: &AppHandle) -> tauri::Result<Self> {
        let status = MenuItem::with_id(app, "status", "", false, None::<&str>)?;
        let open = MenuItem::with_id(app, "open", "", true, None::<&str>)?;
        let quit = MenuItem::with_id(app, "quit", "", true, None::<&str>)?;
        let separator = PredefinedMenuItem::separator(app)?;
        let menu = Menu::with_items(app, &[&status, &separator, &open, &quit])?;
        let icon = TrayIconBuilder::with_id("main")
            .icon(Image::new_owned(pixels(Status::Unavailable), SIZE, SIZE))
            .menu(&menu)
            .on_menu_event(|app, event| match event.id().as_ref() {
                "open" => crate::show_main_window(app),
                "quit" => app.exit(0),
                _ => {}
            })
            .build(app)?;
        Ok(Self {
            icon,
            status,
            open,
            quit,
            shown: None,
        })
    }

    fn show(&mut self, status: Status, language: Language, postponed: u32) {
        if self.shown == Some((status, language, postponed)) {
            return;
        }
        let texts = texts(language, status, postponed);
        let shown = self
            .icon
            .set_icon(Some(Image::new_owned(pixels(status), SIZE, SIZE)))
            .and_then(|()| self.status.set_text(&texts.status))
            .and_then(|()| self.open.set_text(&texts.open))
            .and_then(|()| self.quit.set_text(&texts.quit));
        match shown {
            Ok(()) => self.shown = Some((status, language, postponed)),
            Err(error) => tracing::warn!(%error, "the tray icon could not be updated"),
        }
    }
}

/// En el hilo principal. Sin la biblioteca de `AppIndicator`, quien la carga entra en pánico: la aplicación sigue
/// sin icono.
async fn create(app: &AppHandle) -> Option<Tray> {
    let (send, built) = oneshot::channel();
    let handle = app.clone();
    app.run_on_main_thread(move || {
        let tray = catch_unwind(AssertUnwindSafe(|| Tray::build(&handle)));
        let tray = tray.ok().and_then(Result::ok);
        if send.send(tray).is_err() {
            tracing::warn!("nobody was waiting for the tray icon");
        }
    })
    .ok()?;
    let tray = built.await.ok().flatten();
    if tray.is_none() {
        tracing::warn!("there is no tray icon: AppIndicator is missing or failed");
    }
    tray
}

/// Mantiene el icono mientras viva la aplicación. Con `start_hidden`, si no aparece una bandeja se enseña la ventana.
pub async fn run(app: AppHandle, refresh: Arc<Notify>, start_hidden: bool) {
    let session = Arc::clone(app.state::<Arc<Session>>().inner());
    let desktop = Arc::clone(app.state::<Arc<Desktop>>().inner());
    let (send, mut host) = watch::channel(false);
    // En su propia tarea: mientras se busca el bus, la ventana se puede rescatar igual.
    let (found, mut search) = watch::channel(None);
    tauri::async_runtime::spawn(async move {
        desktop_bus::follow_tray(found, |available| {
            send.send_replace(available);
        })
        .await;
    });
    let mut watching = true;
    let mut searching = true;
    let mut rescue = Rescue::new(start_hidden, Instant::now());
    let mut tray: Option<Tray> = None;
    // Sin biblioteca de bandeja no se vuelve a intentar.
    let mut failed = false;
    loop {
        let bus = search.borrow_and_update().clone();
        let mut unsupported = failed || matches!(bus, Some(None));
        let bus = bus.flatten();
        let available = *host.borrow_and_update();
        if available && tray.is_none() && !unsupported {
            tray = create(&app).await;
            failed = tray.is_none();
            unsupported |= failed;
        }
        let ready = available && tray.is_some();
        let changed = desktop.set_tray_ready(ready);
        rescue.tray(ready, changed, unsupported, Instant::now());
        if rescue.due(Instant::now()) {
            let locked = match &bus {
                Some(bus) => desktop_bus::screen_locked(bus).await,
                None => false,
            };
            // Sin icono, una ventana oculta no tendría forma de volver.
            if rescue.surface(locked, Instant::now()) && is_hidden(&app) {
                crate::show_main_window(&app);
            }
        }
        if changed {
            session.changed();
        }
        let mut wait = MAX_WAIT;
        if let Some(tray) = &mut tray {
            let report = match session.ready() {
                Some(Ok(running)) => running.backend.today().await,
                Some(Err(code)) => Err(code),
                None => Err(ErrorCodeDto::Internal),
            };
            if let Ok(report) = &report {
                wait = until_stale(report);
            }
            let postponed = report.as_ref().map_or(0, |report| report.postponed_count);
            let status = status(report.as_ref().map_err(|&code| code));
            tray.show(status, desktop.preferences().language, postponed);
        }
        let surface = rescue.deadline();
        tokio::select! {
            changed = host.changed(), if watching => watching = changed.is_ok(),
            changed = search.changed(), if searching => searching = changed.is_ok(),
            () = refresh.notified() => {}
            () = tokio::time::sleep_until(surface.unwrap_or_else(Instant::now)), if surface.is_some() => {}
            () = tokio::time::sleep(wait) => {}
        }
    }
}

/// Soltada también cuenta: hay que poder volver a ella.
fn is_hidden(app: &AppHandle) -> bool {
    app.get_webview_window("main")
        .is_none_or(|window| matches!(window.is_visible(), Ok(false)))
}

#[cfg(test)]
mod tests;
