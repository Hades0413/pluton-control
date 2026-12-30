//! El binario de verdad. Siempre con HOME y XDG en un directorio temporal, sin las variables del usuario y con un bus
//! D-Bus que no existe: no puede tocar ni la caché ni el llavero reales. Todos los datos son ficticios.

#![expect(
    clippy::unwrap_used,
    reason = "las ayudas de las pruebas fallan igual que las pruebas"
)]

use std::fs::{self, File};
use std::os::unix::net::UnixListener;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use pluton_adapters::SqliteRepository;
use pluton_application::Context;
use pluton_application::ports::DataRepository;
use pluton_domain::access::AccessState;
use pluton_domain::account::{Account, OwnerType};
use pluton_domain::id::{AccountId, RepoId};
use pluton_domain::repo::{Repo, Visibility};

struct Home(PathBuf);

impl Home {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!(
            "home-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::remove_dir_all(&path).ok();
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn cache(&self) -> PathBuf {
        self.0.join("data/pluton-control/cache.db")
    }

    fn pluton(&self, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_pluton"));
        command
            .env_clear()
            .env("HOME", &self.0)
            .env("XDG_DATA_HOME", self.0.join("data"))
            .env("XDG_CONFIG_HOME", self.0.join("config"))
            .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent/bus")
            .args(args)
            .stdin(Stdio::null());
        // Solo para que `cargo llvm-cov` cuente lo que ejecuta el binario.
        if let Some(profile) = std::env::var_os("LLVM_PROFILE_FILE") {
            command.env("LLVM_PROFILE_FILE", profile);
        }
        command
    }

    fn run(&self, args: &[&str]) -> Output {
        self.pluton(args).output().unwrap()
    }

    /// Una cuenta con `repos` repositorios en la caché, sin datos de ellos.
    fn seed(&self, repos: u64) {
        let data = SqliteRepository::open(&self.cache()).unwrap();
        let ctx = Context::local();
        let account = Account {
            id: AccountId(1),
            owner: "example-user".to_owned(),
            owner_type: OwnerType::User,
            expires_at: None,
            access: AccessState::Granted,
        };
        let repos: Vec<Repo> = (0..repos)
            .map(|n| Repo {
                id: RepoId(n + 1),
                account_id: account.id,
                owner: account.owner.clone(),
                name: format!("repository-with-a-long-name-{n}"),
                visibility: Visibility::Private,
                default_branch: "main".to_owned(),
                archived: false,
                fork: false,
                last_activity: None,
            })
            .collect();
        tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap()
            .block_on(async {
                data.save_account(&ctx, &account).await.unwrap();
                data.replace_repos(&ctx, account.id, &repos).await.unwrap();
            });
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

fn text(bytes: &[u8]) -> &str {
    std::str::from_utf8(bytes).unwrap()
}

#[test]
fn version_and_help_do_not_touch_the_cache() {
    let home = Home::new();

    let version = home.run(&["--version"]);
    let help = home.run(&["account", "add", "--help"]);

    assert_eq!(
        text(&version.stdout),
        concat!("pluton ", env!("CARGO_PKG_VERSION"), "\n")
    );
    assert!(version.status.success() && help.status.success());
    assert!(!home.cache().exists());
}

#[test]
fn an_empty_cache_is_not_all_good() {
    let home = Home::new();

    let shown = home.run(&["--offline"]);
    let json = home.run(&["today", "--offline", "--json"]);

    assert_eq!(shown.status.code(), Some(3), "{}", text(&shown.stderr));
    assert!(!text(&shown.stdout).contains("Todo bien"));
    assert!(text(&shown.stderr).contains("account add"));
    let report: serde_json::Value = serde_json::from_slice(&json.stdout).unwrap();
    assert_eq!(report["allGood"], false);
    assert!(home.cache().exists());
}

#[test]
fn parse_errors_never_echo_a_token() {
    let home = Home::new();

    for args in [
        &["account", "list", "ghp_SENTINEL"][..],
        &["--token=ghp_SENTINEL"],
        &["ghp_SENTINEL"],
    ] {
        let shown = home.run(args);

        assert_eq!(shown.status.code(), Some(2));
        assert!(!text(&shown.stderr).contains("SENTINEL"));
        assert_eq!(shown.stdout, [] as [u8; 0]);
    }
}

#[test]
fn several_processes_can_create_the_cache_at_once() {
    for _ in 0..5 {
        let home = Home::new();

        let children: Vec<_> = (0..6)
            .map(|_| {
                home.pluton(&["account", "list"])
                    .stdout(Stdio::piped())
                    .stderr(Stdio::piped())
                    .spawn()
                    .unwrap()
            })
            .collect();

        for child in children {
            let shown = child.wait_with_output().unwrap();
            assert!(shown.status.success(), "{}", text(&shown.stderr));
            assert!(!text(&shown.stderr).contains("de nuevo"));
        }
    }
}

#[test]
fn a_damaged_cache_in_use_by_another_process_is_left_alone() {
    let home = Home::new();
    home.seed(1);
    // Esta prueba hace de «la app abierta»: otro proceso respecto al binario.
    let lock = File::open(home.cache().with_extension("db.lock")).unwrap();
    lock.lock_shared().unwrap();
    let damaged = vec![b'x'; 8192];
    fs::write(home.cache(), &damaged).unwrap();

    let refused = home.run(&["account", "list"]);

    assert_eq!(refused.status.code(), Some(1));
    assert!(text(&refused.stderr).contains("No se ha borrado nada"));
    assert_eq!(fs::read(home.cache()).unwrap(), damaged);

    drop(lock);
    let recreated = home.run(&["account", "list"]);
    assert!(recreated.status.success(), "{}", text(&recreated.stderr));
    assert!(text(&recreated.stderr).contains("de nuevo"));
}

#[test]
fn a_closed_pipe_does_not_panic() {
    let home = Home::new();
    // Más que el búfer de una tubería (64 KiB).
    home.seed(1500);

    let mut child = home
        .pluton(&["repos", "--offline"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    drop(child.stdout.take());
    let shown = child.wait_with_output().unwrap();

    assert_eq!(shown.status.code(), Some(3), "{}", text(&shown.stderr));
    assert!(!text(&shown.stderr).contains("panic"));
}

#[test]
fn a_broken_labels_file_stops_and_says_which_line() {
    let home = Home::new();
    home.seed(1);
    let folder = home.0.join("config/pluton-control");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("labels.toml"), "# x\nexclude = [\"a\",\n").unwrap();

    for command in ["today", "repos", "ci"] {
        let shown = home.run(&[command, "--offline"]);

        let said = text(&shown.stderr);
        assert_eq!(shown.status.code(), Some(1), "{said}");
        assert!(said.contains("labels.toml, línea"), "{said}");
        assert_eq!(shown.stdout, [] as [u8; 0]);
    }
}

#[test]
fn exclusions_apply_and_invalid_preferences_only_warn() {
    let home = Home::new();
    home.seed(2);
    let folder = home.0.join("config/pluton-control");
    fs::create_dir_all(&folder).unwrap();
    let all = home.run(&["repos", "--offline"]);
    fs::write(folder.join("labels.toml"), "exclude = [\"example-user\"]\n").unwrap();
    fs::write(folder.join("config.toml"), "font_size = 99\n").unwrap();

    let shown = home.run(&["repos", "--offline"]);

    assert_ne!(shown.stdout, all.stdout);
    assert!(!text(&shown.stdout).contains("example-user/"));
    let said = text(&shown.stderr);
    assert!(
        said.contains("config.toml, línea 1") && said.contains("font_size"),
        "{said}"
    );
    // La CLI no escribe configuración.
    assert_eq!(fs::read_dir(&folder).unwrap().count(), 2);
}

/// El «bus D-Bus» es un socket de la prueba que no contesta: la orden se queda esperando al llavero.
#[test]
fn ctrl_c_and_sigterm_stop_a_command_that_is_waiting() {
    for signal in ["-INT", "-TERM"] {
        let home = Home::new();
        home.seed(1);
        // La ruta de un socket tiene que ser corta.
        let socket =
            std::env::temp_dir().join(format!("pluton-test-{}{signal}.sock", std::process::id()));
        fs::remove_file(&socket).ok();
        let bus = UnixListener::bind(&socket).unwrap();

        let child = home
            .pluton(&["today"])
            .env(
                "DBUS_SESSION_BUS_ADDRESS",
                format!("unix:path={}", socket.display()),
            )
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        // Cuando llega la conexión ya está sincronizando, con las señales escuchadas.
        let connection = bus.accept().unwrap();
        let sent = Instant::now();
        let killed = Command::new("kill")
            .args([signal, &child.id().to_string()])
            .status()
            .unwrap();
        let shown = child.wait_with_output().unwrap();

        drop(connection);
        fs::remove_file(&socket).ok();
        assert!(killed.success());
        assert_eq!(shown.status.code(), Some(130), "{}", text(&shown.stderr));
        assert_eq!(shown.stdout, [] as [u8; 0]);
        assert!(text(&shown.stderr).contains("Interrumpido"));
        // Sin esperar a los 10 s del llavero.
        assert!(sent.elapsed() < Duration::from_secs(5));
    }
}

#[test]
fn audit_offline_says_what_is_not_checked_yet_and_never_passes_it() {
    let home = Home::new();
    home.seed(2);

    let out = home.run(&["audit", "--offline"]);
    // Sin leer nada queda pendiente: datos incompletos.
    assert_eq!(out.status.code(), Some(3));
    let shown = text(&out.stdout);
    assert!(shown.contains("aún sin mirar"), "{shown}");
    assert!(!shown.contains('✓'), "{shown}");

    let out = home.run(&["audit", "--offline", "--json"]);
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(json["repos"].as_array().unwrap().len(), 2);
    assert_eq!(json["pending"], 2);
}

#[test]
fn expirations_offline_lists_and_exports_only_to_a_usable_path() {
    let home = Home::new();
    let state = home.0.join(".local/state/pluton-control");
    fs::create_dir_all(&state).unwrap();
    fs::write(
        state.join("expirations.json"),
        r#"{"version":1,"entries":[{"id":1,"name":"Example domain","date":"2030-01-02","purpose":"","renew_at":"","notice_days":14}]}"#,
    )
    .unwrap();

    let out = home.run(&["expirations", "--offline", "--json"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(json["entries"][0]["name"], "Example domain");

    let ics = home.0.join("calendar.ics");
    let out = home.run(&["expirations", "--offline", "--ics", ics.to_str().unwrap()]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert!(text(&out.stdout).contains("Example domain"));
    let written = fs::read_to_string(&ics).unwrap();
    assert!(written.contains("DTSTART;VALUE=DATE:20300102"), "{written}");

    let out = home.run(&["expirations", "--offline", "--ics", "calendar.ics"]);
    assert_eq!(out.status.code(), Some(1));
}
