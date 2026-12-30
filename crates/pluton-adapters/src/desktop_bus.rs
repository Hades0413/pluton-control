//! Lo que se habla con el escritorio por D-Bus: el esquema de color (portal), si hay dónde poner un icono de bandeja
//! y los avisos.
//! Nada de esto es imprescindible: sin bus, sin portal o sin respuesta a tiempo se contesta «no».

use std::collections::HashMap;
use std::future::{Future, poll_fn};
use std::pin::{Pin, pin};
use std::time::Duration;

use pluton_domain::preferences::ColorScheme;
use tokio::sync::watch;
use zbus::export::futures_core::Stream;
use zbus::proxy::{OwnerChangedStream, SignalStream};
use zbus::{Connection, Proxy};
use zbus::{OwnedVariant, Variant};

mod files;

pub use files::{NoPicker, pick_folder};

const TIMEOUT: Duration = Duration::from_secs(1);

/// Cuánto se insiste cuando nadie espera la respuesta: al iniciar sesión, el bus y el portal pueden tardar.
#[derive(Clone, Copy)]
struct Patience {
    /// Lo que se espera cada respuesta.
    limit: Duration,
    /// Esperas entre intentos. Al agotarlas se deja de insistir: no hay sondeo permanente.
    waits: &'static [Duration],
}

const FOLLOWING: Patience = Patience {
    limit: Duration::from_secs(10),
    waits: &[
        Duration::from_secs(1),
        Duration::from_secs(2),
        Duration::from_secs(4),
        Duration::from_secs(8),
        Duration::from_secs(16),
        Duration::from_secs(32),
        Duration::from_mins(1),
    ],
};

const PORTAL: &str = "org.freedesktop.portal.Desktop";
const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";
const SETTINGS: &str = "org.freedesktop.portal.Settings";
const APPEARANCE: &str = "org.freedesktop.appearance";
const COLOR_SCHEME: &str = "color-scheme";

const SCREEN_SAVERS: [(&str, &str); 2] = [
    ("org.gnome.ScreenSaver", "/org/gnome/ScreenSaver"),
    (
        "org.freedesktop.ScreenSaver",
        "/org/freedesktop/ScreenSaver",
    ),
];

const WATCHER: &str = "org.kde.StatusNotifierWatcher";
const WATCHER_PATH: &str = "/StatusNotifierWatcher";

async fn within<T>(work: impl Future<Output = zbus::Result<T>>) -> Option<T> {
    tokio::time::timeout(TIMEOUT, work).await.ok()?.ok()
}

/// El bus de la sesión, si lo hay.
pub async fn session_bus() -> Option<Connection> {
    within(Connection::session()).await
}

/// Repite `attempt`, cada vez más espaciado, hasta que dé algo o se agoten las esperas.
async fn retrying<T, F: Future<Output = Option<T>>>(
    waits: &[Duration],
    mut attempt: impl FnMut() -> F,
) -> Option<T> {
    let mut waits = waits.iter();
    loop {
        if let Some(found) = attempt().await {
            return Some(found);
        }
        tokio::time::sleep(*waits.next()?).await;
    }
}

/// Como [`session_bus`], insistiendo un rato si al principio no responde.
pub async fn session_bus_eventually() -> Option<Connection> {
    retrying(FOLLOWING.waits, session_bus).await
}

/// La búsqueda del bus: `None` mientras se busca; `Some(None)` si no lo habrá.
pub type BusSearch = Option<Option<Connection>>;

/// Busca el bus insistiendo (al iniciar sesión puede no estar todavía), lo deja en `found` y sigue la bandeja.
pub async fn follow_tray(found: watch::Sender<BusSearch>, on_change: impl Fn(bool)) {
    follow_tray_with(session_bus, FOLLOWING.waits, found, on_change).await;
}

async fn follow_tray_with<F: Future<Output = Option<Connection>>>(
    connect: impl FnMut() -> F,
    waits: &[Duration],
    found: watch::Sender<BusSearch>,
    on_change: impl Fn(bool),
) {
    let bus = retrying(waits, connect).await;
    found.send_replace(Some(bus.clone()));
    if let Some(bus) = bus {
        follow_tray_host(&bus, on_change).await;
    }
}

async fn next<S: Stream + Unpin>(stream: &mut S) -> Option<S::Item> {
    poll_fn(|context| Pin::new(&mut *stream).poll_next(context)).await
}

/// 1 es oscuro y 2, claro; 0 y lo demás, sin preferencia. `Read` envuelve el valor una vez más que `ReadOne`.
fn scheme(value: &Variant<'_>) -> Option<ColorScheme> {
    match value {
        Variant::U32(1) => Some(ColorScheme::Dark),
        Variant::U32(2) => Some(ColorScheme::Light),
        Variant::Variant(inner) => scheme(inner),
        _ => None,
    }
}

async fn portal(bus: &Connection) -> Option<Proxy<'static>> {
    within(Proxy::new(bus, PORTAL, PORTAL_PATH, SETTINGS)).await
}

/// Lo que ha dicho el portal, que puede ser «sin preferencia». No contestar es otra cosa.
struct Said(Option<ColorScheme>);

/// `None` si el portal no ha contestado.
async fn read_scheme(portal: &Proxy<'_>, limit: Duration) -> Option<Said> {
    let body = (APPEARANCE, COLOR_SCHEME);
    let asked = tokio::time::timeout(limit, portal.call::<_, _, OwnedVariant>("ReadOne", &body));
    let value = match asked.await.ok()? {
        Ok(value) => value,
        // Portales anteriores a `ReadOne`.
        Err(_) => tokio::time::timeout(limit, portal.call("Read", &body))
            .await
            .ok()?
            .ok()?,
    };
    Some(Said(scheme(&value)))
}

/// El esquema que pide el escritorio ahora, o `None` si no se sabe o no pide ninguno.
pub async fn color_scheme(bus: &Connection) -> Option<ColorScheme> {
    read_scheme(&portal(bus).await?, TIMEOUT).await?.0
}

async fn read_after(portal: &Proxy<'_>, wait: Duration, limit: Duration) -> Option<Said> {
    tokio::time::sleep(wait).await;
    read_scheme(portal, limit).await
}

type Subscription = (
    Proxy<'static>,
    SignalStream<'static>,
    OwnerChangedStream<'static>,
);

/// Los cambios del valor y de quién es el portal. No hace falta que el portal exista todavía.
async fn subscribe(bus: &Connection, limit: Duration) -> Option<Subscription> {
    tokio::time::timeout(limit, async {
        let portal = Proxy::new(bus, PORTAL, PORTAL_PATH, SETTINGS).await.ok()?;
        let changes = portal.receive_signal("SettingChanged").await.ok()?;
        let owners = portal.receive_owner_changed().await.ok()?;
        Some((portal, changes, owners))
    })
    .await
    .ok()
    .flatten()
}

/// El valor de una señal `SettingChanged`, si es del esquema de color.
fn changed_scheme(message: &zbus::Message) -> Option<Said> {
    let body = message.body();
    let (namespace, key, value) = body.deserialize::<(&str, &str, Variant<'_>)>().ok()?;
    (namespace == APPEARANCE && key == COLOR_SCHEME).then(|| Said(scheme(&value)))
}

/// Entrega el esquema actual y cada cambio. Si el portal no contesta, insiste un rato y no entrega nada; vuelve a
/// leer cuando aparece o se reinicia. Solo vuelve si no hay a quién escuchar.
pub async fn follow_color_scheme(bus: &Connection, on_change: impl Fn(Option<ColorScheme>)) {
    follow(bus, FOLLOWING, on_change).await;
}

async fn follow(bus: &Connection, patience: Patience, on_change: impl Fn(Option<ColorScheme>)) {
    let Patience { limit, waits } = patience;
    // Suscribirse antes de leer: lo que cambie entre medias no se pierde.
    let Some((portal, mut changes, mut owners)) = retrying(waits, || subscribe(bus, limit)).await
    else {
        return;
    };
    let mut left = waits.iter();
    let mut read = pin!(read_after(&portal, Duration::ZERO, limit));
    let mut reading = true;
    loop {
        tokio::select! {
            message = next(&mut changes) => {
                let Some(message) = message else { return };
                if let Some(Said(scheme)) = changed_scheme(&message) {
                    // Más reciente que la lectura pendiente.
                    reading = false;
                    on_change(scheme);
                }
            }
            owner = next(&mut owners) => match owner {
                None => return,
                // El portal acaba de aparecer o de reiniciarse.
                Some(Some(_)) => {
                    left = waits.iter();
                    read.set(read_after(&portal, Duration::ZERO, limit));
                    reading = true;
                }
                Some(None) => {}
            },
            answer = &mut read, if reading => match answer {
                Some(Said(scheme)) => {
                    reading = false;
                    on_change(scheme);
                }
                // Sin respuesta se conserva lo que hubiera.
                None => match left.next() {
                    Some(&wait) => read.set(read_after(&portal, wait, limit)),
                    None => reading = false,
                },
            },
        }
    }
}

async fn watcher(bus: &Connection) -> Option<Proxy<'static>> {
    within(Proxy::new(bus, WATCHER, WATCHER_PATH, WATCHER)).await
}

async fn host_registered(bus: &Connection) -> bool {
    let properties = Proxy::new(
        bus,
        WATCHER,
        WATCHER_PATH,
        "org.freedesktop.DBus.Properties",
    );
    let Some(properties) = within(properties).await else {
        return false;
    };
    let body = (WATCHER, "IsStatusNotifierHostRegistered");
    let value: Option<OwnedVariant> = within(properties.call("Get", &body)).await;
    value.is_some_and(|value| matches!(&*value, Variant::Bool(true)))
}

/// Si ahora mismo hay una bandeja que enseñe iconos.
pub async fn tray_host_available(bus: &Connection) -> bool {
    host_registered(bus).await
}

/// Si la pantalla está bloqueada. GNOME descarga entonces las extensiones, y con ellas la bandeja.
pub async fn screen_locked(bus: &Connection) -> bool {
    for (name, path) in SCREEN_SAVERS {
        let Some(saver) = within(Proxy::new(bus, name, path, name)).await else {
            continue;
        };
        if let Some(active) = within(saver.call::<_, _, bool>("GetActive", &())).await {
            return active;
        }
    }
    false
}

/// Entrega si hay bandeja, ahora y cada vez que aparece o desaparece.
pub async fn follow_tray_host(bus: &Connection, on_change: impl Fn(bool)) {
    let Some(watcher) = watcher(bus).await else {
        return on_change(false);
    };
    let subscriptions = (
        within(watcher.receive_owner_changed()).await,
        within(watcher.receive_signal("StatusNotifierHostRegistered")).await,
        within(watcher.receive_signal("StatusNotifierHostUnregistered")).await,
    );
    let (Some(mut owner), Some(mut added), Some(mut removed)) = subscriptions else {
        return on_change(false);
    };
    loop {
        on_change(host_registered(bus).await);
        let changed = tokio::select! {
            changed = poll_fn(|context| Pin::new(&mut owner).poll_next(context)) => changed.is_some(),
            changed = next(&mut added) => changed.is_some(),
            changed = next(&mut removed) => changed.is_some(),
        };
        if !changed {
            return on_change(false);
        }
    }
}

const NOTIFICATIONS: &str = "org.freedesktop.Notifications";
const NOTIFICATIONS_PATH: &str = "/org/freedesktop/Notifications";
/// El nombre del `.desktop`: con él el escritorio agrupa los avisos y deja configurarlos.
const DESKTOP_ENTRY: &str = "Pluton Control";
/// La acción de pulsar el propio aviso.
const DEFAULT_ACTION: &str = "default";

/// El servicio de avisos del escritorio (`org.freedesktop.Notifications`).
#[derive(Clone)]
pub struct Notifications {
    proxy: Proxy<'static>,
}

impl Notifications {
    /// Hace falta que el servicio exista para que [`Self::send`] sirva de algo, no para crearlo.
    pub async fn new(bus: &Connection) -> Option<Self> {
        let proxy = within(Proxy::new(
            bus,
            NOTIFICATIONS,
            NOTIFICATIONS_PATH,
            NOTIFICATIONS,
        ))
        .await?;
        Some(Self { proxy })
    }

    /// Enseña un aviso y devuelve su identificador; `None` si no hay servicio o no contesta. `body` es texto plano:
    /// se escapa lo que el servicio podría tomar por marcado.
    pub async fn send(&self, title: &str, body: &str, open: &str) -> Option<u32> {
        let body = body
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;");
        let hints = HashMap::from([("desktop-entry", Variant::from(DESKTOP_ENTRY))]);
        let actions = [DEFAULT_ACTION, open];
        let notice = (
            "Plutón Control",
            0_u32,
            "pluton-control",
            title,
            body.as_str(),
            actions.as_slice(),
            hints,
            -1_i32,
        );
        within(self.proxy.call("Notify", &notice)).await
    }

    /// Llama a `on_open` con el identificador de cada aviso pulsado, hasta que el bus se cierre.
    pub async fn follow_clicks(&self, on_open: impl Fn(u32)) {
        let Some(mut clicks) = within(self.proxy.receive_signal("ActionInvoked")).await else {
            return;
        };
        while let Some(message) = next(&mut clicks).await {
            if let Ok((id, action)) = message.body().deserialize::<(u32, &str)>()
                && action == DEFAULT_ACTION
            {
                on_open(id);
            }
        }
    }
}

#[cfg(test)]
mod tests;
