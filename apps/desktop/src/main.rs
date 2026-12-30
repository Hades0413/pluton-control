//! Capa fina de Tauri: compone los adaptadores y conecta las órdenes con los casos de uso.

mod adapters;
mod assistant;
mod backend;
mod commands;
mod desktop;
mod extras;
mod github_app;
mod notices;
mod planning;
mod session;
mod settings;
#[cfg(test)]
mod tests;
mod tray;
mod update;

use std::sync::Arc;
use std::time::Duration;

use anyhow::Context;
use pluton_adapters::{HIDDEN_ARGUMENT, desktop_bus};
use pluton_domain::preferences::Theme;
use tauri::webview::{Color, PageLoadEvent};
use tauri::{AppHandle, Emitter, Manager, RunEvent, WebviewWindowBuilder, Window, WindowEvent};
use tokio::sync::Notify;

use crate::session::Session;
use crate::settings::Desktop;

/// Lo más que se espera al portal antes de crear la ventana.
const FIRST_SCHEME: Duration = Duration::from_millis(250);

/// Aviso sin carga: la interfaz vuelve a pedir lo que esté mostrando.
const DATA_CHANGED: &str = "data-changed";
/// Aviso sin carga: ha empezado o acabado una sincronización.
const SYNC_CHANGED: &str = "sync-changed";

fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt().init();

    let start_hidden = std::env::args_os().any(|arg| arg == HIDDEN_ARGUMENT);
    let session = Arc::new(Session::new(desktop::open_in_browser));
    let settings = Arc::new(adapters::desktop());
    if let Err(error) = settings.config.create_missing() {
        tracing::warn!(kind = %error.kind(), "the configuration files could not be created");
    }
    let app = tauri::Builder::default()
        // Debe ser el primer plugin: una segunda ejecución solo enseña la ventana abierta.
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            // El arranque automático con la aplicación ya abierta no molesta.
            if !args.iter().any(|arg| arg == HIDDEN_ARGUMENT) {
                show_main_window(app);
            }
        }))
        .manage(Arc::clone(&session))
        .manage(Arc::clone(&settings))
        .manage(Arc::new(adapters::updater()))
        .setup(move |app| {
            let session = Arc::clone(app.state::<Arc<Session>>().inner());
            let tray = Arc::new(Notify::new());
            let news = Arc::new(Notify::new());
            let handle = app.handle().clone();
            let refresh = Arc::clone(&tray);
            let look = Arc::clone(&news);
            session.on_change(move || {
                refresh.notify_one();
                look.notify_one();
                if let Err(error) = handle.emit(DATA_CHANGED, ()) {
                    tracing::warn!(%error, "the window could not be told about new data");
                }
            });
            let handle = app.handle().clone();
            session.on_activity(move || {
                if let Err(error) = handle.emit(SYNC_CHANGED, ()) {
                    tracing::warn!(%error, "the window could not be told about the synchronisation");
                }
            });
            create_window(app.handle(), &settings, start_hidden)?;
            session.set_visible(!start_hidden);
            let config = settings.config.clone();
            session.start(move || adapters::open(config));
            desktop::follow_visibility(app.handle().clone(), Arc::clone(&session));
            tauri::async_runtime::spawn(follow_theme(session, Arc::clone(&settings)));
            tauri::async_runtime::spawn(tray::run(app.handle().clone(), tray, start_hidden));
            tauri::async_runtime::spawn(notices::run(app.handle().clone(), news));
            Ok(())
        })
        .on_window_event(on_window_event)
        .on_page_load(|webview, payload| {
            if matches!(payload.event(), PageLoadEvent::Started) {
                webview.state::<Arc<Session>>().clear_watches();
            }
        })
        .invoke_handler(commands::handler())
        .build(tauri::generate_context!())
        .context("no se pudo arrancar la aplicación")?;

    app.run(move |_app, event| {
        if matches!(event, RunEvent::Exit) {
            tauri::async_runtime::block_on(session.shutdown());
        }
    });
    Ok(())
}

/// La ventana nace ya con el tema que toca; por eso no la crea la configuración de Tauri.
fn create_window(app: &AppHandle, settings: &Desktop, hidden: bool) -> anyhow::Result<()> {
    let preferences = settings.preferences();
    if preferences.theme == Theme::System {
        // Con el portal colgado, se arranca con el tema por defecto y se corrige después.
        let scheme = tauri::async_runtime::block_on(async {
            tokio::time::timeout(FIRST_SCHEME, async {
                desktop_bus::color_scheme(&desktop_bus::session_bus().await?).await
            })
            .await
            .ok()
            .flatten()
        });
        settings.set_scheme(scheme);
    }
    let config = app
        .config()
        .app
        .windows
        .first()
        .context("falta la ventana en la configuración")?;
    let custom = settings.custom_theme(&preferences);
    let (red, green, blue) =
        settings::background(preferences.theme, settings.scheme(), custom.as_ref());
    WebviewWindowBuilder::from_config(app, config)?
        .initialization_script(settings::boot_script(
            &preferences,
            settings.scheme(),
            custom.as_ref(),
        ))
        .background_color(Color(red, green, blue, 0xff))
        .visible(!hidden)
        .build()?;
    Ok(())
}

async fn follow_theme(session: Arc<Session>, settings: Arc<Desktop>) {
    let Some(bus) = desktop_bus::session_bus_eventually().await else {
        return;
    };
    desktop_bus::follow_color_scheme(&bus, |scheme| {
        if settings.set_scheme(scheme) {
            session.changed();
        }
    })
    .await;
}

fn on_window_event(window: &Window, event: &WindowEvent) {
    let session = window.state::<Arc<Session>>();
    let settings = window.state::<Arc<Desktop>>();
    match event {
        // Solo se queda en la bandeja si hay una; si no, cerrar es salir.
        WindowEvent::CloseRequested { api, .. } if settings.tray_ready() => {
            api.prevent_close();
            match window.hide() {
                Ok(()) => {
                    session.set_visible(false);
                }
                Err(error) => tracing::warn!(%error, "the window could not be hidden"),
            }
        }
        // Al volver a la aplicación se recogen los cambios hechos a mano en los archivos.
        WindowEvent::Focused(true) => {
            if settings.files_changed() {
                session.changed();
            }
            session.window_changed.notify_one();
        }
        WindowEvent::Focused(false) | WindowEvent::Resized(_) => {
            session.window_changed.notify_one();
        }
        _ => {}
    }
}

pub fn show_main_window(app: &AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        tracing::warn!("no hay ventana principal que enseñar");
        return;
    };
    let shown = window
        .show()
        .and_then(|()| window.unminimize())
        .and_then(|()| window.set_focus());
    if let Err(error) = shown {
        tracing::warn!(%error, "no se pudo enseñar la ventana principal");
    }
    app.state::<Arc<Session>>().window_changed.notify_one();
}
