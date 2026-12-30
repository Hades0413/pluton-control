//! El calendario de caducidades: lo que la aplicación ya sabe (los tokens conectados) y lo que la persona apunta.

use pluton_domain::expiry::{
    DEFAULT_NOTICE_DAYS, Date, Expiration, ExpiryStatus, InvalidExpiration, MAX_EXPIRATIONS,
};
use pluton_domain::ics::{CalendarEntry, calendar};
use pluton_domain::id::AccountId;
use pluton_domain::preferences::Language;

use crate::context::Context;
use crate::error::AppError;
use crate::ports::{
    CalendarFileError, CalendarFiles, Clock, ConfigRepository, DataRepository, ExpirationStore,
};
use crate::scope;

/// Con cuánta antelación avisa un token conectado: la misma que en «Hoy».
const TOKEN_NOTICE_DAYS: u16 = 14;

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum CalendarError {
    #[error(transparent)]
    App(#[from] AppError),
    #[error("the entry cannot be kept: {0:?}")]
    Invalid(InvalidExpiration),
    #[error(transparent)]
    File(#[from] CalendarFileError),
}

/// Una línea del calendario.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CalendarEntryView {
    /// `None` en las caducidades de los tokens conectados, que no se editan.
    pub id: Option<u32>,
    /// La cuenta, en las de un token.
    pub account: Option<AccountId>,
    /// El nombre apuntado o, en un token, el propietario.
    pub name: String,
    pub date: Date,
    pub purpose: String,
    pub renew_at: String,
    pub notice_days: u16,
    pub days_left: i64,
    pub status: ExpiryStatus,
}

pub struct GetExpirations<'a, D, C, K, S> {
    pub data: &'a D,
    pub config: &'a C,
    pub clock: &'a K,
    pub state: &'a S,
}

impl<D, C, K, S> GetExpirations<'_, D, C, K, S>
where
    D: DataRepository,
    C: ConfigRepository,
    K: Clock,
    S: ExpirationStore,
{
    /// Por fecha, lo más próximo primero.
    ///
    /// # Errors
    ///
    /// Si fallan la configuración, la caché o lo guardado.
    pub async fn execute(&self, ctx: &Context) -> Result<Vec<CalendarEntryView>, AppError> {
        let rules = self.config.label_rules(ctx).await?;
        let accounts = scope::shown_accounts(self.data, self.config, ctx, &rules).await?;
        let now = self.clock.now();
        let offset = self.clock.utc_offset(now);
        let today = Date::local(now, offset);
        let view = |id, account, name, date: Date, purpose, renew_at, notice_days| {
            let days_left = date.days_from(today);
            CalendarEntryView {
                id,
                account,
                name,
                date,
                purpose,
                renew_at,
                notice_days,
                days_left,
                status: ExpiryStatus::of(days_left, notice_days),
            }
        };
        let mut entries: Vec<CalendarEntryView> = accounts
            .into_iter()
            .filter_map(|account| {
                let at = account.expires_at?;
                Some(view(
                    None,
                    Some(account.id),
                    account.owner,
                    Date::local(at, self.clock.utc_offset(at)),
                    String::new(),
                    String::new(),
                    TOKEN_NOTICE_DAYS,
                ))
            })
            .collect();
        entries.extend(self.state.expirations(ctx).await?.into_iter().map(|entry| {
            view(
                Some(entry.id),
                None,
                entry.name,
                entry.date,
                entry.purpose,
                entry.renew_at,
                entry.notice_days,
            )
        }));
        entries.sort_by(|a, b| (a.date, &a.name, a.id).cmp(&(b.date, &b.name, b.id)));
        Ok(entries)
    }
}

/// Lo que la persona escribe.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ExpirationDraft {
    /// `None`: una nueva.
    pub id: Option<u32>,
    pub name: String,
    /// `AAAA-MM-DD`.
    pub date: String,
    pub purpose: String,
    pub renew_at: String,
    pub notice_days: Option<u16>,
}

pub struct SaveExpiration<'a, S> {
    pub state: &'a S,
}

impl<S: ExpirationStore> SaveExpiration<'_, S> {
    /// Devuelve el identificador.
    ///
    /// # Errors
    ///
    /// Si la entrada no se admite (entonces no se guarda nada) o no se puede guardar.
    pub async fn execute(
        &self,
        ctx: &Context,
        draft: ExpirationDraft,
    ) -> Result<u32, CalendarError> {
        let date =
            Date::parse(&draft.date).ok_or(CalendarError::Invalid(InvalidExpiration::Text))?;
        let entry = Expiration {
            id: draft.id.unwrap_or_default(),
            name: draft.name,
            date,
            purpose: draft.purpose,
            renew_at: draft.renew_at,
            notice_days: draft.notice_days.unwrap_or(DEFAULT_NOTICE_DAYS),
        }
        .validated()
        .map_err(CalendarError::Invalid)?;
        self.state
            .update_expirations(ctx, move |entries| {
                let mut entry = entry;
                if draft.id.is_some() {
                    let found = entries.iter_mut().find(|each| each.id == entry.id);
                    let found = found.ok_or(CalendarError::App(AppError::NotFound))?;
                    let id = entry.id;
                    *found = entry;
                    return Ok(id);
                }
                if entries.len() >= MAX_EXPIRATIONS {
                    return Err(CalendarError::Invalid(InvalidExpiration::Full));
                }
                entry.id = entries.iter().map(|each| each.id).max().unwrap_or(0) + 1;
                let id = entry.id;
                entries.push(entry);
                Ok(id)
            })
            .await
            .map_err(AppError::from)?
    }
}

pub struct RemoveExpiration<'a, S> {
    pub state: &'a S,
}

impl<S: ExpirationStore> RemoveExpiration<'_, S> {
    /// Quitar lo que no está no es un error.
    ///
    /// # Errors
    ///
    /// Si no se puede guardar.
    pub async fn execute(&self, ctx: &Context, id: u32) -> Result<(), AppError> {
        self.state
            .update_expirations(ctx, |entries| entries.retain(|each| each.id != id))
            .await?;
        Ok(())
    }
}

pub struct ExportCalendar<'a, D, C, K, S, F> {
    pub list: GetExpirations<'a, D, C, K, S>,
    pub files: &'a F,
}

impl<D, C, K, S, F> ExportCalendar<'_, D, C, K, S, F>
where
    D: DataRepository,
    C: ConfigRepository,
    K: Clock,
    S: ExpirationStore,
    F: CalendarFiles,
{
    /// Devuelve la ruta escrita y cuántas entradas lleva.
    ///
    /// # Errors
    ///
    /// Si no se puede leer lo que hay o escribir en esa ruta.
    pub async fn execute(
        &self,
        ctx: &Context,
        path: &str,
    ) -> Result<(String, usize), CalendarError> {
        let preferences = self.list.config.preferences(ctx).await;
        let language = preferences.map_err(AppError::from)?.language;
        let entries: Vec<CalendarEntry> = self
            .list
            .execute(ctx)
            .await?
            .into_iter()
            .map(|entry| {
                let (uid, summary) = match (entry.id, entry.account) {
                    (Some(id), _) => (format!("expiry-{id}"), entry.name),
                    (None, account) => (
                        format!("token-{}", account.map_or(0, |account| account.0)),
                        match language {
                            Language::Spanish => format!("Token de GitHub de {}", entry.name),
                            Language::English => format!("GitHub token of {}", entry.name),
                        },
                    ),
                };
                let description = [entry.purpose, entry.renew_at]
                    .into_iter()
                    .filter(|text| !text.is_empty())
                    .collect::<Vec<_>>()
                    .join("\n");
                CalendarEntry {
                    uid: format!("{uid}@pluton-control"),
                    date: entry.date,
                    summary,
                    description,
                    notice_days: entry.notice_days,
                }
            })
            .collect();
        let count = entries.len();
        let text = calendar(&entries, self.list.clock.now());
        let written = self.files.write(path, text).await?;
        Ok((written, count))
    }
}
