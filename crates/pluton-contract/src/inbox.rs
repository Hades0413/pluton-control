use std::time::Duration;

use pluton_domain::alert::Severity;
use pluton_domain::inbox::{InboxItem, Priority, RepoRef};
use pluton_domain::repo::Repo;
use pluton_domain::status::{IconColor, all_good, icon_color};
use pluton_domain::sync::SyncState;
use pluton_domain::time::Timestamp;
use pluton_domain::triage::{Postpone, Postponed};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::account::TokenIssueDto;

mirror_enum!(SeverityDto as "Severity" from Severity { Low, Medium, High, Critical });
mirror_enum!(IconColorDto as "IconColor" from IconColor { Red, Yellow, Green });

mirror_enum!(PriorityDto as "Priority" from Priority {
    LeakedSecret, CriticalAlert, BrokenDefaultBranch, FailedDeployment, HighAlert, GreenPullRequest, Token,
});

/// Cuántos elementos hay de una prioridad.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(export, rename = "PriorityCount")]
pub struct PriorityCountDto {
    pub priority: PriorityDto,
    pub count: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export, rename = "RepoRef")]
pub struct RepoRefDto {
    pub id: String,
    pub owner: String,
    pub name: String,
}

impl From<RepoRef> for RepoRefDto {
    fn from(repo: RepoRef) -> Self {
        Self {
            id: repo.id.0.to_string(),
            owner: repo.owner,
            name: repo.name,
        }
    }
}

impl From<&Repo> for RepoRefDto {
    fn from(repo: &Repo) -> Self {
        Self {
            id: repo.id.0.to_string(),
            owner: repo.owner.clone(),
            name: repo.name.clone(),
        }
    }
}

/// Elemento de «Hoy». La interfaz pone los textos; la lista ya llega ordenada.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export, rename = "InboxItem")]
pub enum InboxItemDto {
    LeakedSecret {
        key: String,
        repo: RepoRefDto,
        number: u32,
        secret_type: String,
        /// Archivo donde se detectó primero; `null` si no se sabe.
        path: Option<String>,
        /// Su línea, desde 1; `null` si no se sabe.
        line: Option<u32>,
        url: String,
        #[ts(type = "number")]
        created_at: i64,
    },
    DependencyAlert {
        key: String,
        repo: RepoRefDto,
        number: u32,
        severity: SeverityDto,
        summary: String,
        /// El paquete afectado; vacío si aún no se sabe.
        package: String,
        url: String,
        #[ts(type = "number")]
        created_at: i64,
    },
    BrokenDefaultBranch {
        key: String,
        repo: RepoRefDto,
        run_id: String,
        workflow: String,
        branch: String,
        url: String,
        /// Desde cuándo está rota: la primera ejecución fallida de la racha. `null` si no se sabe.
        #[ts(type = "number | null")]
        broken_since: Option<i64>,
        /// Cuándo empezó la última ejecución fallida.
        #[ts(type = "number | null")]
        last_failed_at: Option<i64>,
    },
    FailedDeployment {
        key: String,
        repo: RepoRefDto,
        deployment_id: String,
        environment: String,
        url: String,
        #[ts(type = "number")]
        created_at: i64,
    },
    GreenPullRequest {
        key: String,
        repo: RepoRefDto,
        number: u32,
        title: String,
        url: String,
        /// Cuándo se abrió el PR; `null` si aún no se sabe.
        #[ts(type = "number | null")]
        created_at: Option<i64>,
    },
    Token {
        key: String,
        account_id: String,
        owner: String,
        issue: TokenIssueDto,
        url: String,
    },
    /// Algo apuntado en el calendario que vence pronto o ya venció. Sin enlace: se renueva donde diga `renewAt`.
    Expiration {
        key: String,
        id: u32,
        name: String,
        renew_at: String,
        /// `AAAA-MM-DD`.
        date: String,
        #[ts(type = "number")]
        days_left: i64,
    },
}

impl From<InboxItem> for InboxItemDto {
    fn from(item: InboxItem) -> Self {
        // Con esta clave se pospone y la interfaz reconoce el elemento.
        let key = item.key();
        match item {
            item @ InboxItem::Expiration { .. } => expiration(key, item),
            InboxItem::LeakedSecret {
                repo,
                number,
                secret_type,
                path,
                line,
                url,
                created_at,
            } => Self::LeakedSecret {
                key,
                repo: repo.into(),
                number,
                secret_type,
                path,
                line,
                url: url.into_string(),
                created_at: created_at.0,
            },
            InboxItem::DependencyAlert {
                repo,
                number,
                severity,
                summary,
                package,
                url,
                created_at,
            } => Self::DependencyAlert {
                key,
                repo: repo.into(),
                number,
                severity: severity.into(),
                summary,
                package,
                url: url.into_string(),
                created_at: created_at.0,
            },
            InboxItem::BrokenDefaultBranch {
                repo,
                run_id,
                workflow,
                branch,
                url,
                broken_since,
                last_failed_at,
            } => Self::BrokenDefaultBranch {
                key,
                repo: repo.into(),
                run_id: run_id.0.to_string(),
                workflow,
                branch,
                url: url.into_string(),
                broken_since: broken_since.map(|at| at.0),
                last_failed_at: last_failed_at.map(|at| at.0),
            },
            InboxItem::FailedDeployment {
                repo,
                deployment_id,
                environment,
                url,
                created_at,
            } => Self::FailedDeployment {
                key,
                repo: repo.into(),
                deployment_id: deployment_id.0.to_string(),
                environment,
                url: url.into_string(),
                created_at: created_at.0,
            },
            InboxItem::GreenPullRequest {
                repo,
                number,
                title,
                sha: _,
                url,
                created_at,
            } => Self::GreenPullRequest {
                key,
                repo: repo.into(),
                number,
                title,
                url: url.into_string(),
                created_at: created_at.map(|at| at.0),
            },
            InboxItem::Token {
                account_id,
                owner,
                issue,
                url,
            } => Self::Token {
                key,
                account_id: account_id.0.to_string(),
                owner,
                issue: issue.into(),
                url: url.into_string(),
            },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "Today")]
pub struct TodayDto {
    pub items: Vec<InboxItemDto>,
    /// Todas las prioridades en su orden fijo, también las que no tienen nada. `items` va en ese mismo orden, así
    /// que cada prioridad ocupa un tramo seguido.
    pub priorities: Vec<PriorityCountDto>,
    pub all_good: bool,
    pub icon: IconColorDto,
}

impl TodayDto {
    /// `items` viene de [`pluton_domain::inbox::today`].
    #[must_use]
    pub fn new(
        items: Vec<InboxItem>,
        sources: &[SyncState],
        now: Timestamp,
        max_age: Duration,
    ) -> Self {
        let priorities = Priority::ALL
            .into_iter()
            .map(|priority| {
                let found = items.iter().filter(|item| item.priority() == priority);
                PriorityCountDto {
                    priority: priority.into(),
                    count: u32::try_from(found.count()).unwrap_or(u32::MAX),
                }
            })
            .collect();
        Self {
            priorities,
            all_good: all_good(&items, sources),
            icon: icon_color(&items, sources, now, max_age).into(),
            items: items.into_iter().map(Into::into).collect(),
        }
    }
}

/// Algo apartado de «Hoy» por la persona. Solo en este equipo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export, rename = "PostponedItem")]
pub struct PostponedItemDto {
    pub item: InboxItemDto,
    /// `null`: oculto hasta que cambie.
    #[ts(type = "number | null")]
    pub until: Option<i64>,
}

impl From<Postponed> for PostponedItemDto {
    fn from(postponed: Postponed) -> Self {
        Self {
            item: postponed.item.into(),
            until: postponed.until.map(|at| at.0),
        }
    }
}

/// Cuánto se aparta.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "Postpone")]
pub enum PostponeDto {
    Day,
    Week,
    Month,
    UntilChange,
}

impl From<PostponeDto> for Postpone {
    fn from(how: PostponeDto) -> Self {
        match how {
            PostponeDto::Day => Self::Day,
            PostponeDto::Week => Self::Week,
            PostponeDto::Month => Self::Month,
            PostponeDto::UntilChange => Self::UntilChange,
        }
    }
}

/// Solo se llama con una caducidad.
fn expiration(key: String, item: InboxItem) -> InboxItemDto {
    let InboxItem::Expiration {
        id,
        name,
        renew_at,
        date,
        days_left,
    } = item
    else {
        return item.into();
    };
    InboxItemDto::Expiration {
        key,
        id,
        name,
        renew_at,
        date: date.to_string(),
        days_left,
    }
}
