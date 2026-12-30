//! La evolución en `trends.json`: solo números y días.

use std::future::ready;

use pluton_application::Context;
use pluton_application::ports::{DataError, TrendStore};
use pluton_domain::repo::AlertCounts;
use pluton_domain::trend::{Measure, Snapshot, record};
use serde::{Deserialize, Serialize};

use super::LocalState;

const TRENDS: &str = "trends.json";

#[derive(Serialize, Deserialize, Default)]
struct TrendFile {
    #[serde(default)]
    days: Vec<DayRecord>,
}

#[derive(Serialize, Deserialize, Clone, Copy)]
struct DayRecord {
    day: i32,
    scope: u16,
    /// Críticas, altas, medias, bajas, contados y total.
    alerts: Option<[u32; 6]>,
    /// Valor, contados y total.
    pull_requests: Option<[u32; 3]>,
    broken: Option<[u32; 3]>,
}

fn number(value: [u32; 3]) -> Measure<u32> {
    let [value, counted, total] = value;
    Measure {
        value,
        counted,
        total,
    }
}

fn written(measure: Measure<u32>) -> [u32; 3] {
    [measure.value, measure.counted, measure.total]
}

impl From<DayRecord> for Snapshot {
    fn from(record: DayRecord) -> Self {
        Self {
            day: record.day,
            scope: record.scope,
            alerts: record
                .alerts
                .map(|[critical, high, medium, low, counted, total]| Measure {
                    value: AlertCounts {
                        low,
                        medium,
                        high,
                        critical,
                    },
                    counted,
                    total,
                }),
            pull_requests: record.pull_requests.map(number),
            broken: record.broken.map(number),
        }
    }
}

impl From<Snapshot> for DayRecord {
    fn from(taken: Snapshot) -> Self {
        Self {
            day: taken.day,
            scope: taken.scope,
            alerts: taken.alerts.map(|found| {
                let value = found.value;
                [
                    value.critical,
                    value.high,
                    value.medium,
                    value.low,
                    found.counted,
                    found.total,
                ]
            }),
            pull_requests: taken.pull_requests.map(written),
            broken: taken.broken.map(written),
        }
    }
}

impl TrendStore for LocalState {
    fn trends(
        &self,
        _ctx: &Context,
    ) -> impl Future<Output = Result<Vec<Snapshot>, DataError>> + Send {
        ready(self.days())
    }

    fn record_trend(
        &self,
        _ctx: &Context,
        taken: Snapshot,
    ) -> impl Future<Output = Result<(), DataError>> + Send {
        ready(self.keep(taken))
    }
}

impl LocalState {
    fn days(&self) -> Result<Vec<Snapshot>, DataError> {
        let file: TrendFile = self.read(TRENDS)?;
        let mut days: Vec<Snapshot> = file.days.into_iter().map(Into::into).collect();
        days.sort_by_key(|taken| taken.day);
        Ok(days)
    }

    fn keep(&self, taken: Snapshot) -> Result<(), DataError> {
        // Sin cambios no se reescribe: esto se llama tras cada vuelta. Un archivo que no se lee pasa a `rewrite`,
        // que aparta el dañado y no toca el de una versión posterior.
        if let Ok(file) = self.read::<TrendFile>(TRENDS) {
            let mut days: Vec<Snapshot> = file.days.into_iter().map(Into::into).collect();
            if !record(&mut days, taken) {
                return Ok(());
            }
        }
        self.rewrite(TRENDS, |file: TrendFile| {
            let mut days: Vec<Snapshot> = file.days.into_iter().map(Into::into).collect();
            record(&mut days, taken);
            let days = days.into_iter().map(Into::into).collect();
            (TrendFile { days }, ())
        })
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use pluton_application::Context;
    use pluton_application::ports::TrendStore;
    use pluton_domain::repo::AlertCounts;
    use pluton_domain::trend::{Measure, Snapshot};
    use tokio::runtime::Builder;

    use crate::state::LocalState;

    #[tokio::test]
    async fn a_damaged_file_is_set_aside_and_recording_goes_on() {
        let dir =
            std::env::temp_dir().join(format!("pluton-trends-damaged-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let damaged = r#"{"version":1,"days":[{"#;
        fs::write(dir.join("trends.json"), damaged).unwrap();
        let state = LocalState::new(Some(dir.clone()));
        let ctx = Context::local();
        let taken = Snapshot {
            day: 20_000,
            scope: 7,
            alerts: None,
            pull_requests: Some(Measure {
                value: 1,
                counted: 1,
                total: 1,
            }),
            broken: None,
        };

        state.record_trend(&ctx, taken).await.unwrap();

        assert_eq!(state.trends(&ctx).await.unwrap(), [taken]);
        let kept = fs::read_to_string(dir.join("trends.json.bak")).unwrap();
        assert_eq!(kept, damaged);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn keeps_the_days_between_runs_and_only_numbers() {
        let dir = std::env::temp_dir().join(format!("pluton-trends-test-{}", std::process::id()));
        fs::remove_dir_all(&dir).ok();
        let ctx = Context::local();
        let taken = Snapshot {
            day: 20_000,
            scope: 7,
            alerts: Some(Measure {
                value: AlertCounts {
                    low: 1,
                    medium: 2,
                    high: 3,
                    critical: 4,
                },
                counted: 5,
                total: 6,
            }),
            pull_requests: None,
            broken: Some(Measure {
                value: 0,
                counted: 6,
                total: 6,
            }),
        };
        let runtime = Builder::new_current_thread().build().unwrap();

        runtime.block_on(async {
            let state = LocalState::new(Some(dir.clone()));
            state.record_trend(&ctx, taken).await.unwrap();
            let again = LocalState::new(Some(dir.clone()));
            assert_eq!(again.trends(&ctx).await.unwrap(), [taken]);
            // Un archivo de una versión posterior no se toca ni se interpreta.
            let newer = r#"{"version":99,"days":[]}"#;
            fs::write(dir.join("trends.json"), newer).unwrap();
            assert!(again.trends(&ctx).await.is_err());
            assert!(again.record_trend(&ctx, taken).await.is_err());
            assert_eq!(fs::read_to_string(dir.join("trends.json")).unwrap(), newer);
        });
        fs::remove_dir_all(&dir).ok();
    }
}
