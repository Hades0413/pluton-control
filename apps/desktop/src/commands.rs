//! Comandos Tauri. Cada uno nuevo va en `invoke_handler`, `build.rs` y la capability.

use pluton_adapters::BuildInfo;
use pluton_application::GetAppInfo;
use pluton_contract::AppInfoDto;

/// `async` para que no corra en el hilo principal.
#[tauri::command(async)]
pub fn app_info() -> AppInfoDto {
    GetAppInfo::new(BuildInfo).execute().into()
}

#[cfg(test)]
mod tests {
    use super::app_info;

    #[test]
    fn reports_the_app_version() {
        assert_eq!(app_info().version, env!("CARGO_PKG_VERSION"));
    }
}
