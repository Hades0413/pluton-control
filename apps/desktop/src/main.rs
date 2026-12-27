//! Capa fina de Tauri: conecta los comandos con los casos de uso.

mod commands;

use anyhow::Context;
use tauri::{AppHandle, Manager};

fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt().init();

    tauri::Builder::default()
        // Debe ser el primer plugin: una segunda ejecución solo enfoca la ventana abierta.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            focus_main_window(app);
        }))
        .invoke_handler(tauri::generate_handler![commands::app_info])
        .run(tauri::generate_context!())
        .context("no se pudo arrancar la aplicación")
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

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    fn parse(text: &str) -> Value {
        serde_json::from_str(text).unwrap()
    }

    #[test]
    fn the_main_window_only_gets_the_declared_permissions() {
        let capability = parse(include_str!("../capabilities/main.json"));

        assert_eq!(capability["windows"], json!(["main"]));
        assert_eq!(capability["permissions"], json!(["allow-app-info"]));
    }

    #[test]
    fn the_webview_stays_locked_down() {
        let config = parse(include_str!("../tauri.conf.json"));
        let csp = config["app"]["security"]["csp"].as_str().unwrap();

        assert_eq!(config["app"]["withGlobalTauri"], json!(false));
        assert!(csp.starts_with("default-src 'self';"));
        assert!(!csp.contains("unsafe-"));
    }
}
