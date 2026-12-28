//! Capa fina de Tauri: compone los adaptadores y conecta las órdenes con los casos de uso.

mod adapters;
mod backend;
mod commands;
mod desktop;
mod session;
#[cfg(test)]
mod tests;

use std::sync::Arc;

use anyhow::Context;
use tauri::webview::PageLoadEvent;
use tauri::{AppHandle, Emitter, Manager, RunEvent, WindowEvent};

use crate::session::Session;

/// Aviso sin carga: la interfaz vuelve a pedir lo que esté mostrando.
const DATA_CHANGED: &str = "data-changed";

fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt().init();

    let session = Arc::new(Session::new(desktop::open_in_browser));
    let app = tauri::Builder::default()
        // Debe ser el primer plugin: una segunda ejecución solo enfoca la ventana abierta.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            focus_main_window(app);
        }))
        .manage(Arc::clone(&session))
        .setup(|app| {
            let session = Arc::clone(app.state::<Arc<Session>>().inner());
            let handle = app.handle().clone();
            session.on_change(move || {
                if let Err(error) = handle.emit(DATA_CHANGED, ()) {
                    tracing::warn!(%error, "the window could not be told about new data");
                }
            });
            session.start(adapters::open);
            desktop::follow_visibility(app.handle().clone(), session);
            Ok(())
        })
        .on_window_event(|window, event| {
            if matches!(event, WindowEvent::Focused(_) | WindowEvent::Resized(_)) {
                window.state::<Arc<Session>>().window_changed.notify_one();
            }
        })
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

fn focus_main_window(app: &AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        tracing::warn!("no hay ventana principal que enfocar");
        return;
    };
    if let Err(error) = window.unminimize().and_then(|()| window.set_focus()) {
        tracing::warn!(%error, "no se pudo enfocar la ventana principal");
    }
}
