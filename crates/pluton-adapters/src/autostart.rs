//! Arranque al iniciar sesión: un `.desktop` en `$XDG_CONFIG_HOME/autostart`. El estado se lee del archivo, así que
//! refleja lo que se haya cambiado desde fuera (por ejemplo, desde «Aplicaciones al inicio»).

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use pluton_domain::preferences::{AutostartMode, AutostartState};

use crate::config::replace;

const FILE: &str = "pluton-control.desktop";
/// El argumento con el que se arranca sin enseñar la ventana.
pub const HIDDEN_ARGUMENT: &str = "--hidden";
const MAX_FILE: u64 = 64 * 1024;

#[derive(Debug, Clone, Default)]
pub struct Autostart {
    directory: Option<PathBuf>,
    executable: Option<PathBuf>,
}

/// El argumento de `Exec` entre comillas, con los dos niveles de escape de la especificación: el de `Exec` y, encima,
/// el de los valores de texto. `None` si la ruta no se puede escribir en esa línea.
fn quote(path: &Path) -> Option<String> {
    let text = path.to_str().filter(|text| {
        // La especificación no admite `=` en el ejecutable.
        path.is_absolute() && !text.contains('=') && !text.chars().any(char::is_control)
    })?;
    let mut quoted = String::from("\"");
    for c in text.chars() {
        match c {
            '\\' => quoted.push_str("\\\\\\\\"),
            '"' | '`' | '$' => {
                quoted.push_str("\\\\");
                quoted.push(c);
            }
            '%' => quoted.push_str("%%"),
            _ => quoted.push(c),
        }
    }
    quoted.push('"');
    Some(quoted)
}

impl Autostart {
    /// `config_home` como en [`crate::config_dir`]; `executable` es lo que hay que abrir.
    #[must_use]
    pub fn new(
        config_home: Option<&Path>,
        home: Option<&Path>,
        executable: Option<PathBuf>,
    ) -> Self {
        let base = config_home
            .filter(|path| path.is_absolute())
            .map(Path::to_owned)
            .or_else(|| Some(home.filter(|path| path.is_absolute())?.join(".config")));
        Self {
            directory: base.map(|base| base.join("autostart")),
            executable,
        }
    }

    fn entry(&self) -> Option<PathBuf> {
        Some(self.directory.as_ref()?.join(FILE))
    }

    #[must_use]
    pub fn state(&self) -> AutostartState {
        let command = self.executable.as_deref().and_then(quote);
        let mut state = AutostartState {
            available: self.directory.is_some() && command.is_some(),
            ..AutostartState::default()
        };
        let Some(text) = self.entry().and_then(|path| {
            let found = fs::metadata(&path).ok()?;
            (found.is_file() && found.len() <= MAX_FILE)
                .then(|| fs::read_to_string(path).ok())
                .flatten()
        }) else {
            return state;
        };
        let value = |key: &str| {
            text.lines()
                .skip_while(|line| line.trim() != "[Desktop Entry]")
                .skip(1)
                .take_while(|line| !line.starts_with('['))
                .filter_map(|line| line.split_once('='))
                .find_map(|(name, value)| (name.trim() == key).then(|| value.trim()))
        };
        let exec = value("Exec").unwrap_or_default();
        let active = !exec.is_empty()
            && value("Hidden") != Some("true")
            && value("X-GNOME-Autostart-enabled") != Some("false");
        if active {
            state.mode = if exec.split_whitespace().any(|word| word == HIDDEN_ARGUMENT) {
                AutostartMode::Hidden
            } else {
                AutostartMode::Window
            };
            state.other_executable = !command.is_some_and(|command| {
                exec.strip_prefix(&command)
                    .is_some_and(|rest| rest.is_empty() || rest.starts_with(' '))
            });
        }
        state
    }

    /// # Errors
    ///
    /// Si no hay dónde escribir, la ruta del ejecutable no se puede expresar o falla la escritura.
    pub fn enable(&self, hidden: bool) -> io::Result<()> {
        let unsupported = || io::Error::from(io::ErrorKind::Unsupported);
        let path = self.entry().ok_or_else(unsupported)?;
        let command = self
            .executable
            .as_deref()
            .and_then(quote)
            .ok_or_else(unsupported)?;
        let argument = if hidden {
            format!(" {HIDDEN_ARGUMENT}")
        } else {
            String::new()
        };
        fs::create_dir_all(path.parent().ok_or_else(unsupported)?)?;
        // Un enlace se sustituye por el archivo: nunca se escribe a través de él.
        if path.is_symlink() {
            fs::remove_file(&path)?;
        }
        replace(
            &path,
            &format!(
                "[Desktop Entry]\nType=Application\nName=Plutón Control\nExec={command}{argument}\nTerminal=false\n\
                 X-GNOME-Autostart-enabled=true\n"
            ),
        )
    }

    /// Quitar lo que no está no es un error.
    ///
    /// # Errors
    ///
    /// Si no se puede borrar.
    pub fn disable(&self) -> io::Result<()> {
        let Some(path) = self.entry() else {
            return Ok(());
        };
        match fs::remove_file(path) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::unix::fs::symlink;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU32, Ordering};

    use pluton_domain::preferences::AutostartMode;

    use super::{Autostart, quote};

    struct Folder(PathBuf);

    impl Folder {
        fn new() -> Self {
            static NEXT: AtomicU32 = AtomicU32::new(0);
            let path = std::env::temp_dir().join(format!(
                "pluton-autostart-test-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }

        fn autostart(&self, executable: &str) -> Autostart {
            Autostart::new(Some(&self.0), None, Some(executable.into()))
        }

        fn entry(&self) -> PathBuf {
            self.0.join("autostart/pluton-control.desktop")
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).ok();
        }
    }

    #[test]
    fn escapes_the_path_twice_as_the_specification_says() {
        assert_eq!(
            quote(Path::new("/opt/My Apps/100%/a\"b$c`d\\e")).unwrap(),
            r#""/opt/My Apps/100%%/a\\"b\\$c\\`d\\\\e""#
        );
        for bad in ["relative/app", "/opt/a=b", "/opt/a\nExec=evil"] {
            assert_eq!(quote(Path::new(bad)), None, "{bad:?}");
        }
    }

    #[test]
    fn is_off_until_enabled_and_can_be_undone() {
        let folder = Folder::new();
        let autostart = folder.autostart("/opt/pluton/pluton-control");
        let state = autostart.state();
        assert!(state.available);
        assert_eq!(state.mode, AutostartMode::Off);

        autostart.enable(true).unwrap();

        let written = fs::read_to_string(folder.entry()).unwrap();
        assert!(written.contains("Exec=\"/opt/pluton/pluton-control\" --hidden\n"));
        let state = autostart.state();
        assert_eq!(state.mode, AutostartMode::Hidden);
        assert!(!state.other_executable);
        assert!(folder.autostart("/opt/other/app").state().other_executable);
        // Un prefijo no basta.
        assert!(
            folder
                .autostart("/opt/pluton/pluton")
                .state()
                .other_executable
        );

        autostart.enable(false).unwrap();
        assert_eq!(autostart.state().mode, AutostartMode::Window);

        autostart.disable().unwrap();
        autostart.disable().unwrap();
        assert_eq!(autostart.state().mode, AutostartMode::Off);
        assert!(!folder.entry().exists());
    }

    #[test]
    fn reports_what_the_system_will_really_do() {
        let folder = Folder::new();
        let autostart = folder.autostart("/opt/pluton/pluton-control");
        autostart.enable(false).unwrap();
        let written = fs::read_to_string(folder.entry()).unwrap();
        for off in [
            written.replace("enabled=true", "enabled=false"),
            format!("{written}Hidden=true\n"),
            "[Desktop Entry]\nType=Application\n".to_owned(),
        ] {
            fs::write(folder.entry(), &off).unwrap();
            assert_eq!(autostart.state().mode, AutostartMode::Off, "{off}");
        }
    }

    #[test]
    fn never_writes_through_a_link_and_needs_somewhere_and_something() {
        let folder = Folder::new();
        fs::create_dir_all(folder.0.join("autostart")).unwrap();
        fs::write(folder.0.join("other.desktop"), "keep").unwrap();
        symlink(folder.0.join("other.desktop"), folder.entry()).unwrap();

        folder.autostart("/opt/app").enable(false).unwrap();

        assert_eq!(
            fs::read_to_string(folder.0.join("other.desktop")).unwrap(),
            "keep"
        );
        assert!(!folder.entry().is_symlink());
        let nowhere = Autostart::new(None, None, Some("/opt/app".into()));
        assert!(!nowhere.state().available && nowhere.enable(false).is_err());
        let unknown = Autostart::new(Some(&folder.0), None, None);
        assert!(!unknown.state().available && unknown.enable(false).is_err());
    }
}
