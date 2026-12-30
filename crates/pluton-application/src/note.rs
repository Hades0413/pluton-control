//! La nota semanal: se arma solo con la caché, sin IA y sin red.

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use pluton_domain::id::RepoId;
use pluton_domain::inbox::InboxItem;
use pluton_domain::note::{NoteSources, file_name, heading, merge, render};
use pluton_domain::preferences::Preferences;
use pluton_domain::repo::Repo;
use pluton_domain::sync::Resource;
use pluton_domain::time::{IsoWeek, Timestamp};

use crate::context::Context;
use crate::error::AppError;
use crate::ports::{
    Clock, ConfigRepository, DataRepository, NoteFileError, NoteFiles, NoteStore, RepoDataState,
    RepoResource, TriageStore,
};
use crate::repos::ListRepoHealth;
use crate::scope;
use crate::today::GetTodayInbox;

/// La escritura automática espera a tener datos de, como mucho, este tiempo.
const FRESH: Duration = Duration::from_hours(24);

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum NoteError {
    #[error(transparent)]
    App(#[from] AppError),
    #[error(transparent)]
    File(#[from] NoteFileError),
    #[error("no folder has been chosen for the note")]
    NotConfigured,
}

impl From<crate::ports::DataError> for NoteError {
    fn from(error: crate::ports::DataError) -> Self {
        Self::App(error.into())
    }
}

impl From<crate::ports::ConfigError> for NoteError {
    fn from(error: crate::ports::ConfigError) -> Self {
        Self::App(error.into())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WrittenNote {
    pub path: String,
    pub week: IsoWeek,
}

pub struct WeeklyNote<'a, D, C, K, T, N, F> {
    pub data: &'a D,
    pub config: &'a C,
    pub clock: &'a K,
    pub triage: &'a T,
    pub store: &'a N,
    pub files: &'a F,
}

fn resource(resource: RepoResource) -> Resource {
    match resource {
        RepoResource::DependabotAlerts => Resource::DependabotAlerts,
        RepoResource::SecretAlerts => Resource::SecretAlerts,
        RepoResource::PullRequests => Resource::PullRequests,
        RepoResource::Runs => Resource::Runs,
        RepoResource::Deployments => Resource::Deployments,
    }
}

impl<D, C, K, T, N, F> WeeklyNote<'_, D, C, K, T, N, F>
where
    D: DataRepository,
    C: ConfigRepository,
    K: Clock,
    T: TriageStore,
    N: NoteStore,
    F: NoteFiles,
{
    /// Datos con respuesta, con su fecha.
    async fn covered(
        &self,
        ctx: &Context,
    ) -> Result<HashMap<(RepoId, Resource), Timestamp>, NoteError> {
        Ok(self
            .data
            .repo_data_states(ctx)
            .await?
            .into_iter()
            .filter(|status| status.state == RepoDataState::Synced)
            .filter_map(|status| {
                Some(((status.repo, resource(status.resource)), status.updated_at?))
            })
            .collect())
    }

    /// Escribe la nota de esta semana.
    ///
    /// # Errors
    ///
    /// Si no hay carpeta, fallan los datos locales o el archivo no se puede escribir sin pisar nada ajeno.
    pub async fn write(&self, ctx: &Context) -> Result<WrittenNote, NoteError> {
        let preferences = self.config.preferences(ctx).await?;
        self.write_with(ctx, &preferences).await
    }

    /// La escritura sola: una vez por semana, si está activada y hay datos recientes. `None` si no tocaba.
    ///
    /// # Errors
    ///
    /// Los de [`Self::write`].
    pub async fn write_if_due(&self, ctx: &Context) -> Result<Option<WrittenNote>, NoteError> {
        let preferences = self.config.preferences(ctx).await?;
        let settings = &preferences.note;
        if !settings.automatic || settings.folder.is_empty() {
            return Ok(None);
        }
        let now = self.clock.now();
        let week = IsoWeek::of(now).to_string();
        if self.store.note_state(ctx).await?.automatic_week.as_ref() == Some(&week) {
            return Ok(None);
        }
        let fresh = self
            .covered(ctx)
            .await?
            .values()
            .any(|&at| now.since(at) <= FRESH);
        if !fresh {
            return Ok(None);
        }
        let written = self.write_with(ctx, &preferences).await?;
        self.store
            .update_note(ctx, move |state| state.automatic_week = Some(week))
            .await?;
        Ok(Some(written))
    }

    async fn write_with(
        &self,
        ctx: &Context,
        preferences: &Preferences,
    ) -> Result<WrittenNote, NoteError> {
        let settings = &preferences.note;
        if settings.folder.is_empty() || !settings.is_valid() {
            return Err(NoteError::NotConfigured);
        }
        let rules = self.config.label_rules(ctx).await?;
        // Ya sin excluidos ni ocultos.
        let repos: Vec<Repo> = ListRepoHealth {
            data: self.data,
            config: self.config,
        }
        .execute(ctx)
        .await?
        .into_iter()
        .map(|each| each.repo)
        .collect();
        let inbox = GetTodayInbox {
            data: self.data,
            config: self.config,
            clock: self.clock,
            triage: self.triage,
        }
        .execute(ctx, FRESH)
        .await?;
        // Lo pospuesto sigue pendiente.
        let items: Vec<&InboxItem> = inbox
            .items
            .iter()
            .chain(inbox.postponed.iter().map(|each| &each.item))
            .collect();
        let visible: HashSet<RepoId> = repos.iter().map(|repo| repo.id).collect();
        let mut covered = self.covered(ctx).await?;
        covered.retain(|&(repo, _), _| visible.contains(&repo));

        // Lo guardado de repositorios que ya no están se olvida antes de comparar.
        let known = scope::repos(
            self.data,
            ctx,
            &scope::accounts(self.data, ctx).await?,
            &rules,
        )
        .await?;
        let cached: HashSet<RepoId> = known.iter().map(|repo| repo.id).collect();
        let state = self
            .store
            .update_note(ctx, move |state| {
                state.retain(|repo| cached.contains(&repo));
                state.clone()
            })
            .await?;

        let now = self.clock.now();
        let week = IsoWeek::of(now);
        let sources = NoteSources {
            now,
            repos: &repos,
            rules: &rules,
            items: &items,
            covered: &covered,
            previous: state.week(IsoWeek::before(now)),
            complete: inbox
                .sources
                .iter()
                .all(pluton_domain::sync::SyncState::last_attempt_succeeded),
            language: preferences.language,
            hide_private_names: settings.hide_private_names,
            hidden_owners: &preferences.hidden_owners.0,
            known: &known,
        };
        let block = render(&sources);
        let heading = heading(week, preferences.language);
        let path = self
            .files
            .rewrite(
                &settings.folder,
                &file_name(week),
                Box::new(move |existing| merge(existing, &heading, &block)),
            )
            .await?;
        let snapshot = sources.snapshot();
        self.store
            .update_note(ctx, move |state| state.record(snapshot))
            .await?;
        Ok(WrittenNote { path, week })
    }
}
