//! Casos de uso probados con adaptadores falsos en memoria. Todos los datos son ficticios.

mod accounts;
mod ci;
mod fakes;
mod inbox;
mod live;
mod schedule;
mod sync;

use pluton_application::GetAppInfo;
use pluton_domain::{AppInfo, AppInfoSource};

struct FakeAppInfo;

impl AppInfoSource for FakeAppInfo {
    fn app_info(&self) -> AppInfo {
        AppInfo::new("fake", "0.0.0")
    }
}

#[test]
fn app_info_returns_what_the_source_reports() {
    assert_eq!(
        GetAppInfo::new(FakeAppInfo).execute(),
        AppInfo::new("fake", "0.0.0")
    );
}
