//! Lo que la persona ha apartado de «Hoy». Es una decisión local: GitHub no se entera. Lo apartado vuelve al vencer el
//! plazo o si empeora, y los secretos filtrados no se pueden apartar sin plazo.

use std::collections::{HashMap, HashSet};

use crate::account::TokenIssue;
use crate::alert::Severity;
use crate::inbox::InboxItem;
use crate::time::{Timestamp, days};

/// Decisiones que se guardan como mucho; al pasarse se olvidan las más antiguas (y vuelven a verse).
pub const MAX_MUTES: usize = 5000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Postpone {
    Day,
    Week,
    /// 30 días.
    Month,
    /// Oculto hasta que el elemento cambie.
    UntilChange,
}

impl Postpone {
    fn until(self, now: Timestamp) -> Option<Timestamp> {
        let span = match self {
            Self::Day => days(1),
            Self::Week => days(7),
            Self::Month => days(30),
            Self::UntilChange => return None,
        };
        let secs = i64::try_from(span.as_secs()).unwrap_or(i64::MAX);
        Some(Timestamp(now.0.saturating_add(secs)))
    }
}

/// Un secreto filtrado no se puede ocultar sin fecha de vuelta.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SecretNeedsDate;

/// Una decisión sobre un elemento.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mute {
    pub key: String,
    /// De quién es, para olvidarla al excluir o desconectar.
    pub owner: String,
    /// `None` si es de una cuenta (el token).
    pub repo: Option<String>,
    /// Gravedad que tenía: si sube, vuelve.
    pub level: u8,
    /// Qué versión del elemento se ocultó «hasta que cambie».
    pub revision: String,
    pub decided_at: Timestamp,
    /// `None`: hasta que cambie.
    pub until: Option<Timestamp>,
}

impl Mute {
    fn new(item: &InboxItem, how: Postpone, now: Timestamp) -> Self {
        Self {
            key: item.key(),
            owner: item.owner().to_owned(),
            repo: item.repo().map(|repo| repo.name.clone()),
            level: item.level(now),
            revision: item.revision(),
            decided_at: now,
            until: how.until(now),
        }
    }

    /// Si esta decisión sigue apartando `item`.
    #[must_use]
    pub fn covers(&self, item: &InboxItem, now: Timestamp) -> bool {
        let in_time = match self.until {
            Some(until) => now < until,
            None => {
                !matches!(item, InboxItem::LeakedSecret { .. }) && self.revision == item.revision()
            }
        };
        // Una CI que se arregló y se volvió a romper es otro elemento: su racha empezó después de decidir.
        let another = matches!(
            item,
            InboxItem::BrokenDefaultBranch { broken_since: Some(since), .. } if *since > self.decided_at
        );
        in_time && !another && item.level(now) <= self.level && self.key == item.key()
    }
}

impl InboxItem {
    /// Identidad estable de lo que se ve, para recordar decisiones y avisos.
    #[must_use]
    pub fn key(&self) -> String {
        match self {
            Self::LeakedSecret { repo, number, .. } => format!("secret:{}:{number}", repo.id.0),
            Self::DependencyAlert { repo, number, .. } => format!("alert:{}:{number}", repo.id.0),
            // Sin la ejecución: cada nuevo fallo de la misma racha es el mismo elemento.
            Self::BrokenDefaultBranch {
                repo,
                workflow,
                branch,
                ..
            } => format!("ci:{}:{branch}:{workflow}", repo.id.0),
            Self::FailedDeployment {
                repo,
                deployment_id,
                ..
            } => format!("deploy:{}:{}", repo.id.0, deployment_id.0),
            Self::GreenPullRequest { repo, number, .. } => format!("pr:{}:{number}", repo.id.0),
            Self::Token { account_id, .. } => format!("token:{}", account_id.0),
            Self::Expiration { id, .. } => format!("expiry:{id}"),
        }
    }

    #[must_use]
    pub fn owner(&self) -> &str {
        match self {
            Self::Token { owner, .. } => owner,
            // De la persona, no de un propietario.
            Self::Expiration { .. } => "",
            _ => self.repo().map_or("", |repo| &repo.owner),
        }
    }

    /// Cuánto de grave es dentro de su clase: un número mayor es peor.
    #[must_use]
    pub fn level(&self, now: Timestamp) -> u8 {
        match self {
            Self::DependencyAlert {
                severity: Severity::Critical,
                ..
            }
            | Self::Token {
                issue: TokenIssue::Rejected,
                ..
            } => 2,
            Self::Token {
                issue: TokenIssue::Expiring { expires_at },
                ..
            } if *expires_at <= now => 2,
            Self::Expiration { days_left, .. } if *days_left < 0 => 2,
            _ => 1,
        }
    }

    /// Cambia cuando cambia lo que se vio al ocultarlo.
    #[must_use]
    pub fn revision(&self) -> String {
        match self {
            Self::DependencyAlert { severity, .. } => format!("{severity:?}"),
            Self::GreenPullRequest { sha, .. } => sha.clone(),
            Self::Token { issue, .. } => format!("{issue:?}"),
            // Con otra fecha es otra caducidad.
            Self::Expiration { date, .. } => date.to_string(),
            _ => String::new(),
        }
    }
}

/// Un elemento apartado y hasta cuándo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Postponed {
    pub item: InboxItem,
    pub until: Option<Timestamp>,
}

/// Todas las decisiones vigentes.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Triage {
    pub mutes: Vec<Mute>,
}

impl Triage {
    /// Separa lo que se ve de lo apartado, conservando el orden.
    #[must_use]
    pub fn split(&self, items: Vec<InboxItem>, now: Timestamp) -> (Vec<InboxItem>, Vec<Postponed>) {
        let by_key: HashMap<&str, &Mute> = self
            .mutes
            .iter()
            .map(|mute| (mute.key.as_str(), mute))
            .collect();
        let mut shown = Vec::with_capacity(items.len());
        let mut postponed = Vec::new();
        for item in items {
            match by_key.get(item.key().as_str()) {
                Some(mute) if mute.covers(&item, now) => postponed.push(Postponed {
                    item,
                    until: mute.until,
                }),
                _ => shown.push(item),
            }
        }
        (shown, postponed)
    }

    /// Aparta esos elementos; una decisión anterior sobre ellos se sustituye. Todo o nada.
    ///
    /// # Errors
    ///
    /// Si se pide ocultar sin plazo un secreto filtrado.
    pub fn postpone<'a>(
        &mut self,
        items: impl IntoIterator<Item = &'a InboxItem>,
        how: Postpone,
        now: Timestamp,
    ) -> Result<usize, SecretNeedsDate> {
        let items: Vec<&InboxItem> = items.into_iter().collect();
        if how == Postpone::UntilChange
            && items
                .iter()
                .any(|item| matches!(item, InboxItem::LeakedSecret { .. }))
        {
            return Err(SecretNeedsDate);
        }
        let new: Vec<Mute> = items.iter().map(|item| Mute::new(item, how, now)).collect();
        let keys: HashSet<&str> = new.iter().map(|mute| mute.key.as_str()).collect();
        self.mutes.retain(|mute| !keys.contains(mute.key.as_str()));
        let added = new.len();
        self.mutes.extend(new);
        self.prune(now);
        Ok(added)
    }

    pub fn restore(&mut self, keys: &[String]) {
        let keys: HashSet<&str> = keys.iter().map(String::as_str).collect();
        self.mutes.retain(|mute| !keys.contains(mute.key.as_str()));
    }

    /// Olvida lo de quien cumpla `gone` (propietario y, si lo hay, repositorio).
    pub fn forget(&mut self, gone: impl Fn(&str, Option<&str>) -> bool) {
        self.mutes
            .retain(|mute| !gone(&mute.owner, mute.repo.as_deref()));
    }

    /// Quita lo vencido y, si aún sobra, lo más antiguo.
    pub fn prune(&mut self, now: Timestamp) {
        self.mutes
            .retain(|mute| mute.until.is_none_or(|until| now < until));
        if self.mutes.len() > MAX_MUTES {
            self.mutes.sort_by_key(|mute| mute.decided_at);
            self.mutes.drain(..self.mutes.len() - MAX_MUTES);
        }
    }
}
