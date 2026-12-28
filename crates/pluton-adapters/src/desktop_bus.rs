//! Lo que se pregunta al escritorio por D-Bus: el esquema de color (portal) y si hay dónde poner un icono de bandeja.
//! Nada de esto es imprescindible: sin bus, sin portal o sin respuesta a tiempo se contesta «no».

use std::future::{Future, poll_fn};
use std::pin::Pin;
use std::time::Duration;

use pluton_domain::preferences::ColorScheme;
use zbus::export::futures_core::Stream;
use zbus::proxy::SignalStream;
use zbus::{Connection, Proxy};
use zbus::{OwnedVariant, Variant};

const TIMEOUT: Duration = Duration::from_secs(1);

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

async fn next(stream: &mut SignalStream<'_>) -> Option<zbus::Message> {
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

async fn read_scheme(portal: &Proxy<'_>) -> Option<ColorScheme> {
    let body = (APPEARANCE, COLOR_SCHEME);
    let value: OwnedVariant = match within(portal.call("ReadOne", &body)).await {
        Some(value) => value,
        // Portales anteriores a `ReadOne`.
        None => within(portal.call("Read", &body)).await?,
    };
    scheme(&value)
}

/// El esquema que pide el escritorio ahora, o `None` si no se sabe o no pide ninguno.
pub async fn color_scheme(bus: &Connection) -> Option<ColorScheme> {
    read_scheme(&portal(bus).await?).await
}

/// Entrega el esquema actual y cada cambio. Solo vuelve si no hay a quién escuchar.
pub async fn follow_color_scheme(bus: &Connection, on_change: impl Fn(Option<ColorScheme>)) {
    let Some(portal) = portal(bus).await else {
        return;
    };
    // Suscribirse antes de leer: lo que cambie entre medias no se pierde.
    let Some(mut changes) = within(portal.receive_signal("SettingChanged")).await else {
        return;
    };
    on_change(read_scheme(&portal).await);
    while let Some(message) = next(&mut changes).await {
        let body = message.body();
        let Ok((namespace, key, value)) = body.deserialize::<(&str, &str, Variant<'_>)>() else {
            continue;
        };
        if namespace == APPEARANCE && key == COLOR_SCHEME {
            on_change(scheme(&value));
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

#[cfg(test)]
mod tests;
