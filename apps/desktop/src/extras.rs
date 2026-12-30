//! «Tendencias», los temas propios y «Mi PC»: sus órdenes, finas, y lo que piden al núcleo.

use std::sync::Arc;

use pluton_adapters::ThemeWriteError;
use pluton_application::ports::Clock as _;
use pluton_application::{Context, ReadPc, Trends, local_day};
use pluton_contract::{
    CommandErrorDto, ErrorCodeDto, PcReportDto, ThemeCatalogDto, ThemeColorsDto, ThemeEntryDto,
    ThemeSavedDto, TrendsDto,
};
use pluton_domain::theme::{ThemeDraft, ThemeProblem, check};
use tauri::{Manager, Runtime, State, WebviewWindow};

use crate::backend::{Core, Ports, Reply, code};
use crate::session::Session;
use crate::settings::Desktop;

type Answer<T> = Result<T, CommandErrorDto>;

/// Segundos que la hora local va por delante de UTC.
#[cfg(not(test))]
fn utc_offset() -> i64 {
    glib::DateTime::now_local().map_or(0, |now| now.utc_offset().as_seconds())
}

/// Las pruebas no dependen de la zona horaria de quien las ejecuta.
#[cfg(test)]
fn utc_offset() -> i64 {
    0
}

/// Lo que «Tendencias» pide al núcleo, sin saber con qué adaptadores.
pub trait TrendsBackend: Send + Sync {
    /// Anota la foto de hoy.
    fn record_trend(&self) -> Reply<'_, ()>;
    fn trends(&self) -> Reply<'_, TrendsDto>;
}

impl<P: Ports> Core<P> {
    fn trend_history(
        &self,
    ) -> Trends<'_, P::Data, P::Config, P::Clock, pluton_adapters::LocalState> {
        Trends {
            data: &self.data,
            config: &self.config,
            clock: &self.clock,
            store: &self.state,
        }
    }
}

impl<P: Ports> TrendsBackend for Core<P> {
    fn record_trend(&self) -> Reply<'_, ()> {
        Box::pin(async move {
            self.trend_history()
                .record(&Context::local(), utc_offset())
                .await
                .map_err(code)
        })
    }

    fn trends(&self) -> Reply<'_, TrendsDto> {
        Box::pin(async move {
            // Si hoy no se puede anotar, lo anotado se enseña igual.
            if let Err(error) = self.record_trend().await {
                tracing::debug!(?error, "today could not be added to the trends");
            }
            let history = self
                .trend_history()
                .history(&Context::local())
                .await
                .map_err(code)?;
            let today = local_day(self.clock.now().0, utc_offset());
            Ok(TrendsDto::new(today, &history))
        })
    }
}

#[tauri::command]
pub async fn get_trends(session: State<'_, Arc<Session>>) -> Answer<TrendsDto> {
    Ok(session.running().await?.backend.trends().await?)
}

/// Los archivos de temas están en el disco: fuera del `runtime`.
async fn on_disk<T: Send + 'static>(
    desktop: &Arc<Desktop>,
    work: impl FnOnce(&Desktop) -> Result<T, ErrorCodeDto> + Send + 'static,
) -> Answer<T> {
    let desktop = Arc::clone(desktop);
    let done = tauri::async_runtime::spawn_blocking(move || work(&desktop));
    Ok(done.await.map_err(|_| ErrorCodeDto::Internal)??)
}

fn catalog(desktop: &Desktop) -> ThemeCatalogDto {
    let themes = desktop
        .themes
        .list()
        .into_iter()
        .map(|file| {
            let (theme, problems) = match &file.theme {
                Ok(theme) => (Some(ThemeColorsDto::from(theme)), Vec::new()),
                Err(problems) => (None, problems.clone()),
            };
            ThemeEntryDto {
                id: file.id,
                theme,
                problems: problems.into_iter().map(Into::into).collect(),
            }
        })
        .collect();
    ThemeCatalogDto {
        folder: desktop.shown(desktop.themes.dir()),
        themes,
    }
}

fn refused(problems: Vec<ThemeProblem>) -> ThemeSavedDto {
    ThemeSavedDto {
        id: None,
        problems: problems.into_iter().map(Into::into).collect(),
    }
}

fn saved(result: Result<String, ThemeWriteError>) -> Result<ThemeSavedDto, ErrorCodeDto> {
    match result {
        Ok(id) => Ok(ThemeSavedDto {
            id: Some(id),
            problems: Vec::new(),
        }),
        Err(ThemeWriteError::Invalid(problems)) => Ok(refused(problems)),
        Err(error) => {
            tracing::warn!(%error, "the theme was not saved");
            Err(ErrorCodeDto::ConfigNotSaved)
        }
    }
}

#[tauri::command]
pub async fn get_themes(desktop: State<'_, Arc<Desktop>>) -> Answer<ThemeCatalogDto> {
    on_disk(desktop.inner(), |desktop| Ok(catalog(desktop))).await
}

#[tauri::command]
pub async fn import_theme(
    desktop: State<'_, Arc<Desktop>>,
    file_name: String,
    text: String,
) -> Answer<ThemeSavedDto> {
    on_disk(desktop.inner(), move |desktop| {
        saved(desktop.themes.import(&file_name, &text))
    })
    .await
}

/// Los colores llegan de la ventana (los que se están viendo) y se comprueban como los de un archivo.
#[tauri::command]
pub async fn export_theme(
    desktop: State<'_, Arc<Desktop>>,
    theme: ThemeColorsDto,
) -> Answer<ThemeSavedDto> {
    on_disk(desktop.inner(), move |desktop| {
        match check(&ThemeDraft::from(theme)) {
            Ok(theme) => saved(desktop.themes.export(&theme)),
            Err(problems) => Ok(refused(problems)),
        }
    })
    .await
}

/// Con la ventana oculta o minimizada no se lee nada del equipo.
#[tauri::command]
pub async fn get_pc<R: Runtime>(
    window: WebviewWindow<R>,
    desktop: State<'_, Arc<Desktop>>,
) -> Answer<PcReportDto> {
    let window = window.app_handle().get_webview_window(window.label());
    let hidden = window.is_some_and(|window| {
        !window.is_visible().unwrap_or(true) || window.is_minimized().unwrap_or(false)
    });
    if hidden {
        let enabled = desktop.preferences().my_pc;
        return Ok(PcReportDto {
            enabled,
            status: None,
        });
    }
    let status = ReadPc {
        config: &desktop.config,
        probe: &desktop.system,
    }
    .execute(&Context::local())
    .await
    .map_err(code)?;
    Ok(PcReportDto {
        enabled: status.is_some(),
        status: status.map(Into::into),
    })
}
