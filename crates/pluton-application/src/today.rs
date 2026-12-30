//! La bandeja «Hoy», calculada solo con la caché y con lo que la persona ha apartado.

use std::time::Duration;

use pluton_domain::account::Account;
use pluton_domain::expiry::Date;
use pluton_domain::inbox::{InboxItem, InboxSources, expiration_items, sort, today};
use pluton_domain::status::{IconColor, all_good, icon_color};
use pluton_domain::sync::{Resource, SyncState};
use pluton_domain::triage::{Postponed, Triage};

use crate::context::Context;
use crate::error::AppError;
use crate::ports::{Clock, ConfigRepository, DataRepository, TriageStore};
use crate::{scope, status};

pub struct GetTodayInbox<'a, D, C, K, T> {
    pub data: &'a D,
    pub config: &'a C,
    pub clock: &'a K,
    pub triage: &'a T,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TodayInbox {
    /// Lo que se ve: sin lo pospuesto ni lo oculto.
    pub items: Vec<InboxItem>,
    /// Lo apartado que seguiría en la bandeja, en el mismo orden.
    pub postponed: Vec<Postponed>,
    /// `false` si lo guardado no se pudo leer: entonces no se aparta nada.
    pub triage_readable: bool,
    /// Las cuentas que entran.
    pub accounts: Vec<Account>,
    /// Todas las fuentes esperadas, también las que nunca se han sincronizado.
    pub sources: Vec<SyncState>,
    /// Nada pendiente y nada apartado.
    pub all_good: bool,
    /// Solo por lo que se ve.
    pub icon: IconColor,
}

impl<D: DataRepository, C: ConfigRepository, K: Clock, T: TriageStore>
    GetTodayInbox<'_, D, C, K, T>
{
    /// `max_age` es la antigüedad a partir de la cual los datos se consideran caducados.
    ///
    /// # Errors
    ///
    /// Si fallan la configuración o la caché, o la cuenta del contexto no existe.
    pub async fn execute(&self, ctx: &Context, max_age: Duration) -> Result<TodayInbox, AppError> {
        let rules = self.config.label_rules(ctx).await?;
        let accounts = scope::shown_accounts(self.data, self.config, ctx, &rules).await?;
        let repos = scope::repos(self.data, ctx, &accounts, &rules).await?;
        let alerts = self.data.alerts(ctx).await?;
        let pull_requests = self.data.pull_requests(ctx).await?;
        let runs = self.data.deciding_runs(ctx).await?;
        let deployments = self.data.deployments(ctx).await?;
        let states = self.data.sync_states(ctx).await?;
        let now = self.clock.now();

        let mut all = today(
            &InboxSources {
                accounts: &accounts,
                repos: &repos,
                alerts: &alerts,
                pull_requests: &pull_requests,
                runs: &runs,
                deployments: &deployments,
            },
            &rules,
            now,
        );
        // Lo apuntado es de la persona, no de una cuenta: mirando una sola no sale.
        let mut entries_readable = true;
        if ctx.account.is_none() {
            match self.triage.expirations(ctx).await {
                Ok(entries) => {
                    let day = Date::local(now, self.clock.utc_offset(now));
                    all.extend(expiration_items(&entries, day));
                    sort(&mut all);
                }
                Err(_) => entries_readable = false,
            }
        }
        let stored = self.triage.triage(ctx).await;
        let triage_readable = stored.is_ok();
        let (items, postponed) = stored.unwrap_or_else(|_| Triage::default()).split(all, now);
        let sources = status::expected_sources(&accounts, &Resource::ALL, &states);
        // Un repositorio recién descubierto y sin consultar no está cubierto por las fuentes correctas anteriores.
        let pending = status::pending_repos(
            &repos,
            &Resource::ALL,
            &self.data.repo_data_states(ctx).await?,
        );

        Ok(TodayInbox {
            all_good: entries_readable
                && pending == 0
                && postponed.is_empty()
                && all_good(&items, &sources),
            icon: icon_color(&items, &sources, now, max_age),
            items,
            postponed,
            triage_readable,
            accounts,
            sources,
        })
    }
}
