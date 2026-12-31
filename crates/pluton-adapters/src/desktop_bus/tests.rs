//! Un D-Bus privado con un portal y una bandeja falsos: nada del escritorio real.

use std::fs;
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
    NOTIFICATIONS, NOTIFICATIONS_PATH, Notifications, PORTAL, PORTAL_PATH, Patience, SETTINGS,
    WATCHER, WATCHER_PATH, color_scheme, follow, follow_color_scheme, follow_tray_host,
    follow_tray_with, retrying, screen_locked, tray_host_available,
};

/// Un bus sin servicios que arranquen solos: con la configuración del sistema, preguntar por el portal activaría el
/// de verdad.
const BUS_CONFIG: &str = r#"<busconfig>
  <type>session</type>
  <listen>unix:tmpdir=/tmp</listen>
  <policy context="default">
    <allow send_destination="*" eavesdrop="true"/>
    <allow eavesdrop="true"/>
    <allow own="*"/>
  </policy>
</busconfig>"#;

struct Bus {
    daemon: Child,
    address: String,
}

impl Bus {
    fn start() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let config = std::env::temp_dir().join(format!(
            "pluton-bus-test-{}-{}.conf",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::write(&config, BUS_CONFIG).unwrap();
        let mut daemon = Command::new("dbus-daemon")
            .arg("--config-file")
            .arg(&config)
            .args(["--nofork", "--print-address"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("dbus-daemon is needed for these tests");
        let mut address = String::new();
        BufReader::new(daemon.stdout.take().unwrap())
            .read_line(&mut address)
            .unwrap();
        // Ya ha arrancado: la configuración no se vuelve a leer.
        fs::remove_file(config).unwrap();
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
async fn the_tray_is_followed_although_the_bus_answers_late() {
    let bus = Bus::start();
    let service = bus.connect().await;
    let registered = Arc::new(AtomicBool::new(true));
    service
        .object_server()
        .at(WATCHER_PATH, Watcher(registered))
        .await
        .unwrap();
    service.request_name(WATCHER).await.unwrap();
    // El primer intento no encuentra el bus.
    let mut answers = vec![Some(bus.connect().await), None];
    let (found, search) = tokio::sync::watch::channel(None);
    let (send, mut seen) = mpsc::channel(8);
    let following = tokio::spawn(async move {
        follow_tray_with(
            move || std::future::ready(answers.pop().flatten()),
            &[Duration::from_millis(1)],
            found,
            |available| send.try_send(available).unwrap(),
        )
        .await;
    });

    assert!(received(&mut seen).await);
    assert!(search.borrow().as_ref().is_some_and(Option::is_some));
    following.abort();
}

#[tokio::test]
async fn a_bus_that_never_answers_is_given_up() {
    let (found, search) = tokio::sync::watch::channel(None);
    follow_tray_with(
        || std::future::ready(None),
        &[Duration::from_millis(1)],
        found,
        |_| panic!("there is nothing to follow"),
    )
    .await;

    assert!(search.borrow().as_ref().is_some_and(Option::is_none));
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

/// Esperas cortas: las respuestas del bus privado llegan en milisegundos.
const QUICK: Patience = Patience {
    limit: Duration::from_millis(200),
    waits: &[Duration::from_millis(10), Duration::from_millis(20)],
};

/// Un portal que deja sin contestar las primeras `silent` lecturas, como al iniciar sesión.
struct SlowPortal {
    reads: Arc<AtomicU32>,
    silent: u32,
    value: u32,
}

#[interface(name = "org.freedesktop.portal.Settings")]
impl SlowPortal {
    async fn read_one(&self, namespace: String, key: String) -> zbus::fdo::Result<OwnedVariant> {
        expected(&namespace, &key)?;
        if self.reads.fetch_add(1, Ordering::SeqCst) < self.silent {
            std::future::pending::<()>().await;
        }
        Ok(OwnedVariant::from(self.value))
    }
}

async fn slow_portal(bus: &Bus, reads: &Arc<AtomicU32>, silent: u32, value: u32) -> Connection {
    let connection = bus.connect().await;
    let service = SlowPortal {
        reads: Arc::clone(reads),
        silent,
        value,
    };
    connection
        .object_server()
        .at(PORTAL_PATH, service)
        .await
        .unwrap();
    connection.request_name(PORTAL).await.unwrap();
    connection
}

fn following(
    client: Connection,
) -> (
    tokio::task::JoinHandle<()>,
    mpsc::Receiver<Option<ColorScheme>>,
) {
    let (send, seen) = mpsc::channel(8);
    let task = tokio::spawn(async move {
        follow(&client, QUICK, |scheme| send.try_send(scheme).unwrap()).await;
    });
    (task, seen)
}

/// Margen de sobra para que se agoten las lecturas y las esperas de [`QUICK`].
async fn quiet() {
    tokio::time::sleep(Duration::from_secs(1)).await;
}

#[tokio::test]
async fn a_slow_portal_is_asked_again() {
    let bus = Bus::start();
    let reads = Arc::new(AtomicU32::new(0));
    let _service = slow_portal(&bus, &reads, 1, 2).await;
    let (task, mut seen) = following(bus.connect().await);

    // Lo primero que llega es el valor: la lectura agotada no se presenta como «sin preferencia».
    assert_eq!(received(&mut seen).await, Some(ColorScheme::Light));
    task.abort();
}

#[tokio::test]
async fn a_portal_that_never_answers_is_not_polled_for_ever() {
    let bus = Bus::start();
    let reads = Arc::new(AtomicU32::new(0));
    let _service = slow_portal(&bus, &reads, u32::MAX, 2).await;
    let (task, mut seen) = following(bus.connect().await);

    quiet().await;
    let asked = reads.load(Ordering::SeqCst);
    quiet().await;

    assert_eq!(asked, 3);
    assert_eq!(reads.load(Ordering::SeqCst), asked);
    assert!(seen.try_recv().is_err());
    task.abort();
}

#[tokio::test]
async fn follows_a_portal_that_appears_later_and_restarts() {
    let bus = Bus::start();
    let reads = Arc::new(AtomicU32::new(0));
    let (task, mut seen) = following(bus.connect().await);
    quiet().await;
    assert!(seen.try_recv().is_err());

    let first = slow_portal(&bus, &reads, 0, 1).await;
    assert_eq!(received(&mut seen).await, Some(ColorScheme::Dark));

    // Se reinicia y tarda en contestar más de lo que se insiste: se conserva el valor bueno.
    first.close().await.unwrap();
    let mute = slow_portal(&bus, &Arc::new(AtomicU32::new(0)), u32::MAX, 0).await;
    quiet().await;
    assert!(seen.try_recv().is_err());

    mute.close().await.unwrap();
    let _again = slow_portal(&bus, &reads, 0, 2).await;
    assert_eq!(received(&mut seen).await, Some(ColorScheme::Light));
    task.abort();
}

#[tokio::test(start_paused = true)]
async fn retries_with_growing_waits_and_gives_up() {
    let waits = [Duration::from_secs(1), Duration::from_secs(5)];
    let started = tokio::time::Instant::now();
    let mut at = Vec::new();

    let found: Option<()> = retrying(&waits, || {
        at.push(started.elapsed().as_secs());
        std::future::ready(None)
    })
    .await;

    assert_eq!(found, None);
    assert_eq!(at, [0, 1, 6]);
}

/// Un servicio de avisos falso: apunta lo que le llega.
struct FakeNotifications(mpsc::Sender<(String, String, Vec<String>)>);

#[expect(
    clippy::needless_pass_by_value,
    reason = "la firma de la interfaz D-Bus"
)]
#[interface(name = "org.freedesktop.Notifications")]
impl FakeNotifications {
    #[expect(clippy::too_many_arguments, reason = "la firma de la interfaz D-Bus")]
    fn notify(
        &self,
        app: &str,
        replaces: u32,
        icon: &str,
        summary: String,
        body: String,
        actions: Vec<String>,
        hints: std::collections::HashMap<String, OwnedVariant>,
        timeout: i32,
    ) -> u32 {
        let _ = (app, replaces, icon, timeout);
        assert!(hints.contains_key("desktop-entry"));
        self.0.try_send((summary, body, actions)).unwrap();
        7
    }
}

#[tokio::test]
async fn sends_plain_text_and_follows_the_click() {
    let bus = Bus::start();
    let (send, mut got) = mpsc::channel(8);
    let service = bus.connect().await;
    service
        .object_server()
        .at(NOTIFICATIONS_PATH, FakeNotifications(send))
        .await
        .unwrap();
    service.request_name(NOTIFICATIONS).await.unwrap();
    let notifications = Notifications::new(&bus.connect().await).await.unwrap();

    let id = notifications.send("Title", "a <b> & c\nd", "Open").await;

    assert_eq!(id, Some(7));
    let (summary, body, actions) = received(&mut got).await;
    assert_eq!(summary, "Title");
    assert_eq!(body, "a &lt;b&gt; &amp; c\nd");
    assert_eq!(actions, ["default", "Open"]);

    let (clicked, mut seen) = mpsc::channel(8);
    let listener = notifications.clone();
    let following = tokio::spawn(async move {
        listener
            .follow_clicks(|id| clicked.try_send(id).unwrap())
            .await;
    });
    tokio::time::sleep(Duration::from_millis(200)).await;
    for (id, action) in [(9_u32, "other"), (7, "default")] {
        service
            .emit_signal(
                None::<&str>,
                NOTIFICATIONS_PATH,
                NOTIFICATIONS,
                "ActionInvoked",
                &(id, action),
            )
            .await
            .unwrap();
    }
    assert_eq!(received(&mut seen).await, 7);
    following.abort();
}

#[tokio::test]
async fn without_a_notification_service_nothing_is_sent() {
    let bus = Bus::start();
    let notifications = Notifications::new(&bus.connect().await).await.unwrap();

    assert_eq!(notifications.send("Title", "Body", "Open").await, None);
}

/// Contesta como un portal: con la carpeta elegida o diciendo que se ha cerrado.
struct Chooser {
    code: u32,
}

#[interface(name = "org.freedesktop.portal.FileChooser")]
impl Chooser {
    async fn open_file(
        &self,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: zbus::message::Header<'_>,
        parent: &str,
        title: &str,
        options: std::collections::HashMap<String, OwnedVariant>,
    ) -> zbus::fdo::Result<zbus::OwnedObjectPath> {
        assert_eq!((parent, title), ("", "Elige"));
        assert_eq!(bool::try_from(&options["directory"]), Ok(true));
        let token: &str = (&options["handle_token"]).try_into().unwrap();
        let sender = header
            .sender()
            .unwrap()
            .trim_start_matches(':')
            .replace('.', "_");
        let path = format!("{PORTAL_PATH}/request/{sender}/{token}");
        let uris = Variant::from(vec!["file:///srv/code%20here".to_owned()]);
        let results = std::collections::HashMap::from([("uris", uris)]);
        connection
            .emit_signal(
                None::<&str>,
                path.as_str(),
                "org.freedesktop.portal.Request",
                "Response",
                &(self.code, results),
            )
            .await
            .unwrap();
        Ok(zbus::OwnedObjectPath::try_from(path).unwrap())
    }
}

#[tokio::test]
async fn the_folder_picker_answers_the_chosen_folder_or_nothing() {
    for (code, expected) in [(0, Some("/srv/code here")), (1, None)] {
        let bus = Bus::start();
        let service = bus.connect().await;
        service
            .object_server()
            .at(PORTAL_PATH, Chooser { code })
            .await
            .unwrap();
        service.request_name(PORTAL).await.unwrap();

        let picked = super::pick(&bus.connect().await, "Elige", super::Pick::Folder).await;

        assert_eq!(picked, Ok(expected.map(std::path::PathBuf::from)));
    }
}

#[tokio::test]
async fn without_portal_there_is_no_folder_picker() {
    let bus = Bus::start();

    let picked = super::pick(&bus.connect().await, "Elige", super::Pick::Folder).await;

    assert_eq!(picked, Err(super::NoPicker));
}
