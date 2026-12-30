//! El auditor, el calendario y la limpieza sobre el núcleo abierto, con la tarea que lee GitHub de tarde en tarde.

use std::collections::HashSet;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use pluton_adapters::LocalCalendarFiles;
use pluton_application::ports::Clock;
use pluton_application::{
    AuditRun, CalendarError, Context, ExportCalendar, GetAuditReport, GetExpirations, GetInventory,
    RemoveExpiration, RunAudit, SaveExpiration, SetAuditRule, SetInventoryMonths, SetRepoKept,
};
use pluton_contract::{
    AuditReportDto, CalendarDto, CalendarExportDto, ErrorCodeDto, ExpirationDraftDto, InventoryDto,
};
use pluton_domain::audit::{AuditRule, RuleLevel};
use pluton_domain::expiry::{Date, InvalidExpiration};
use pluton_domain::id::RepoId;
use pluton_domain::sync::SyncError;
use pluton_domain::time::Timestamp;
use tokio::sync::Notify;

use crate::backend::{Core, Ports, Reply, code};
use crate::session::Session;

/// Repositorios por tanda y pausa entre tandas: el primer repaso de un centenar tarda unos minutos.
const BATCH: usize = 20;
const PAUSE: Duration = Duration::from_mins(1);
/// Sin nada pendiente solo se mira si a alguno le ha tocado ya su lectura diaria.
const IDLE: Duration = Duration::from_mins(15);
/// Antes de la primera tanda, para no competir con el primer sondeo.
const FIRST: Duration = Duration::from_secs(30);

#[derive(Default)]
struct Sweep {
    /// Lectura pedida a mano: cuenta como vieja todo lo anterior.
    since: Option<Timestamp>,
    /// Intentados en este repaso.
    tried: HashSet<RepoId>,
    running: bool,
    error: Option<SyncError>,
}

#[derive(Default)]
pub struct AuditState {
    sweep: Mutex<Sweep>,
    wake: Notify,
}

impl AuditState {
    fn sweep(&self) -> MutexGuard<'_, Sweep> {
        self.sweep.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Qué hacer después de una tanda.
pub struct Next {
    /// Hay algo nuevo que enseñar.
    pub changed: bool,
    pub wait: Duration,
    /// El día local, para volver a mirar las caducidades al cambiar.
    pub day: i64,
}

/// Si el repaso sigue tras esta tanda. El fallo de una cuenta no para las demás: sus repositorios ya no cuentan como
/// pendientes. Con el llavero cerrado no se puede leer ninguna.
fn goes_on(run: &AuditRun) -> bool {
    run.pending > 0 && run.error != Some(SyncError::Keyring)
}

pub trait PlanningBackend {
    fn audit_batch(&self) -> Reply<'_, Next>;
    /// Hasta que se pida una lectura a mano.
    fn audit_wanted(&self) -> Reply<'_, ()>;
    fn audit_report(&self) -> Reply<'_, AuditReportDto>;
    fn run_audit(&self);
    fn set_audit_rule(&self, rule: AuditRule, level: RuleLevel) -> Reply<'_, ()>;
    fn calendar(&self) -> Reply<'_, CalendarDto>;
    fn save_expiration(&self, draft: ExpirationDraftDto) -> Reply<'_, u32>;
    fn delete_expiration(&self, id: u32) -> Reply<'_, ()>;
    fn export_calendar(&self, path: String) -> Reply<'_, CalendarExportDto>;
    fn inventory(&self) -> Reply<'_, InventoryDto>;
    fn set_repo_kept(&self, repo: RepoId, kept: bool) -> Reply<'_, ()>;
    fn set_inventory_months(&self, months: u16) -> Reply<'_, ()>;
}

/// Al guardar, lo que falla en el almacén es lo apuntado, no la caché.
fn calendar_code(error: CalendarError) -> ErrorCodeDto {
    use pluton_application::ports::CalendarFileError;
    match error {
        CalendarError::App(error) => code(error),
        CalendarError::Invalid(InvalidExpiration::Credential) => ErrorCodeDto::EntryCredential,
        CalendarError::Invalid(InvalidExpiration::Full) => ErrorCodeDto::EntryFull,
        CalendarError::Invalid(InvalidExpiration::Text | InvalidExpiration::Notice) => {
            ErrorCodeDto::EntryInvalid
        }
        CalendarError::File(CalendarFileError::Path) => ErrorCodeDto::ExportPath,
        CalendarError::File(CalendarFileError::Io) => ErrorCodeDto::ExportFailed,
    }
}

fn not_stored(error: ErrorCodeDto) -> ErrorCodeDto {
    match error {
        ErrorCodeDto::Data => ErrorCodeDto::StateNotSaved,
        other => other,
    }
}

impl<P: Ports> Core<P> {
    fn expirations(
        &self,
    ) -> GetExpirations<'_, P::Data, P::Config, P::Clock, pluton_adapters::LocalState> {
        GetExpirations {
            data: &self.data,
            config: &self.config,
            clock: &self.clock,
            state: &self.state,
        }
    }
}

impl<P: Ports> PlanningBackend for Core<P> {
    fn audit_batch(&self) -> Reply<'_, Next> {
        Box::pin(async move {
            let (since, mut tried) = {
                let mut sweep = self.audit.sweep();
                (sweep.since, std::mem::take(&mut sweep.tried))
            };
            let continuing = !tried.is_empty();
            let use_case = RunAudit {
                github: &self.github,
                secrets: &self.secrets,
                data: &self.data,
                config: &self.config,
                clock: &self.clock,
            };
            let run = use_case
                .execute(&Context::local(), since, BATCH, &mut tried)
                .await
                .map_err(code)?;
            let now = self.clock.now();
            let day = Date::local(now, self.clock.utc_offset(now)).0;
            let more = goes_on(&run);
            let mut sweep = self.audit.sweep();
            // El fallo de una cuenta no se olvida en las tandas siguientes del mismo repaso.
            let error = run.error.or(sweep.error.filter(|_| continuing));
            let changed = run.checked > 0 || sweep.running != more || sweep.error != error;
            sweep.running = more;
            sweep.error = error;
            if more {
                sweep.tried = tried;
            } else if sweep.since == since {
                sweep.since = None;
            }
            Ok(Next {
                changed,
                wait: if more { PAUSE } else { IDLE },
                day,
            })
        })
    }

    fn audit_wanted(&self) -> Reply<'_, ()> {
        Box::pin(async move {
            self.audit.wake.notified().await;
            Ok(())
        })
    }

    fn audit_report(&self) -> Reply<'_, AuditReportDto> {
        Box::pin(async move {
            let overview = GetAuditReport {
                data: &self.data,
                config: &self.config,
                state: &self.state,
            }
            .execute(&Context::local())
            .await
            .map_err(code)?;
            let sweep = self.audit.sweep();
            Ok(AuditReportDto::new(overview, sweep.running, sweep.error))
        })
    }

    fn run_audit(&self) {
        {
            let mut sweep = self.audit.sweep();
            sweep.since = Some(self.clock.now());
            sweep.tried.clear();
            sweep.running = true;
        }
        self.audit.wake.notify_one();
    }

    fn set_audit_rule(&self, rule: AuditRule, level: RuleLevel) -> Reply<'_, ()> {
        Box::pin(async move {
            SetAuditRule { state: &self.state }
                .execute(&Context::local(), rule, level)
                .await
                .map_err(|error| not_stored(code(error)))
        })
    }

    fn calendar(&self) -> Reply<'_, CalendarDto> {
        Box::pin(async move {
            let entries = self
                .expirations()
                .execute(&Context::local())
                .await
                .map_err(code)?;
            Ok(CalendarDto {
                entries: entries.into_iter().map(Into::into).collect(),
            })
        })
    }

    fn save_expiration(&self, draft: ExpirationDraftDto) -> Reply<'_, u32> {
        Box::pin(async move {
            let draft = pluton_application::ExpirationDraft {
                id: draft.id,
                name: draft.name,
                date: draft.date,
                purpose: draft.purpose,
                renew_at: draft.renew_at,
                notice_days: draft.notice_days,
            };
            SaveExpiration { state: &self.state }
                .execute(&Context::local(), draft)
                .await
                .map_err(|error| not_stored(calendar_code(error)))
        })
    }

    fn delete_expiration(&self, id: u32) -> Reply<'_, ()> {
        Box::pin(async move {
            RemoveExpiration { state: &self.state }
                .execute(&Context::local(), id)
                .await
                .map_err(|error| not_stored(code(error)))
        })
    }

    fn export_calendar(&self, path: String) -> Reply<'_, CalendarExportDto> {
        Box::pin(async move {
            let files = LocalCalendarFiles::new(crate::adapters::directory("HOME"));
            let export = ExportCalendar {
                list: self.expirations(),
                files: &files,
            };
            let (path, count) = export
                .execute(&Context::local(), path.trim())
                .await
                .map_err(calendar_code)?;
            Ok(CalendarExportDto {
                path,
                count: u32::try_from(count).unwrap_or(u32::MAX),
            })
        })
    }

    fn inventory(&self) -> Reply<'_, InventoryDto> {
        Box::pin(async move {
            let use_case = GetInventory {
                data: &self.data,
                config: &self.config,
                clock: &self.clock,
                state: &self.state,
            };
            let inventory = use_case.execute(&Context::local()).await.map_err(code)?;
            Ok(inventory.into())
        })
    }

    fn set_repo_kept(&self, repo: RepoId, kept: bool) -> Reply<'_, ()> {
        Box::pin(async move {
            let use_case = SetRepoKept {
                data: &self.data,
                config: &self.config,
                state: &self.state,
            };
            use_case
                .execute(&Context::local(), repo, kept)
                .await
                .map_err(code)
        })
    }

    fn set_inventory_months(&self, months: u16) -> Reply<'_, ()> {
        Box::pin(async move {
            SetInventoryMonths { state: &self.state }
                .execute(&Context::local(), months)
                .await
                .map_err(|error| not_stored(code(error)))
        })
    }
}

/// La tarea del auditor. Avisa cuando hay algo nuevo y cuando cambia el día, que es cuando una caducidad empieza a
/// tocar; el resto del tiempo duerme.
pub async fn run_audits(session: Arc<Session>, backend: Arc<dyn crate::backend::Backend>) {
    let mut last_day = None;
    let mut wait = FIRST;
    loop {
        tokio::select! {
            () = tokio::time::sleep(wait) => {}
            _ = backend.audit_wanted() => {}
        }
        match backend.audit_batch().await {
            Ok(next) => {
                let new_day = last_day
                    .replace(next.day)
                    .is_some_and(|day| day != next.day);
                if next.changed || new_day {
                    session.changed();
                }
                wait = next.wait;
            }
            Err(error) => {
                tracing::warn!(?error, "the audit could not run");
                wait = IDLE;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use pluton_application::AuditRun;
    use pluton_domain::sync::SyncError;

    use super::goes_on;

    #[test]
    fn an_account_that_fails_does_not_stop_the_sweep() {
        let run = |pending, error| AuditRun {
            checked: 0,
            pending,
            error,
        };

        assert!(goes_on(&run(3, Some(SyncError::Unauthorized))));
        assert!(!goes_on(&run(0, Some(SyncError::Unauthorized))));
        assert!(goes_on(&run(3, Some(SyncError::RateLimited))));
        assert!(!goes_on(&run(3, Some(SyncError::Keyring))));
    }
}
