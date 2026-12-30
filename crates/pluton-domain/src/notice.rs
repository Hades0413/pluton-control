//! Qué merece un aviso del escritorio. Solo lo que aparece nuevo: ni el primer llenado, ni una cuenta recién
//! conectada o que se vuelve a mostrar, ni lo antiguo que llega tras una suspensión larga. Lo ya avisado se recuerda.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::time::Duration;

use crate::account::TokenIssue;
use crate::id::{AccountId, RepoId};
use crate::inbox::{InboxItem, Priority};
use crate::time::{Timestamp, days};

/// Dos lecturas de un dato separadas por más que esto no son seguidas: hubo una suspensión o la app estuvo cerrada.
pub const LONG_GAP: Duration = Duration::from_hours(6);
/// Tras un hueco largo solo se avisa de lo ocurrido en este plazo.
pub const RECENT: Duration = days(1);
/// Lo que se espera desde la primera novedad para juntar las que lleguen detrás.
pub const SETTLE: Duration = Duration::from_secs(30);
/// Lo que se recuerda de un elemento que ya no aparece.
const FORGET: Duration = days(30);
/// La hora de la última lectura se guarda a saltos, para no escribir en cada pasada.
const CHECK_STEP: Duration = Duration::from_mins(30);
const MAX_KNOWN: usize = 5000;
const MINUTES: u16 = 24 * 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum NoticeClass {
    LeakedSecret,
    CriticalAlert,
    BrokenCi,
    FailedDeployment,
    Token,
}

impl NoticeClass {
    pub const ALL: [Self; 5] = [
        Self::LeakedSecret,
        Self::CriticalAlert,
        Self::BrokenCi,
        Self::FailedDeployment,
        Self::Token,
    ];

    /// `None` si ese elemento no se avisa.
    #[must_use]
    pub fn of(item: &InboxItem) -> Option<Self> {
        match item.priority() {
            Priority::LeakedSecret => Some(Self::LeakedSecret),
            Priority::CriticalAlert => Some(Self::CriticalAlert),
            Priority::BrokenDefaultBranch => Some(Self::BrokenCi),
            Priority::FailedDeployment => Some(Self::FailedDeployment),
            Priority::Token => (!matches!(
                item,
                InboxItem::Token {
                    issue: TokenIssue::PendingApproval,
                    ..
                }
            ))
            .then_some(Self::Token),
            Priority::HighAlert | Priority::GreenPullRequest => None,
        }
    }
}

/// Horario en el que no se avisa, en minutos desde la medianoche local. Puede cruzar la medianoche.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QuietHours {
    pub from: u16,
    pub to: u16,
}

impl QuietHours {
    #[must_use]
    pub fn is_valid(self) -> bool {
        self.from < MINUTES && self.to < MINUTES && self.from != self.to
    }

    #[must_use]
    pub fn contains(self, minute: u16) -> bool {
        if self.from <= self.to {
            (self.from..self.to).contains(&minute)
        } else {
            minute >= self.from || minute < self.to
        }
    }

    /// Cuánto falta para que acabe, estando dentro.
    #[must_use]
    pub fn left(self, minute: u16) -> Duration {
        let minutes = (self.to + MINUTES - minute % MINUTES) % MINUTES;
        Duration::from_mins(u64::from(minutes.max(1)))
    }
}

/// Algo ya visto, avisado o no.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Known {
    pub account: AccountId,
    pub owner: String,
    pub repo: Option<String>,
    pub level: u8,
    pub class: NoticeClass,
    pub repo_id: Option<RepoId>,
    pub last_seen: Timestamp,
}

/// Lo que hay que recordar entre arranques.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct NoticeMemory {
    /// Desde cuándo se vigila cada cuenta.
    pub watched: BTreeMap<AccountId, Timestamp>,
    /// Última lectura de cada dato de cada repositorio.
    pub checked: BTreeMap<(RepoId, NoticeClass), Timestamp>,
    pub known: BTreeMap<String, Known>,
    /// Novedades aún sin avisar.
    pub pending: BTreeSet<String>,
    pub pending_since: Option<Timestamp>,
}

/// Un elemento de la bandeja tal como está ahora.
#[derive(Debug, Clone, Copy)]
pub struct Seen<'a> {
    pub item: &'a InboxItem,
    pub account: AccountId,
    /// Apartado por la persona: se recuerda, pero no se avisa.
    pub postponed: bool,
}

/// La foto de la bandeja que se compara con lo recordado. Solo lo visible: ni ocultos ni excluidos.
#[derive(Debug, Clone, Default)]
pub struct Observation<'a> {
    /// Las cuentas que se ven ahora.
    pub accounts: Vec<AccountId>,
    pub items: Vec<Seen<'a>>,
    /// Datos consultados con éxito y cuándo.
    pub data: Vec<(RepoId, NoticeClass, Timestamp)>,
}

/// Cuándo ocurrió, según GitHub.
fn happened(item: &InboxItem) -> Option<Timestamp> {
    match item {
        InboxItem::LeakedSecret { created_at, .. }
        | InboxItem::DependencyAlert { created_at, .. }
        | InboxItem::FailedDeployment { created_at, .. } => Some(*created_at),
        InboxItem::BrokenDefaultBranch {
            broken_since,
            last_failed_at,
            ..
        } => broken_since.or(*last_failed_at),
        InboxItem::GreenPullRequest { .. }
        | InboxItem::Token { .. }
        | InboxItem::Expiration { .. } => None,
    }
}

impl NoticeMemory {
    /// Apunta lo que hay ahora y deja en `pending` lo que es nuevo.
    pub fn observe(&mut self, seen: &Observation<'_>, now: Timestamp) {
        let accounts: HashSet<AccountId> = seen.accounts.iter().copied().collect();
        // Lo oculto, excluido o desconectado se olvida: si vuelve, empieza de cero y sin avisar de lo viejo.
        self.watched.retain(|account, _| accounts.contains(account));
        self.known
            .retain(|_, known| accounts.contains(&known.account));
        let already: HashSet<AccountId> = self.watched.keys().copied().collect();
        for &account in &accounts {
            self.watched.entry(account).or_insert(now);
        }

        let data: HashMap<(RepoId, NoticeClass), Timestamp> = seen
            .data
            .iter()
            .map(|&(repo, class, at)| ((repo, class), at))
            .collect();
        let mut present = HashSet::new();
        for each in &seen.items {
            let Some(class) = NoticeClass::of(each.item) else {
                continue;
            };
            let key = each.item.key();
            present.insert(key.clone());
            let level = each.item.level(now);
            if let Some(known) = self.known.get_mut(&key)
                && known.level >= level
                && known.class == class
            {
                if now.since(known.last_seen) >= days(1) {
                    known.last_seen = now;
                }
                continue;
            }
            let repo = each.item.repo();
            let fresh = if class == NoticeClass::Token {
                already.contains(&each.account)
            } else {
                repo.is_some_and(|repo| self.is_news(each, (repo.id, class), &data))
            };
            if fresh && !each.postponed {
                self.pending.insert(key.clone());
                self.pending_since.get_or_insert(now);
            }
            self.known.insert(
                key,
                Known {
                    account: each.account,
                    owner: each.item.owner().to_owned(),
                    repo: repo.map(|repo| repo.name.clone()),
                    repo_id: repo.map(|repo| repo.id),
                    level,
                    class,
                    last_seen: now,
                },
            );
        }

        // Una CI que ya pasa o un token que ya vale se olvidan: la próxima vez es otra cosa. Lo demás, con el tiempo.
        self.known.retain(|key, known| {
            if present.contains(key) {
                return true;
            }
            match known.class {
                NoticeClass::Token => false,
                NoticeClass::BrokenCi => known
                    .repo_id
                    .is_none_or(|repo| !data.contains_key(&(repo, NoticeClass::BrokenCi))),
                _ => now.since(known.last_seen) < FORGET,
            }
        });
        while self.known.len() > MAX_KNOWN {
            let oldest = self
                .known
                .iter()
                .min_by_key(|(_, known)| known.last_seen)
                .map(|(key, _)| key.clone());
            match oldest {
                Some(key) => self.known.remove(&key),
                None => break,
            };
        }
        let repos: HashSet<RepoId> = data.keys().map(|&(repo, _)| repo).collect();
        self.checked.retain(|(repo, _), _| repos.contains(repo));
        // Cuando toca guardar una, se ponen al día todas: si no, cada una vence a su hora y se escribe casi siempre.
        let late = data.iter().any(|(key, at)| {
            self.checked
                .get(key)
                .is_none_or(|stored| at.since(*stored) >= CHECK_STEP)
        });
        if late {
            for (key, at) in data {
                let stored = self.checked.entry(key).or_insert(at);
                *stored = at.max(*stored);
            }
        }
    }

    fn is_news(
        &self,
        seen: &Seen<'_>,
        data: (RepoId, NoticeClass),
        now: &HashMap<(RepoId, NoticeClass), Timestamp>,
    ) -> bool {
        let Some(&read) = now.get(&data) else {
            return false;
        };
        let since = self.watched.get(&seen.account).copied();
        let after = |limit: Timestamp| happened(seen.item).is_some_and(|at| at > limit);
        match (self.checked.get(&data), since) {
            // Apareció entre dos lecturas seguidas.
            (Some(&last), _) if read.since(last) <= LONG_GAP => true,
            (Some(_), Some(since)) => {
                let recent = i64::try_from(RECENT.as_secs()).unwrap_or(i64::MAX);
                after(since.max(Timestamp(read.0.saturating_sub(recent))))
            }
            // Primera lectura: solo lo ocurrido desde que se vigila la cuenta.
            (None, Some(since)) => after(since),
            (_, None) => false,
        }
    }

    pub fn discard_pending(&mut self) {
        self.pending.clear();
        self.pending_since = None;
    }

    /// Deja pendiente solo lo que cumpla `keep`.
    pub fn retain_pending(&mut self, keep: impl Fn(&str, &Known) -> bool) {
        let known = &self.known;
        self.pending
            .retain(|key| known.get(key).is_some_and(|known| keep(key, known)));
        if self.pending.is_empty() {
            self.pending_since = None;
        }
    }

    /// Olvida lo de quien cumpla `gone` (propietario y, si lo hay, repositorio).
    pub fn forget(&mut self, gone: impl Fn(&str, Option<&str>) -> bool) {
        self.known
            .retain(|_, known| !gone(&known.owner, known.repo.as_deref()));
        self.retain_pending(|_, _| true);
    }
}
