//! Posponer, ocultar y recuperar elementos de «Hoy», y olvidar lo de lo excluido. Todo es local: nada sale a GitHub.

use std::collections::HashSet;
use std::time::Duration;

use pluton_domain::triage::Postpone;

use crate::context::Context;
use crate::error::AppError;
use crate::ports::{Clock, ConfigRepository, DataRepository, NoticeStore, TriageStore};
use crate::scope;
use crate::today::GetTodayInbox;

pub struct PostponeItems<'a, D, C, K, T> {
    pub data: &'a D,
    pub config: &'a C,
    pub clock: &'a K,
    pub triage: &'a T,
}

impl<D: DataRepository, C: ConfigRepository, K: Clock, T: TriageStore>
    PostponeItems<'_, D, C, K, T>
{
    /// Aparta los elementos de «Hoy» con esas claves; las que ya no estén se ignoran. Devuelve cuántos.
    ///
    /// # Errors
    ///
    /// Si se pide ocultar sin plazo un secreto, o fallan la configuración, la caché o lo guardado.
    pub async fn execute(
        &self,
        ctx: &Context,
        keys: &[String],
        how: Postpone,
    ) -> Result<usize, AppError> {
        let inbox = GetTodayInbox {
            data: self.data,
            config: self.config,
            clock: self.clock,
            triage: self.triage,
        }
        .execute(ctx, Duration::ZERO)
        .await?;
        let keys: HashSet<&str> = keys.iter().map(String::as_str).collect();
        let chosen: Vec<_> = inbox
            .items
            .into_iter()
            .chain(inbox.postponed.into_iter().map(|each| each.item))
            .filter(|item| keys.contains(item.key().as_str()))
            .collect();
        let now = self.clock.now();
        self.triage
            .update_triage(ctx, move |triage| triage.postpone(&chosen, how, now))
            .await?
            .map_err(|_| AppError::SecretNeedsDate)
    }
}

/// Vuelve a enseñar lo apartado.
///
/// # Errors
///
/// Si no se puede guardar.
pub async fn restore_items<T: TriageStore>(
    triage: &T,
    ctx: &Context,
    keys: Vec<String>,
) -> Result<(), AppError> {
    triage
        .update_triage(ctx, move |triage| triage.restore(&keys))
        .await?;
    Ok(())
}

/// Borra ya lo guardado de lo que `labels.toml` excluye: la caché, las decisiones y lo recordado para los avisos.
pub struct ForgetExcluded<'a, D, C, T> {
    pub data: &'a D,
    pub config: &'a C,
    pub state: &'a T,
}

impl<D: DataRepository, C: ConfigRepository, T: TriageStore + NoticeStore>
    ForgetExcluded<'_, D, C, T>
{
    /// # Errors
    ///
    /// Si fallan la configuración, la caché o lo guardado.
    pub async fn execute(&self, ctx: &Context) -> Result<(), AppError> {
        let rules = self.config.label_rules(ctx).await?;
        let accounts = scope::accounts(self.data, ctx).await?;
        scope::forget_excluded(self.data, ctx, &accounts, &rules).await?;
        let gone = |owner: &str, repo: Option<&str>| match repo {
            Some(repo) => rules.is_excluded(owner, repo),
            None => rules.is_owner_excluded(owner),
        };
        self.state
            .update_triage(ctx, |triage| triage.forget(gone))
            .await?;
        // Sin memoria legible no hay nada que olvidar.
        if let Ok(mut memory) = self.state.notice_memory(ctx).await {
            let before = memory.clone();
            memory.forget(gone);
            if memory != before {
                self.state.save_notice_memory(ctx, &memory).await?;
            }
        }
        Ok(())
    }
}
