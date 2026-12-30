//! Lo añadido al detalle de una ejecución se pide una vez mientras se mira, y otra solo si cambian sus trabajos.

use pluton_application::RunDetail;
use pluton_domain::ci::RunStatus;
use pluton_domain::id::JobId;
use pluton_domain::insight::RunInsight;

use crate::backend::Backend;

/// Qué trabajos hay, cuáles han fallado y si la ejecución ha terminado.
type Shape = (bool, Vec<(JobId, bool)>);

fn shape(detail: &RunDetail) -> Shape {
    let jobs = detail.jobs.iter().map(|job| {
        let broken = matches!(job.status, RunStatus::Completed(c) if c.is_broken());
        (job.id, broken)
    });
    (
        matches!(detail.run.status, RunStatus::Completed(_)),
        jobs.collect(),
    )
}

#[derive(Default)]
pub struct Insights(Option<(Shape, RunInsight)>);

impl Insights {
    /// Lo que ya se sabe, si está a punto de pedirse algo más: se enseñan los trabajos sin esperar a lo demás.
    pub fn meanwhile(&self, detail: Option<&RunDetail>) -> Option<RunInsight> {
        let detail = detail.filter(|detail| detail.refresh_error.is_none())?;
        (!self.knows(&shape(detail))).then(|| self.last())
    }

    fn knows(&self, wanted: &Shape) -> bool {
        self.0
            .as_ref()
            .is_some_and(|(shape, insight)| shape == wanted && insight.info.is_some())
    }

    fn last(&self) -> RunInsight {
        self.0
            .as_ref()
            .map_or_else(RunInsight::default, |(_, insight)| insight.clone())
    }

    /// Con un detalle que no se ha podido actualizar no se pide nada: vale lo último.
    pub async fn of(&mut self, backend: &dyn Backend, detail: Option<&RunDetail>) -> RunInsight {
        if let Some(detail) = detail.filter(|detail| detail.refresh_error.is_none()) {
            let wanted = shape(detail);
            if !self.knows(&wanted) {
                let insight = backend.run_insight(detail).await;
                self.0 = Some((wanted, insight));
            }
        }
        self.last()
    }
}
