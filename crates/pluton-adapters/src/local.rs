//! Lo que la app de escritorio y la CLI comparten al arrancar: el reloj real y la configuración local.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use pluton_application::Context;
use pluton_application::ports::{Clock, ConfigError, ConfigRepository};
use pluton_domain::labels::LabelRules;
use pluton_domain::time::Timestamp;

/// La hora del sistema.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> Timestamp {
        // Un reloj anterior a 1970 cuenta como 0.
        let secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_secs());
        Timestamp(i64::try_from(secs).unwrap_or(i64::MAX))
    }
}

/// Ruta de `labels.toml`. `config_home` es `XDG_CONFIG_HOME`; si falta o no es absoluto se usa `~/.config`.
#[must_use]
pub fn labels_path(config_home: Option<&Path>, home: Option<&Path>) -> Option<PathBuf> {
    let base = match config_home.filter(|path| path.is_absolute()) {
        Some(path) => path.to_owned(),
        None => home.filter(|path| path.is_absolute())?.join(".config"),
    };
    Some(base.join("pluton-control").join("labels.toml"))
}

/// Configuración **provisional** hasta T10: sin etiquetas ni exclusiones.
///
/// `labels.toml` todavía no se lee. Si existe, es un error en vez de ignorarlo: ignorarlo consultaría y guardaría
/// repositorios que el usuario ha excluido.
#[derive(Debug, Clone, Default)]
pub struct LocalConfig {
    labels: Option<PathBuf>,
}

impl LocalConfig {
    #[must_use]
    pub fn new(labels: Option<PathBuf>) -> Self {
        Self { labels }
    }
}

impl ConfigRepository for LocalConfig {
    fn label_rules(
        &self,
        _ctx: &Context,
    ) -> impl Future<Output = Result<LabelRules, ConfigError>> + Send {
        // `symlink_metadata` es una consulta local inmediata; un enlace roto también cuenta.
        std::future::ready(match &self.labels {
            Some(path) if path.symlink_metadata().is_ok() => Err(ConfigError),
            _ => Ok(LabelRules::default()),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{LocalConfig, SystemClock, labels_path};
    use pluton_application::Context;
    use pluton_application::ports::{Clock, ConfigRepository};
    use std::path::Path;

    #[test]
    fn the_labels_file_lives_in_the_config_directory() {
        let home = Some(Path::new("/home/example"));

        assert_eq!(
            labels_path(Some(Path::new("/xdg")), home).unwrap(),
            Path::new("/xdg/pluton-control/labels.toml")
        );
        assert_eq!(
            labels_path(Some(Path::new("relative")), home).unwrap(),
            Path::new("/home/example/.config/pluton-control/labels.toml")
        );
        assert_eq!(labels_path(None, None), None);
    }

    #[tokio::test]
    async fn a_labels_file_that_cannot_be_read_yet_stops_everything() {
        let ctx = Context::local();
        let missing = LocalConfig::new(Some("/nonexistent/labels.toml".into()));
        let present = LocalConfig::new(Some(env!("CARGO_MANIFEST_DIR").into()));

        assert!(missing.label_rules(&ctx).await.is_ok());
        assert!(present.label_rules(&ctx).await.is_err());
        assert!(SystemClock.now().0 > 1_700_000_000);
    }
}
