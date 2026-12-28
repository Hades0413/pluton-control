//! Un D-Bus privado con un portal y una bandeja falsos: nada del escritorio real.

use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::Duration;

use pluton_domain::preferences::ColorScheme;
use tokio::sync::mpsc;
use zbus::{Connection, connection, interface};
use zbus::{OwnedVariant, Variant};

use super::{
    PORTAL, PORTAL_PATH, SETTINGS, WATCHER, WATCHER_PATH, color_scheme, follow_color_scheme,
    follow_tray_host, screen_locked, tray_host_available,
};

struct Bus {
    daemon: Child,
    address: String,
}

impl Bus {
    fn start() -> Self {
        let mut daemon = Command::new("dbus-daemon")
            .args(["--session", "--nofork", "--print-address"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("dbus-daemon is needed for these tests");
        let mut address = String::new();
        BufReader::new(daemon.stdout.take().unwrap())
            .read_line(&mut address)
            .unwrap();
        Self {
            daemon,
            address: address.trim().to_owned(),
        }
    }

    async fn connect(&self) -> Connection {
        connection::Builder::address(self.address.as_str())
            .build()
            .await
            .unwrap()
    }
}

impl Drop for Bus {
    fn drop(&mut self) {
        self.daemon.kill().ok();
        self.daemon.wait().ok();
    }
}

/// El portal falso solo conoce la clave que se le debe pedir.
fn expected(namespace: &str, key: &str) -> zbus::fdo::Result<()> {
    if (namespace, key) == ("org.freedesktop.appearance", "color-scheme") {
        Ok(())
    } else {
        Err(zbus::fdo::Error::InvalidArgs(format!("{namespace} {key}")))
    }
}

struct Portal {
    value: Arc<AtomicU32>,
    /// Como los portales antiguos, sin `ReadOne`.
    old: bool,
}

#[interface(name = "org.freedesktop.portal.Settings")]
impl Portal {
    fn read_one(&self, namespace: &str, key: &str) -> zbus::fdo::Result<OwnedVariant> {
        expected(namespace, key)?;
        if self.old {
            return Err(zbus::fdo::Error::UnknownMethod("ReadOne".to_owned()));
        }
        Ok(OwnedVariant::from(self.value.load(Ordering::SeqCst)))
    }

    fn read(&self, namespace: &str, key: &str) -> zbus::fdo::Result<OwnedVariant> {
        expected(namespace, key)?;
        let inner = Variant::Variant(Box::new(Variant::U32(self.value.load(Ordering::SeqCst))));
        Ok(OwnedVariant::try_from(inner).unwrap())
    }
}

async fn portal(bus: &Bus, value: &Arc<AtomicU32>, old: bool) -> Connection {
    let connection = bus.connect().await;
    let service = Portal {
        value: Arc::clone(value),
        old,
    };
    connection
        .object_server()
        .at(PORTAL_PATH, service)
        .await
        .unwrap();
    connection.request_name(PORTAL).await.unwrap();
    connection
}

async fn received<T>(channel: &mut mpsc::Receiver<T>) -> T {
    tokio::time::timeout(Duration::from_secs(5), channel.recv())
        .await
        .expect("no change arrived")
        .unwrap()
}

#[tokio::test]
async fn reads_the_scheme_and_follows_changes() {
    let bus = Bus::start();
    let value = Arc::new(AtomicU32::new(1));
    let service = portal(&bus, &value, false).await;
    let client = bus.connect().await;
    assert_eq!(color_scheme(&client).await, Some(ColorScheme::Dark));

    let (send, mut seen) = mpsc::channel(8);
    let following = tokio::spawn(async move {
        follow_color_scheme(&client, |scheme| send.try_send(scheme).unwrap()).await;
    });
    assert_eq!(received(&mut seen).await, Some(ColorScheme::Dark));

    for (number, expected) in [(2, Some(ColorScheme::Light)), (0, None)] {
        service
            .emit_signal(
                None::<&str>,
                PORTAL_PATH,
                SETTINGS,
                "SettingChanged",
                &(
                    "org.freedesktop.appearance",
                    "color-scheme",
                    Variant::U32(number),
                ),
            )
            .await
            .unwrap();
        assert_eq!(received(&mut seen).await, expected);
    }
    following.abort();
}

#[tokio::test]
async fn understands_an_old_portal() {
    let bus = Bus::start();
    let _service = portal(&bus, &Arc::new(AtomicU32::new(2)), true).await;

    assert_eq!(
        color_scheme(&bus.connect().await).await,
        Some(ColorScheme::Light)
    );
}

struct Watcher(Arc<AtomicBool>);

#[interface(name = "org.kde.StatusNotifierWatcher")]
impl Watcher {
    #[zbus(property)]
    fn is_status_notifier_host_registered(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

struct ScreenSaver;

#[interface(name = "org.gnome.ScreenSaver")]
impl ScreenSaver {
    #[expect(clippy::unused_self, reason = "la firma de la interfaz D-Bus")]
    fn get_active(&self) -> bool {
        true
    }
}

#[tokio::test]
async fn notices_a_locked_screen() {
    let bus = Bus::start();
    let client = bus.connect().await;
    assert!(!screen_locked(&client).await);
    let service = bus.connect().await;
    service
        .object_server()
        .at("/org/gnome/ScreenSaver", ScreenSaver)
        .await
        .unwrap();
    service.request_name("org.gnome.ScreenSaver").await.unwrap();

    assert!(screen_locked(&client).await);
}

#[tokio::test]
async fn without_portal_or_tray_the_answer_is_no() {
    let bus = Bus::start();
    let client = bus.connect().await;

    assert_eq!(color_scheme(&client).await, None);
    assert!(!tray_host_available(&client).await);
}

#[tokio::test]
async fn notices_the_tray_appearing_and_disappearing() {
    let bus = Bus::start();
    let client = bus.connect().await;
    let (send, mut seen) = mpsc::channel(8);
    let following = tokio::spawn(async move {
        follow_tray_host(&client, |available| send.try_send(available).unwrap()).await;
    });
    assert!(!received(&mut seen).await);

    let service = bus.connect().await;
    let registered = Arc::new(AtomicBool::new(true));
    service
        .object_server()
        .at(WATCHER_PATH, Watcher(Arc::clone(&registered)))
        .await
        .unwrap();
    service.request_name(WATCHER).await.unwrap();
    assert!(received(&mut seen).await);

    registered.store(false, Ordering::SeqCst);
    service
        .emit_signal(
            None::<&str>,
            WATCHER_PATH,
            WATCHER,
            "StatusNotifierHostUnregistered",
            &(),
        )
        .await
        .unwrap();
    assert!(!received(&mut seen).await);

    registered.store(true, Ordering::SeqCst);
    service
        .emit_signal(
            None::<&str>,
            WATCHER_PATH,
            WATCHER,
            "StatusNotifierHostRegistered",
            &(),
        )
        .await
        .unwrap();
    assert!(received(&mut seen).await);

    service.close().await.unwrap();
    assert!(!received(&mut seen).await);
    following.abort();
}
