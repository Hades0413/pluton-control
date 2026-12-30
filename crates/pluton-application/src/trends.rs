//! La foto diaria para «Tendencias»: se calcula con la caché, con las mismas exclusiones que «Repos», y guarda solo
//! números.

use pluton_domain::labels::{LabelRules, Scope};
use pluton_domain::repo::RepoHealth;
use pluton_domain::trend::{Snapshot, snapshot};

use crate::context::Context;
use crate::error::AppError;
use crate::ports::{Clock, ConfigRepository, DataRepository, TrendStore};
use crate::repos::ListRepoHealth;
use crate::scope;

const DAY: i64 = 24 * 60 * 60;

/// Días desde 1970 en la hora local; `utc_offset` son los segundos que van por delante de UTC.
#[must_use]
pub fn local_day(now: i64, utc_offset: i64) -> i32 {
    let day = now.saturating_add(utc_offset).div_euclid(DAY);
    i32::try_from(day).unwrap_or(i32::MAX)
}

/// Marca de lo que se cuenta: exclusiones, propietarios ocultos y cuentas. Son 16 bits a propósito: bastan para notar
/// un cambio y no permiten reconstruir ningún nombre.
fn scope_mark(rules: &LabelRules, hidden: &[String], accounts: &[u64]) -> u16 {
    let mut parts: Vec<String> = rules
        .excluded
        .iter()
        .map(|scope| match scope {
            Scope::Owner(owner) => format!("o:{owner}"),
            Scope::Repo { owner, name } => format!("r:{owner}/{name}"),
        })
        .chain(hidden.iter().map(|owner| format!("h:{owner}")))
        .chain(accounts.iter().map(|id| format!("a:{id}")))
        .map(|part| part.to_ascii_lowercase())
        .collect();
    parts.sort_unstable();
    parts.dedup();
    // FNV-1a: estable entre versiones.
    let hash = parts
        .iter()
        .flat_map(|part| part.bytes().chain([0]))
        .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
        });
    let folded = hash ^ (hash >> 16) ^ (hash >> 32) ^ (hash >> 48);
    let [low, high, ..] = folded.to_le_bytes();
    u16::from_le_bytes([low, high])
}

pub struct Trends<'a, D, C, K, S> {
    pub data: &'a D,
    pub config: &'a C,
    pub clock: &'a K,
    pub store: &'a S,
}

impl<D: DataRepository, C: ConfigRepository, K: Clock, S: TrendStore> Trends<'_, D, C, K, S> {
    /// Anota la foto de hoy. Sin ninguna lectura reciente no añade nada, y si lo que se cuenta ha cambiado quita la
    /// que hubiera de hoy, que aún contaba lo de antes.
    ///
    /// # Errors
    ///
    /// Si fallan la configuración, la caché o el almacén. Con las exclusiones ilegibles no se anota nada.
    pub async fn record(&self, ctx: &Context, utc_offset: i64) -> Result<(), AppError> {
        let rules = self.config.label_rules(ctx).await?;
        let hidden = self.config.preferences(ctx).await?.hidden_owners.0;
        let accounts: Vec<u64> = scope::shown_accounts(self.data, self.config, ctx, &rules)
            .await?
            .iter()
            .map(|account| account.id.0)
            .collect();
        let health: Vec<RepoHealth> = ListRepoHealth {
            data: self.data,
            config: self.config,
        }
        .execute(ctx)
        .await?
        .into_iter()
        .map(|overview| overview.health)
        .collect();
        let now = self.clock.now();
        let taken = snapshot(
            local_day(now.0, utc_offset),
            scope_mark(&rules, &hidden, &accounts),
            &health,
            now,
        );
        self.store.record_trend(ctx, taken).await?;
        Ok(())
    }

    /// Lo guardado, del día más antiguo al más reciente.
    ///
    /// # Errors
    ///
    /// Si el almacén no se puede leer.
    pub async fn history(&self, ctx: &Context) -> Result<Vec<Snapshot>, AppError> {
        Ok(self.store.trends(ctx).await?)
    }
}
