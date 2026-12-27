//! La bandeja «Hoy», calculada solo con la caché.

use std::time::Duration;

use pluton_domain::inbox::{InboxItem, InboxSources, today};
use pluton_domain::status::{IconColor, all_good, icon_color};
use pluton_domain::sync::{Resource, SyncState};

use crate::context::Context;
use crate::error::AppError;
use crate::ports::{Clock, ConfigRepository, DataRepository};
use crate::{scope, status};

pub struct GetTodayInbox<'a, D, C, K> {
    pub data: &'a D,
    pub config: &'a C,
    pub clock: &'a K,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TodayInbox {
    pub items: Vec<InboxItem>,
    /// Todas las fuentes esperadas, también las que nunca se han sincronizado.
    pub sources: Vec<SyncState>,
    pub all_good: bool,
    pub icon: IconColor,
}

impl<D: DataRepository, C: ConfigRepository, K: Clock> GetTodayInbox<'_, D, C, K> {
    /// `max_age` es la antigüedad a partir de la cual los datos se consideran caducados.
    ///
    /// # Errors
    ///
    /// Si fallan la configuración o la caché, o la cuenta del contexto no existe.
    pub async fn execute(&self, ctx: &Context, max_age: Duration) -> Result<TodayInbox, AppError> {
        let rules = self.config.label_rules(ctx).await?;
        let mut accounts = scope::accounts(self.data, ctx).await?;
        accounts.retain(|account| !rules.is_owner_excluded(&account.owner));
        let repos = scope::repos(self.data, ctx, &accounts, &rules).await?;
        let alerts = self.data.alerts(ctx).await?;
        let pull_requests = self.data.pull_requests(ctx).await?;
        let runs = self.data.runs(ctx).await?;
        let deployments = self.data.deployments(ctx).await?;
        let states = self.data.sync_states(ctx).await?;
        let now = self.clock.now();

        let items = today(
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
        let sources = status::expected_sources(&accounts, &Resource::ALL, &states);
        // Un repositorio recién descubierto y sin consultar no está cubierto por las fuentes correctas anteriores.
        let pending = status::pending_repos(
            &repos,
            &Resource::ALL,
            &self.data.repo_data_states(ctx).await?,
        );

        Ok(TodayInbox {
            all_good: pending == 0 && all_good(&items, &sources),
            icon: icon_color(&items, &sources, now, max_age),
            items,
            sources,
        })
    }
}
