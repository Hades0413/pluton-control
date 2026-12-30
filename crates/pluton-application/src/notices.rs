//! Qué avisar ahora. Compara la bandeja con lo recordado; quien lo llama solo pone el texto y lo envía.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::time::Duration;

use pluton_domain::id::{AccountId, RepoId};
use pluton_domain::inbox::InboxItem;
use pluton_domain::notice::{NoticeClass, NoticeMemory, Observation, SETTLE, Seen};

use crate::context::Context;
use crate::error::AppError;
use crate::ports::{
    Clock, ConfigRepository, DataRepository, NoticeStore, RepoDataState, RepoResource, TriageStore,
};
use crate::scope;
use crate::today::GetTodayInbox;

/// Lo apuntado por la persona no es de ninguna cuenta; ningún identificador de GitHub es cero.
const OWN: AccountId = AccountId(0);
/// Tope entre revisiones con algo pendiente: el temporizador no avanza con el equipo suspendido.
const MAX_WAIT: Duration = Duration::from_mins(5);

pub struct AnnounceNews<'a, D, C, K, T> {
    pub data: &'a D,
    pub config: &'a C,
    pub clock: &'a K,
    pub state: &'a T,
}

/// Lo que se sabe del escritorio en este momento.
#[derive(Debug, Clone, Copy)]
pub struct Conditions {
    /// Minutos desde la medianoche local.
    pub minute: u16,
    /// La ventana está a la vista y con el foco: no hace falta avisar.
    pub watching: bool,
}

/// Un aviso, sin textos. Nunca lleva detalles de lo encontrado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Digest {
    /// Cuántos hay de cada clase, en el orden de la bandeja.
    pub counts: Vec<(NoticeClass, u32)>,
    /// `propietario/repositorio`, solo si se ha activado.
    pub repos: Vec<String>,
    /// La clave del elemento, si es uno solo.
    pub single: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Announcement {
    pub digest: Option<Digest>,
    /// Hay algo esperando: volver a mirar dentro de este plazo.
    pub wake_in: Option<Duration>,
}

/// Los datos de repositorio de los que salen las clases que se avisan.
fn class_of(resource: RepoResource) -> Option<NoticeClass> {
    match resource {
        RepoResource::SecretAlerts => Some(NoticeClass::LeakedSecret),
        RepoResource::DependabotAlerts => Some(NoticeClass::CriticalAlert),
        RepoResource::Runs => Some(NoticeClass::BrokenCi),
        RepoResource::Deployments => Some(NoticeClass::FailedDeployment),
        RepoResource::PullRequests => None,
    }
}

impl<D, C, K, T> AnnounceNews<'_, D, C, K, T>
where
    D: DataRepository,
    C: ConfigRepository,
    K: Clock,
    T: TriageStore + NoticeStore,
{
    /// Lo que se avise queda guardado antes de devolverlo: tras reiniciar no se repite.
    ///
    /// # Errors
    ///
    /// Si fallan la configuración o la caché, o no se puede guardar lo recordado: entonces no se avisa.
    pub async fn execute(
        &self,
        ctx: &Context,
        conditions: Conditions,
    ) -> Result<Announcement, AppError> {
        let preferences = self.config.preferences(ctx).await?.notices;
        let inbox = GetTodayInbox {
            data: self.data,
            config: self.config,
            clock: self.clock,
            triage: self.state,
        }
        .execute(ctx, Duration::ZERO)
        .await?;
        let rules = self.config.label_rules(ctx).await?;
        let repos = scope::repos(self.data, ctx, &inbox.accounts, &rules).await?;
        let account_of: HashMap<RepoId, AccountId> = repos
            .iter()
            .map(|repo| (repo.id, repo.account_id))
            .collect();
        let data = self
            .data
            .repo_data_states(ctx)
            .await?
            .into_iter()
            .filter(|status| {
                status.state == RepoDataState::Synced && account_of.contains_key(&status.repo)
            })
            .filter_map(|status| {
                Some((status.repo, class_of(status.resource)?, status.updated_at?))
            })
            .collect();
        let items = inbox
            .items
            .iter()
            .map(|item| (item, false))
            .chain(inbox.postponed.iter().map(|each| (&each.item, true)))
            .filter_map(|(item, postponed)| {
                let account = match item {
                    InboxItem::Token { account_id, .. } => *account_id,
                    InboxItem::Expiration { .. } => OWN,
                    _ => *account_of.get(&item.repo()?.id)?,
                };
                Some(Seen {
                    item,
                    account,
                    postponed,
                })
            })
            .collect();

        // Lo que no se puede leer se trata como vacío: empieza de cero, sin avisar de lo viejo.
        let stored = self.state.notice_memory(ctx).await;
        let mut memory = stored.clone().unwrap_or_default();
        let now = self.clock.now();
        memory.observe(
            &Observation {
                accounts: inbox
                    .accounts
                    .iter()
                    .map(|account| account.id)
                    .chain([OWN])
                    .collect(),
                items,
                data,
            },
            now,
        );

        let mut announcement = Announcement::default();
        if !preferences.enabled || conditions.watching {
            memory.discard_pending();
        } else {
            let visible: HashSet<String> = inbox.items.iter().map(InboxItem::key).collect();
            memory.retain_pending(|key, known| {
                !preferences.muted.contains(&known.class) && visible.contains(key)
            });
            if let Some(first) = memory.pending_since {
                let waited = now.since(first);
                let quiet = preferences
                    .quiet
                    .filter(|quiet| quiet.contains(conditions.minute));
                if let Some(quiet) = quiet {
                    announcement.wake_in = Some(quiet.left(conditions.minute).min(MAX_WAIT));
                } else if waited < SETTLE {
                    announcement.wake_in = Some(SETTLE.saturating_sub(waited));
                } else {
                    announcement.digest = Some(digest(&memory, preferences.repo_names));
                    memory.discard_pending();
                }
            }
        }
        if stored.as_ref() != Ok(&memory) {
            self.state.save_notice_memory(ctx, &memory).await?;
        }
        Ok(announcement)
    }
}

fn digest(memory: &NoticeMemory, names: bool) -> Digest {
    let pending: Vec<_> = memory
        .pending
        .iter()
        .filter_map(|key| Some((key, memory.known.get(key)?)))
        .collect();
    let counts = NoticeClass::ALL
        .into_iter()
        .filter_map(|class| {
            let found = pending
                .iter()
                .filter(|(_, known)| known.class == class)
                .count();
            (found > 0).then(|| (class, u32::try_from(found).unwrap_or(u32::MAX)))
        })
        .collect();
    let repos: BTreeSet<String> = pending
        .iter()
        .filter(|(_, known)| names && !known.owner.is_empty())
        .map(|(_, known)| match &known.repo {
            Some(repo) => format!("{}/{repo}", known.owner),
            None => known.owner.clone(),
        })
        .collect();
    Digest {
        counts,
        repos: repos.into_iter().collect(),
        single: match pending.as_slice() {
            [(key, _)] => Some((*key).clone()),
            _ => None,
        },
    }
}
