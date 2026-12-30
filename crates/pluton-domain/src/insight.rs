//! Lo que se lee de una ejecución al abrirla (datos, avisos, por qué no tiene trabajos, dependencias entre ellos) y las
//! reglas sobre ello. Nada se guarda.

use std::collections::HashMap;
use std::time::Duration;

use crate::ci::{Job, RunStatus};
use crate::detail::{CodeLine, NoCode};
use crate::id::{JobId, RunId};
use crate::text::file_path;
use crate::time::Timestamp;

/// Trabajos fallidos de los que se piden avisos.
pub const MAX_ANNOTATED_JOBS: usize = 5;
/// Avisos que se entregan como mucho.
pub const MAX_ANNOTATIONS: usize = 20;
/// Largo de un mensaje de aviso.
pub const MAX_ANNOTATION_MESSAGE: usize = 500;
/// Flujos locales llamados que se leen como mucho.
pub const MAX_CALLED: usize = 5;
/// Ejecuciones del historial de un flujo.
pub const HISTORY: usize = 20;

const WORKFLOWS: &str = ".github/workflows/";

/// Datos de una ejecución que la sincronización no guarda. Los textos llegan ya tapados.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunInfo {
    pub title: String,
    pub number: u32,
    pub attempt: u32,
    /// Solo si es un archivo de `.github/workflows`: las ejecuciones dinámicas no tienen ninguno.
    pub workflow_path: Option<String>,
    pub workflow_id: u64,
    /// Tal cual, para preguntar por ella: no se enseña.
    pub branch: String,
    pub sha: String,
    pub commit_message: Option<String>,
    pub author: Option<String>,
    pub pull_request: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnnotationLevel {
    Failure,
    Warning,
    Notice,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Annotation {
    pub job: JobId,
    pub level: AnnotationLevel,
    pub path: Option<String>,
    pub line: Option<u32>,
    /// Ya tapado y recortado.
    pub message: String,
}

impl Annotation {
    /// «El proceso acabó con código N», sin archivo: no dice nada que el fallo no diga ya.
    fn is_noise(&self) -> bool {
        self.message.starts_with("Process completed with exit code")
            && self.path.as_deref().is_none_or(|path| path == ".github")
    }
}

/// Sin el ruido si hay algo mejor, y sin pasar del tope.
#[must_use]
pub fn prune_annotations(mut annotations: Vec<Annotation>) -> Vec<Annotation> {
    if annotations.iter().any(|annotation| !annotation.is_noise()) {
        annotations.retain(|annotation| !annotation.is_noise());
    }
    annotations.truncate(MAX_ANNOTATIONS);
    annotations
}

/// Por qué una ejecución fallida no tiene ningún trabajo. No se inventa un motivo que no se vea en los archivos.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Diagnosis {
    InvalidWorkflow {
        path: String,
        line: Option<u32>,
        message: String,
    },
    NeverStarted {
        path: String,
    },
}

/// Un trabajo tal como lo declara el archivo del flujo.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct OutlineJob {
    pub id: String,
    pub name: Option<String>,
    pub needs: Vec<String>,
    /// El flujo reutilizado al que llama.
    pub uses: Option<String>,
}

/// Lo que se entiende de un archivo de flujo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorkflowRead {
    Understood(Vec<OutlineJob>),
    /// El YAML está mal escrito.
    Invalid {
        line: Option<u32>,
        message: String,
    },
    /// Puede estar bien, pero no se analiza (alias, demasiado grande o anidado, no es UTF-8).
    Unsupported,
}

/// Un archivo de flujo leído una vez: lo que se entiende de él y sus líneas ya tapadas.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkflowSource {
    pub read: WorkflowRead,
    pub content: Result<Vec<CodeLine>, NoCode>,
}

/// El archivo de flujo que se puede leer: directamente en `.github/workflows`, sin el `@ref` que a veces lo acompaña.
#[must_use]
pub fn workflow_path(raw: &str) -> Option<String> {
    let path = raw.split_once('@').map_or(raw, |(path, _)| path);
    let name = path.strip_prefix(WORKFLOWS)?;
    let yaml = [".yml", ".yaml"].iter().any(|end| name.ends_with(end));
    (yaml && !name.contains(['/', '\\']) && !name.contains(".."))
        .then(|| file_path(path))
        .flatten()
}

/// Los flujos del propio repositorio a los que llaman sus trabajos (un nivel), sin repetir.
#[must_use]
pub fn called_workflows(jobs: &[OutlineJob]) -> Vec<String> {
    let mut called = Vec::new();
    for path in jobs
        .iter()
        .filter_map(|job| job.uses.as_deref()?.strip_prefix("./"))
        .filter_map(workflow_path)
    {
        if called.len() < MAX_CALLED && !called.contains(&path) {
            called.push(path);
        }
    }
    called
}

/// El trabajo del flujo que da lugar a uno llamado `name` en GitHub; `None` si no hay exactamente uno. Las matrices
/// («nombre (a, b)») y los reutilizados («padre / hijo») cuentan como su padre.
fn declared<'a>(jobs: &'a [OutlineJob], name: &str) -> Option<&'a OutlineJob> {
    let named = |wanted: &str| {
        let mut found = jobs
            .iter()
            .filter(|job| job.name.as_deref().unwrap_or(&job.id) == wanted);
        (found.next(), found.next())
    };
    let parent = name.split_once(" / ").map_or(name, |(parent, _)| parent);
    for candidate in [name, parent] {
        match named(candidate) {
            (Some(job), None) => return Some(job),
            (Some(_), Some(_)) => return None,
            (None, _) => {}
        }
    }
    let mut matrix = parent
        .match_indices(" (")
        .filter(|_| parent.ends_with(')'))
        .filter_map(|(at, _)| match named(&parent[..at]) {
            (Some(job), None) => Some(job),
            _ => None,
        });
    let found = matrix.next();
    found.filter(|_| matrix.next().is_none())
}

/// De qué trabajos depende cada uno, o `None` si alguno no se puede emparejar con el archivo.
#[must_use]
pub fn job_needs(outline: &[OutlineJob], jobs: &[Job]) -> Option<HashMap<JobId, Vec<JobId>>> {
    if jobs.is_empty() {
        return None;
    }
    let matched: Vec<(JobId, &OutlineJob)> = jobs
        .iter()
        .map(|job| Some((job.id, declared(outline, &job.name)?)))
        .collect::<Option<_>>()?;
    Some(
        matched
            .iter()
            .map(|&(id, declared)| {
                let needs = matched
                    .iter()
                    .filter(|(_, other)| declared.needs.contains(&other.id))
                    .map(|&(other, _)| other)
                    .collect();
                (id, needs)
            })
            .collect(),
    )
}

/// Lo que se añade al detalle de una ejecución. Vacío si no se ha podido leer nada.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunInsight {
    pub info: Option<RunInfo>,
    pub annotations: Vec<Annotation>,
    /// Falso si GitHub no deja leerlos (falta el permiso «Checks») o no los tiene.
    pub annotations_available: bool,
    pub diagnosis: Option<Diagnosis>,
    /// `None` si los trabajos no se han podido emparejar con el archivo.
    pub needs: Option<HashMap<JobId, Vec<JobId>>>,
}

impl Default for RunInsight {
    fn default() -> Self {
        Self {
            info: None,
            annotations: Vec::new(),
            annotations_available: true,
            diagnosis: None,
            needs: None,
        }
    }
}

/// El archivo de un flujo en el commit de una ejecución, ya tapado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkflowFile {
    pub path: String,
    pub commit: String,
    /// Los archivos que se pueden pedir para esta ejecución: el suyo y los locales que llama.
    pub paths: Vec<String>,
    pub content: Result<Vec<CodeLine>, NoCode>,
    /// La línea en la que el YAML deja de entenderse.
    pub diagnosis_line: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryRun {
    pub run: RunId,
    pub status: RunStatus,
    /// Ya tapado.
    pub title: String,
    pub sha: String,
    pub started_at: Option<Timestamp>,
    pub duration: Option<Duration>,
}

/// Las últimas ejecuciones de un flujo en una rama, las más recientes primero.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunHistory {
    pub runs: Vec<HistoryRun>,
    /// La última correcta antes de la racha de fallos actual y la primera fallida de ella.
    pub streak: Option<(HistoryRun, HistoryRun)>,
}

impl RunHistory {
    /// Ordena y busca la racha. Las canceladas, omitidas o sin terminar no la cortan. Sin una correcta anterior no se
    /// sabe dónde empezó.
    #[must_use]
    pub fn new(mut runs: Vec<HistoryRun>) -> Self {
        runs.sort_by_key(|run| std::cmp::Reverse((run.started_at, run.run)));
        runs.truncate(HISTORY);
        let mut first_bad = None;
        let mut streak = None;
        for run in &runs {
            let RunStatus::Completed(conclusion) = run.status else {
                continue;
            };
            if conclusion.is_broken() {
                first_bad = Some(run);
            } else if conclusion == crate::ci::Conclusion::Success {
                streak = first_bad.map(|bad: &HistoryRun| (run.clone(), bad.clone()));
                break;
            }
        }
        Self { runs, streak }
    }
}

#[cfg(test)]
mod tests {
    use super::{HistoryRun, OutlineJob, RunHistory, called_workflows, job_needs, workflow_path};
    use crate::ci::{Conclusion, Job, RunStatus, RunnerOrigin};
    use crate::id::{JobId, RunId};
    use crate::time::Timestamp;

    fn declared(id: &str, name: Option<&str>, needs: &[&str]) -> OutlineJob {
        OutlineJob {
            id: id.to_owned(),
            name: name.map(str::to_owned),
            needs: needs.iter().map(|need| (*need).to_owned()).collect(),
            uses: None,
        }
    }

    fn job(id: u64, name: &str) -> Job {
        Job {
            id: JobId(id),
            run_id: RunId(1),
            name: name.to_owned(),
            origin: RunnerOrigin::GitHubHosted,
            runner: None,
            status: RunStatus::Queued,
            started_at: None,
            ended_at: None,
            steps: Vec::new(),
        }
    }

    #[test]
    fn jobs_are_matched_by_name_or_id_only_when_there_is_no_doubt() {
        let outline = [
            declared("a", Some("Build (release)"), &[]),
            declared("b", None, &["a"]),
        ];
        let needs =
            job_needs(&outline, &[job(1, "Build (release)"), job(2, "b (x, (y))")]).unwrap();
        assert_eq!(needs[&JobId(2)], [JobId(1)]);

        // El id de un trabajo con nombre no es como lo llama GitHub.
        assert_eq!(job_needs(&outline, &[job(1, "a")]), None);
        assert_eq!(job_needs(&outline, &[]), None);
        let twice = [
            declared("a", Some("same"), &[]),
            declared("b", Some("same"), &[]),
        ];
        assert_eq!(job_needs(&twice, &[job(1, "same")]), None);
        let expression = [declared("a", Some("test ${{ matrix.os }}"), &[])];
        assert_eq!(job_needs(&expression, &[job(1, "test linux")]), None);
    }

    #[test]
    fn only_workflow_files_of_the_repository_are_read() {
        assert_eq!(
            workflow_path(".github/workflows/ci.yml@refs/heads/main"),
            Some(".github/workflows/ci.yml".to_owned())
        );
        for path in [
            "dynamic/dependabot/dependabot-updates",
            ".github/workflows/../x.yml",
            ".github/workflows/sub/x.yml",
            ".github/workflows/x.sh",
            "x.yml",
        ] {
            assert_eq!(workflow_path(path), None, "{path}");
        }
        let calls: Vec<OutlineJob> = (0..8)
            .map(|n| OutlineJob {
                uses: Some(format!("./.github/workflows/{n}.yml")),
                ..OutlineJob::default()
            })
            .chain([OutlineJob {
                uses: Some("other/repo/.github/workflows/x.yml@main".to_owned()),
                ..OutlineJob::default()
            }])
            .collect();
        assert_eq!(called_workflows(&calls).len(), 5);
    }

    fn past(id: u64, conclusion: Conclusion) -> HistoryRun {
        HistoryRun {
            run: RunId(id),
            status: RunStatus::Completed(conclusion),
            title: String::new(),
            sha: id.to_string(),
            started_at: Some(Timestamp(i64::try_from(id).unwrap())),
            duration: None,
        }
    }

    #[test]
    fn the_streak_needs_a_success_before_the_first_failure() {
        use Conclusion::{Cancelled, Failure, Success};
        let streak = |runs: &[Conclusion]| {
            let runs = (1..).zip(runs).map(|(id, &c)| past(id, c)).collect();
            let found = RunHistory::new(runs).streak;
            found.map(|(good, bad)| (good.run.0, bad.run.0))
        };

        assert_eq!(
            streak(&[Success, Success, Failure, Cancelled, Failure]),
            Some((2, 3))
        );
        assert_eq!(streak(&[Failure, Failure]), None);
        assert_eq!(streak(&[Failure, Success]), None);
        assert_eq!(streak(&[Failure, Success, Cancelled]), None);
    }
}
