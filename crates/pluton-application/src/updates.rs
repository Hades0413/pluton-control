//! Si hay una versión nueva publicada. No descarga ni instala nada.

use pluton_domain::release::{Checked, UpdateRecord};

use crate::context::Context;
use crate::error::AppError;
use crate::ports::{Clock, ConfigRepository, ReleaseSource, UpdateStore};

pub struct CheckForUpdate<'a, R, S, C, K> {
    pub source: &'a R,
    pub store: &'a S,
    pub config: &'a C,
    pub clock: &'a K,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateStatus {
    /// La preferencia: si se mira sin que nadie lo pida.
    pub automatic: bool,
    /// La última respuesta correcta.
    pub checked: Option<Checked>,
}

impl<R: ReleaseSource, S: UpdateStore, C: ConfigRepository, K: Clock>
    CheckForUpdate<'_, R, S, C, K>
{
    /// Sin `force` pregunta como mucho una vez al día, y nada si la preferencia está apagada; un fallo de la fuente se
    /// calla y queda lo último sabido. Con `force` (lo pide la persona) pregunta siempre y el fallo se entrega.
    ///
    /// # Errors
    ///
    /// Si fallan la configuración o la caché, o con `force` la fuente.
    pub async fn execute(&self, ctx: &Context, force: bool) -> Result<UpdateStatus, AppError> {
        let automatic = self.config.preferences(ctx).await?.check_updates;
        let record = self.store.update_record(ctx).await?;
        let now = self.clock.now();
        let due = force || (automatic && UpdateRecord::is_due(record.as_ref(), now));
        let mut checked = record.and_then(|record| record.checked);
        if due {
            // El intento queda antes de preguntar: si falla, no se repite hasta mañana.
            let mut record = UpdateRecord {
                attempted_at: now,
                checked,
            };
            self.store.save_update_record(ctx, &record).await?;
            match self.source.latest_release().await {
                Ok(latest) => {
                    record.checked = Some(Checked { at: now, latest });
                    self.store.save_update_record(ctx, &record).await?;
                }
                Err(error) if force => return Err(error.into()),
                Err(_) => {}
            }
            checked = record.checked;
        }
        Ok(UpdateStatus { automatic, checked })
    }
}
