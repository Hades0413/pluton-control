//! «Mi PC»: solo se lee si la persona lo ha activado.

use pluton_domain::pc::PcStatus;

use crate::context::Context;
use crate::error::AppError;
use crate::ports::{ConfigRepository, SystemProbe};

pub struct ReadPc<'a, C, P> {
    pub config: &'a C,
    pub probe: &'a P,
}

impl<C: ConfigRepository, P: SystemProbe> ReadPc<'_, C, P> {
    /// `None` con «Mi PC» apagado: entonces no se mira nada del equipo.
    ///
    /// # Errors
    ///
    /// Si la configuración no se puede leer.
    pub async fn execute(&self, ctx: &Context) -> Result<Option<PcStatus>, AppError> {
        if !self.config.preferences(ctx).await?.my_pc {
            return Ok(None);
        }
        Ok(Some(self.probe.read().await))
    }
}
