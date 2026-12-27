//! Casos de uso: orquestan los puertos del dominio. Sin Tauri.

use pluton_domain::{AppInfo, AppInfoSource};

/// Caso de uso: identidad de la aplicación.
pub struct GetAppInfo<S> {
    source: S,
}

impl<S: AppInfoSource> GetAppInfo<S> {
    pub fn new(source: S) -> Self {
        Self { source }
    }

    pub fn execute(&self) -> AppInfo {
        self.source.app_info()
    }
}

#[cfg(test)]
mod tests {
    use super::GetAppInfo;
    use pluton_domain::{AppInfo, AppInfoSource};

    struct FakeSource;

    impl AppInfoSource for FakeSource {
        fn app_info(&self) -> AppInfo {
            AppInfo::new("fake", "0.0.0")
        }
    }

    #[test]
    fn returns_what_the_source_reports() {
        let use_case = GetAppInfo::new(FakeSource);

        assert_eq!(use_case.execute(), AppInfo::new("fake", "0.0.0"));
    }
}
