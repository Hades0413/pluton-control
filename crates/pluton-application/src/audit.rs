//! El auditor: leer poco y de tarde en tarde ([`RunAudit`]) y juzgar con la caché ([`GetAuditReport`]).

use std::collections::hash_map::Entry;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::time::Duration;

use pluton_domain::access::Availability;
use pluton_domain::account::Account;
use pluton_domain::audit::{
    AuditFacts, AuditRule, Check, Contents, Evidence, Outcome, RuleLevel, RuleSettings,
    dependabot_yml, evaluate,
};
use pluton_domain::id::{AccountId, RepoId};
use pluton_domain::repo::{Repo, Visibility};
use pluton_domain::sync::SyncError;
use pluton_domain::time::{Timestamp, days};
use secrecy::SecretString;

use crate::context::Context;
use crate::error::AppError;
use crate::ports::{
    AuditSource, AuditStore, Clock, ConfigRepository, DataRepository, FetchError, PlanningStore,
    RepoDataState, RepoResource, SecretStore,
};
use crate::scope;

/// Cada cuánto se vuelve a mirar cada repositorio.
pub const DAILY: Duration = days(1);
/// El repositorio con lo que GitHub aplica por defecto a los demás de su propietario.
const COMMUNITY: &str = ".github";

pub struct RunAudit<'a, G, S, D, C, K> {
    pub github: &'a G,
    pub secrets: &'a S,
    pub data: &'a D,
    pub config: &'a C,
    pub clock: &'a K,
}

/// Cómo ha ido una tanda.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AuditRun {
    pub checked: usize,
    /// Los que quedan para las siguientes.
    pub pending: usize,
    pub error: Option<SyncError>,
}

/// Lo que ni se pide ni se guarda: a un archivado o a una copia no se les aplica ninguna regla.
fn audited(repo: &Repo) -> bool {
    !repo.archived && !repo.fork
}

impl<G, S, D, C, K> RunAudit<'_, G, S, D, C, K>
where
    G: AuditSource,
    S: SecretStore,
    D: DataRepository + AuditStore,
    C: ConfigRepository,
    K: Clock,
{
    /// Mira como mucho `limit` repositorios, de los que llevan más sin mirarse. Toca el que no se ha mirado nunca, hace
    /// más de [`DAILY`] o antes de `since` (cuando se pide a mano). `tried` acumula los intentados, para no repetir
    /// en la misma vuelta lo que falla. Los de una cuenta parada no gastan el cupo y se dan por intentados.
    ///
    /// Las exclusiones y los ocultos se vuelven a leer antes de pedir cada repositorio y antes de guardarlo.
    ///
    /// # Errors
    ///
    /// Si fallan la configuración o la caché.
    pub async fn execute(
        &self,
        ctx: &Context,
        since: Option<Timestamp>,
        limit: usize,
        tried: &mut HashSet<RepoId>,
    ) -> Result<AuditRun, AppError> {
        let rules = self.config.label_rules(ctx).await?;
        let accounts = scope::shown_accounts(self.data, self.config, ctx, &rules).await?;
        let repos = scope::repos(self.data, ctx, &accounts, &rules).await?;
        let known: HashMap<RepoId, AuditFacts> =
            self.data.audit_facts(ctx).await?.into_iter().collect();
        let now = self.clock.now();
        let mut due: Vec<&Repo> = repos
            .iter()
            .filter(|repo| audited(repo) && !tried.contains(&repo.id))
            .filter(|repo| {
                known.get(&repo.id).is_none_or(|facts| {
                    let at = facts.checked_at;
                    // Una fecha posterior a ahora es un reloj atrasado.
                    at > now || now.since(at) >= DAILY || since.is_some_and(|since| at < since)
                })
            })
            .collect();
        due.sort_by_key(|repo| (known.get(&repo.id).map(|facts| facts.checked_at), repo.id));

        let mut run = AuditRun::default();
        let mut tokens: HashMap<AccountId, Option<SecretString>> = HashMap::new();
        let mut stopped: HashSet<AccountId> = HashSet::new();
        let mut looked = 0;
        for &repo in &due {
            if looked >= limit {
                break;
            }
            if stopped.contains(&repo.account_id) {
                continue;
            }
            let Some(account) = accounts.iter().find(|each| each.id == repo.account_id) else {
                tried.insert(repo.id);
                continue;
            };
            if !self.still_shown(ctx, repo, account).await? {
                tried.insert(repo.id);
                continue;
            }
            if let Entry::Vacant(slot) = tokens.entry(account.id) {
                // Con el llavero cerrado no se le vuelve a pedir.
                let Ok(token) = self.secrets.token(ctx, &account.owner).await else {
                    run.error = Some(SyncError::Keyring);
                    break;
                };
                slot.insert(token);
            }
            let Some(Some(token)) = tokens.get(&account.id) else {
                run.error = Some(SyncError::Unauthorized);
                stopped.insert(account.id);
                continue;
            };
            looked += 1;
            tried.insert(repo.id);
            match self.github.audit(repo, known.get(&repo.id), token).await {
                Ok(reading) => {
                    if !self.still_shown(ctx, repo, account).await? {
                        continue;
                    }
                    let facts = AuditFacts {
                        checked_at: self.clock.now(),
                        contents: reading.contents,
                        protection: reading.protection,
                    };
                    self.data.save_audit_facts(ctx, repo.id, &facts).await?;
                    run.checked += 1;
                }
                Err(error) => {
                    let error = match error {
                        FetchError::Failed(error) => error,
                        FetchError::NoPermission => SyncError::Forbidden,
                        FetchError::Unavailable => SyncError::InvalidResponse,
                    };
                    run.error = Some(error);
                    if matches!(
                        error,
                        SyncError::Unauthorized
                            | SyncError::RateLimited
                            | SyncError::Network
                            | SyncError::Slow
                    ) {
                        stopped.insert(account.id);
                    }
                }
            }
        }
        tried.extend(
            due.iter()
                .filter(|repo| stopped.contains(&repo.account_id))
                .map(|repo| repo.id),
        );
        run.pending = due.iter().filter(|repo| !tried.contains(&repo.id)).count();
        Ok(run)
    }

    /// Si, con las reglas y los ocultos de este momento, todavía se puede pedir y guardar.
    async fn still_shown(
        &self,
        ctx: &Context,
        repo: &Repo,
        account: &Account,
    ) -> Result<bool, AppError> {
        let rules = self.config.label_rules(ctx).await?;
        let hidden = self.config.preferences(ctx).await?.hidden_owners;
        // Desconectada a mitad de tanda, su token retirado no se usa más.
        let connected = self
            .data
            .accounts(ctx)
            .await?
            .iter()
            .any(|each| each.id == account.id && each.owner == account.owner);
        Ok(connected
            && !rules.is_owner_excluded(&account.owner)
            && !rules.is_excluded(&repo.owner, &repo.name)
            && !hidden.contains(&account.owner))
    }
}

/// Un repositorio y sus comprobaciones, en el orden de lo que más protege.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepoAudit {
    pub repo: Repo,
    pub checked_at: Option<Timestamp>,
    pub checks: Vec<Check>,
    /// El `dependabot.yml` que se propone, si la regla falla.
    pub dependabot_yml: Option<String>,
}

/// Cuántos repositorios hay en cada estado de una regla.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RuleSummary {
    pub rule: AuditRule,
    pub level: RuleLevel,
    pub failing: usize,
    pub passing: usize,
    pub unknown: usize,
    pub not_applicable: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditOverview {
    /// Primero los que tienen más cosas importantes sin cumplir.
    pub repos: Vec<RepoAudit>,
    /// Todas las reglas, también las apagadas. Primero lo que falta en más repositorios, por nivel.
    pub rules: Vec<RuleSummary>,
    /// Aún sin mirar.
    pub pending: usize,
    /// La lectura más antigua.
    pub checked_at: Option<Timestamp>,
}

pub struct GetAuditReport<'a, D, C, P> {
    pub data: &'a D,
    pub config: &'a C,
    pub state: &'a P,
}

impl<D, C, P> GetAuditReport<'_, D, C, P>
where
    D: DataRepository + AuditStore,
    C: ConfigRepository,
    P: PlanningStore,
{
    /// Solo con la caché. Lo excluido y lo oculto no salen.
    ///
    /// # Errors
    ///
    /// Si fallan la configuración, la caché o lo guardado.
    pub async fn execute(&self, ctx: &Context) -> Result<AuditOverview, AppError> {
        let rules = self.config.label_rules(ctx).await?;
        let accounts = scope::shown_accounts(self.data, self.config, ctx, &rules).await?;
        let repos = scope::repos(self.data, ctx, &accounts, &rules).await?;
        let facts: HashMap<RepoId, AuditFacts> =
            self.data.audit_facts(ctx).await?.into_iter().collect();
        let states: HashMap<(RepoId, RepoResource), RepoDataState> = self
            .data
            .repo_data_states(ctx)
            .await?
            .into_iter()
            .map(|status| ((status.repo, status.resource), status.state))
            .collect();
        let settings = self.state.planning(ctx).await?.rules;
        let inherited = inheriting(&repos, &facts);

        let available = |repo: RepoId, resource| match states.get(&(repo, resource)) {
            Some(RepoDataState::Synced) => Availability::Known(()),
            Some(RepoDataState::NoPermission) => Availability::NoPermission,
            Some(RepoDataState::Unavailable) => Availability::Unavailable,
            None => Availability::NotSynced,
        };
        let mut pending = 0;
        let mut checked_at: Option<Timestamp> = None;
        let mut audits: Vec<RepoAudit> = repos
            .into_iter()
            .map(|repo| {
                let found = facts.get(&repo.id);
                if audited(&repo) {
                    match found {
                        Some(found) => {
                            let at = found.checked_at;
                            checked_at = Some(checked_at.map_or(at, |old| old.min(at)));
                        }
                        None => pending += 1,
                    }
                }
                let checks = evaluate(
                    &Evidence {
                        repo: &repo,
                        facts: found,
                        inherits_security_policy: inherited
                            .get(&repo.account_id)
                            .copied()
                            .unwrap_or(Some(false)),
                        dependabot_alerts: available(repo.id, RepoResource::DependabotAlerts),
                        secret_alerts: available(repo.id, RepoResource::SecretAlerts),
                    },
                    &settings,
                );
                let wants_file = checks.iter().any(|check| {
                    check.rule == AuditRule::DependabotConfig && check.outcome == Outcome::Fail
                });
                let dependabot_yml =
                    found
                        .filter(|_| wants_file)
                        .and_then(|found| match &found.contents {
                            Contents::Read {
                                files, workflows, ..
                            } => Some(dependabot_yml(&files.ecosystems(!workflows.is_empty()))),
                            Contents::Empty | Contents::NoPermission => None,
                        });
                RepoAudit {
                    checked_at: found.map(|found| found.checked_at),
                    checks,
                    dependabot_yml,
                    repo,
                }
            })
            .collect();
        let rules = summary(&audits, &settings);
        audits.sort_by_cached_key(|audit| {
            let failing = |level| {
                audit
                    .checks
                    .iter()
                    .filter(|check| check.level == level && check.outcome == Outcome::Fail)
                    .count()
            };
            (
                std::cmp::Reverse((
                    failing(RuleLevel::Important),
                    failing(RuleLevel::Recommended),
                )),
                audit.repo.owner.to_lowercase(),
                audit.repo.name.to_lowercase(),
            )
        });
        Ok(AuditOverview {
            repos: audits,
            rules,
            pending,
            checked_at,
        })
    }
}

/// Lo que aporta el repositorio público `.github` de cada propietario que lo tiene: si trae un SECURITY.md, o `None`
/// si no se ha podido saber.
fn inheriting(
    repos: &[Repo],
    facts: &HashMap<RepoId, AuditFacts>,
) -> HashMap<AccountId, Option<bool>> {
    repos
        .iter()
        .filter(|repo| repo.name == COMMUNITY && repo.visibility == Visibility::Public)
        .map(|repo| {
            let has = match facts.get(&repo.id).map(|facts| &facts.contents) {
                Some(Contents::Read { files, .. }) => {
                    (files.security_policy || !files.partial).then_some(files.security_policy)
                }
                Some(Contents::Empty) => Some(false),
                Some(Contents::NoPermission) | None => None,
            };
            (repo.account_id, has)
        })
        .collect()
}

fn summary(audits: &[RepoAudit], settings: &RuleSettings) -> Vec<RuleSummary> {
    let mut found: BTreeMap<AuditRule, RuleSummary> = AuditRule::ALL
        .into_iter()
        .map(|rule| {
            let empty = RuleSummary {
                rule,
                level: settings.level(rule),
                failing: 0,
                passing: 0,
                unknown: 0,
                not_applicable: 0,
            };
            (rule, empty)
        })
        .collect();
    for check in audits.iter().flat_map(|audit| &audit.checks) {
        if let Some(each) = found.get_mut(&check.rule) {
            match check.outcome {
                Outcome::Pass => each.passing += 1,
                Outcome::Fail => each.failing += 1,
                Outcome::Unknown(_) => each.unknown += 1,
                Outcome::NotApplicable(_) => each.not_applicable += 1,
            }
        }
    }
    let mut rules: Vec<RuleSummary> = found.into_values().collect();
    rules.sort_by_key(|each| (each.level, std::cmp::Reverse(each.failing), each.rule));
    rules
}

/// Cambia el nivel de una regla, o la apaga.
pub struct SetAuditRule<'a, P> {
    pub state: &'a P,
}

impl<P: PlanningStore> SetAuditRule<'_, P> {
    /// # Errors
    ///
    /// Si no se puede guardar.
    pub async fn execute(
        &self,
        ctx: &Context,
        rule: AuditRule,
        level: RuleLevel,
    ) -> Result<(), AppError> {
        self.state
            .update_planning(ctx, |planning| planning.rules.set(rule, level))
            .await?;
        Ok(())
    }
}
