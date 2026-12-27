//! DTO que cruzan el límite con la interfaz. Los tipos TypeScript se generan desde aquí.

use pluton_domain::AppInfo;
use serde::Serialize;
use ts_rs::TS;

/// Identidad de la aplicación tal como la recibe la interfaz.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export, rename = "AppInfo")]
pub struct AppInfoDto {
    pub name: String,
    pub version: String,
}

impl From<AppInfo> for AppInfoDto {
    fn from(info: AppInfo) -> Self {
        Self {
            name: info.name,
            version: info.version,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::AppInfoDto;
    use pluton_domain::AppInfo;

    #[test]
    fn serializes_with_the_field_names_the_ui_expects() {
        let dto = AppInfoDto::from(AppInfo::new("name", "1.2.3"));

        let json = serde_json::to_string(&dto).unwrap();

        assert_eq!(json, r#"{"name":"name","version":"1.2.3"}"#);
    }
}
