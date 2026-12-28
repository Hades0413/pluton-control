//! Vistas completas: los datos y cuánto se puede confiar en ellos.

use serde::Serialize;
use ts_rs::TS;

use crate::account::AccountDto;
use crate::ci::{JobDto, RunDto};
use crate::deployment::RepoDeploymentsDto;
use crate::inbox::{IconColorDto, InboxItemDto, PriorityCountDto, RepoRefDto, TodayDto};
use crate::repo::{RepoDto, RepoHealthDto};
use crate::sync::{ResourceDto, SyncStateDto};

/// Antigüedad e integridad de una vista.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "DataStatus")]
pub struct DataStatusDto {
    #[ts(type = "number")]
    pub generated_at: i64,
    /// El éxito más antiguo entre las fuentes; `null` si alguna no ha tenido ninguno.
    #[ts(type = "number | null")]
    pub updated_at: Option<i64>,
    /// Falso si falta algún dato o falló alguna fuente: lo que no aparece no está necesariamente bien.
    pub complete: bool,
    /// Repositorios con datos que nunca se han consultado.
    pub pending_repos: u32,
    /// Propietarios conectados que están ocultos: lo que se ve y «todo bien» no los incluyen.
    pub hidden_owners: u32,
    pub sources: Vec<SyncStateDto>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "TodayReport")]
pub struct TodayReportDto {
    pub items: Vec<InboxItemDto>,
    /// Recuento de `items` por prioridad, en el orden fijo de la bandeja.
    pub priorities: Vec<PriorityCountDto>,
    /// Solo con la bandeja vacía y los datos completos.
    pub all_good: bool,
    pub icon: IconColorDto,
    pub data: DataStatusDto,
}

impl TodayReportDto {
    #[must_use]
    pub fn new(today: TodayDto, data: DataStatusDto) -> Self {
        // Con datos incompletos no hay verde, ni en la interfaz ni en la bandeja.
        let icon = match today.icon {
            IconColorDto::Green if !data.complete => IconColorDto::Yellow,
            icon => icon,
        };
        Self {
            all_good: today.all_good && data.complete,
            items: today.items,
            priorities: today.priorities,
            icon,
            data,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export, rename = "RepoReport")]
pub struct RepoReportDto {
    pub repo: RepoDto,
    pub health: RepoHealthDto,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export, rename = "ReposReport")]
pub struct ReposReportDto {
    pub repos: Vec<RepoReportDto>,
    pub data: DataStatusDto,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "CiRun")]
pub struct CiRunDto {
    pub repo: RepoRefDto,
    pub run: RunDto,
    /// Solo de las ejecuciones en marcha.
    pub jobs: Vec<JobDto>,
    #[ts(type = "number | null")]
    pub jobs_updated_at: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export, rename = "CiReport")]
pub struct CiReportDto {
    pub runs: Vec<CiRunDto>,
    pub deployments: Vec<RepoDeploymentsDto>,
    pub data: DataStatusDto,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export, rename = "AccountsReport")]
pub struct AccountsReportDto {
    pub accounts: Vec<AccountDto>,
}

/// Resultado de conectar una cuenta. Nunca lleva el token.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export, rename = "ConnectedAccount")]
pub struct ConnectedAccountDto {
    pub account: AccountDto,
    pub readable: Vec<ResourceDto>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export, rename = "RemovedAccount")]
pub struct RemovedAccountDto {
    pub owner: String,
}

#[cfg(test)]
mod tests {
    use super::{DataStatusDto, TodayReportDto};
    use crate::inbox::{IconColorDto, TodayDto};

    #[test]
    fn incomplete_data_is_never_green() {
        let report = |complete, icon| {
            let today = TodayDto {
                items: vec![],
                priorities: vec![],
                all_good: true,
                icon,
            };
            let data = DataStatusDto {
                generated_at: 0,
                updated_at: Some(0),
                complete,
                pending_repos: u32::from(!complete),
                hidden_owners: 0,
                sources: vec![],
            };
            TodayReportDto::new(today, data).icon
        };

        assert_eq!(report(true, IconColorDto::Green), IconColorDto::Green);
        assert_eq!(report(false, IconColorDto::Green), IconColorDto::Yellow);
        assert_eq!(report(false, IconColorDto::Red), IconColorDto::Red);
    }
}
