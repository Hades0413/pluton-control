//! Casos de uso probados con adaptadores falsos en memoria. Todos los datos son ficticios.

mod accounts;
mod ci;
mod details;
mod extras;
mod fakes;
mod gaps;
mod inbox;
mod insight;
mod install;
mod live;
mod notices;
mod owners;
mod planning;
mod remote;
mod schedule;
mod sync;
mod updates;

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
