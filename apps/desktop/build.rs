fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Sin esta lista, cualquier ventana podría llamar a cualquier comando propio.
    tauri_build::try_build(
        tauri_build::Attributes::new()
            .app_manifest(tauri_build::AppManifest::new().commands(&["app_info"])),
    )?;
    Ok(())
}
