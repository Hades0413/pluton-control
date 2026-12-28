fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Sin esta lista, cualquier ventana podría llamar a cualquier comando propio.
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(
        tauri_build::AppManifest::new().commands(&[
            "app_info",
            "get_app_status",
            "get_today",
            "list_repos",
            "get_ci",
            "get_data_status",
            "list_accounts",
            "connect_account",
            "disconnect_account",
            "read_step_log",
            "watch_run",
            "unwatch_run",
            "sync_now",
            "open_link",
            "get_settings",
            "set_preference",
            "reset_preferences",
            "set_autostart",
            "list_fonts",
        ]),
    ))?;
    Ok(())
}
