//! Entidades, reglas y puertos. Sin Tauri, sin red y sin disco.

/// Identidad de la aplicación en ejecución.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppInfo {
    pub name: String,
    pub version: String,
}

/// Puerto: de dónde sale la identidad de la aplicación.
pub trait AppInfoSource {
    fn app_info(&self) -> AppInfo;
}

impl AppInfo {
    #[must_use]
    pub fn new(name: &str, version: &str) -> Self {
        Self {
            name: name.to_owned(),
            version: version.to_owned(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::AppInfo;

    #[test]
    fn keeps_name_and_version() {
        let info = AppInfo::new("name", "1.2.3");

        assert_eq!(info.name, "name");
        assert_eq!(info.version, "1.2.3");
    }
}
