//! Los DTO como texto legible. Todo lo que viene de GitHub pasa por [`clean`].

use std::fmt::Write;

use pluton_contract::{
    AccessStateDto, AccountDto, AlertCountsDto, AvailabilityDto, CiReportDto, CiRunDto,
    CiStatusDto, ConclusionDto, ConnectedAccountDto, DeploymentStateDto, InboxItemDto, JobDto,
    LabelDto, OwnerTypeDto, RepoDeploymentsDto, RepoRefDto, RepoReportDto, ReposReportDto,
    ResourceDto, RunStatusDto, RunnerOriginDto, SeverityDto, TodayReportDto, TokenIssueDto,
    VisibilityDto,
};

use crate::text::{age, clean, span};

/// Con datos más antiguos que esto ya no se dice «Todo bien»: la cadencia más lenta es de una hora.
pub(crate) use pluton_contract::views::STALE_SECS;

fn name(repo: &RepoRefDto) -> String {
    format!("{}/{}", clean(&repo.owner), clean(&repo.name))
}

fn header(title: &str, updated_at: Option<i64>, now: i64) -> String {
    match updated_at {
        Some(_) => format!("{title} · datos de {}\n", age(now, updated_at)),
        None => format!("{title} · datos incompletos\n"),
    }
}

pub(crate) fn today(report: &TodayReportDto) -> String {
    let data = &report.data;
    let now = data.generated_at;
    let mut out = header("Hoy", data.updated_at, now);
    for item in &report.items {
        item_lines(&mut out, item, now);
    }
    if !report.postponed.is_empty() {
        out.push_str("\nPospuestos u ocultos:\n");
        for each in &report.postponed {
            item_lines(&mut out, &each.item, now);
            let back = each.until.map_or_else(
                || "  oculto hasta que cambie".to_owned(),
                |until| format!("  vuelve en {}", span(until - now)),
            );
            writeln!(out, "{back}").ok();
        }
    } else if report.postponed_count > 0 {
        writeln!(
            out,
            "Pospuestos u ocultos: {} (míralos con `pluton today --all`).",
            report.postponed_count
        )
        .ok();
    }
    let stale = data.updated_at.is_some_and(|at| now - at > STALE_SECS);
    out.push_str(match (report.items.is_empty(), data.complete) {
        (true, true) if report.all_good && !stale && data.hidden_owners > 0 => {
            "Todo bien en los propietarios que ves (hay ocultos).\n"
        }
        (true, true) if report.all_good && !stale => "Todo bien.\n",
        (true, true) if report.postponed_count > 0 && !stale => "Nada más en la bandeja.\n",
        (true, true) => "Nada en la bandeja según datos antiguos.\n",
        (true, false) => "Nada en la bandeja, pero faltan datos: no se puede dar por bueno.\n",
        (false, false) => "Faltan datos: puede haber más.\n",
        (false, true) => "",
    });
    out
}

/// Desde cuándo está rota; si no se sabe, al menos cuándo falló por última vez, dicho como tal.
fn broken_for(since: Option<i64>, last: Option<i64>, now: i64) -> String {
    match (since, last) {
        (Some(at), _) => format!(" · rota desde {}", age(now, Some(at))),
        (None, Some(at)) => format!(" · último fallo {}", age(now, Some(at))),
        (None, None) => String::new(),
    }
}

fn alert_title(severity: SeverityDto) -> &'static str {
    match severity {
        SeverityDto::Critical => "Alerta crítica",
        SeverityDto::High => "Alerta alta",
        SeverityDto::Medium => "Alerta media",
        SeverityDto::Low => "Alerta baja",
    }
}

/// El tipo del secreto y, si se sabe, dónde está.
fn secret(repo: &str, number: u32, kind: &str, path: Option<&str>, line: Option<u32>) -> String {
    let place = match (path, line) {
        (Some(path), Some(line)) => format!(" en {}:{line}", clean(path)),
        (Some(path), None) => format!(" en {}", clean(path)),
        (None, _) => String::new(),
    };
    format!("{repo} #{number} {}{place}", clean(kind))
}

fn item_lines(out: &mut String, item: &InboxItemDto, now: i64) {
    let (kind, what, url) = match item {
        InboxItemDto::Expiration {
            name,
            renew_at,
            date,
            days_left,
            ..
        } => return crate::planning::item_lines(out, name, renew_at, date, *days_left),
        InboxItemDto::LeakedSecret {
            repo,
            number,
            secret_type,
            path,
            line,
            url,
            ..
        } => (
            "Secreto filtrado",
            secret(&name(repo), *number, secret_type, path.as_deref(), *line),
            url,
        ),
        InboxItemDto::DependencyAlert {
            repo,
            number,
            severity,
            summary,
            url,
            ..
        } => (
            alert_title(*severity),
            format!("{} #{number} {}", name(repo), clean(summary)),
            url,
        ),
        InboxItemDto::BrokenDefaultBranch {
            repo,
            workflow,
            branch,
            url,
            broken_since,
            last_failed_at,
            ..
        } => (
            "CI rota",
            format!(
                "{} {} ({}){}",
                name(repo),
                clean(workflow),
                clean(branch),
                broken_for(*broken_since, *last_failed_at, now)
            ),
            url,
        ),
        InboxItemDto::FailedDeployment {
            repo,
            environment,
            url,
            created_at,
            ..
        } => (
            "Despliegue fallido",
            format!(
                "{} en {} ({})",
                name(repo),
                clean(environment),
                age(now, Some(*created_at))
            ),
            url,
        ),
        InboxItemDto::GreenPullRequest {
            repo,
            number,
            title,
            url,
            created_at,
            ..
        } => (
            "PR en verde",
            format!(
                "{} #{number} {}{}",
                name(repo),
                clean(title),
                created_at.map_or_else(String::new, |at| format!(
                    " · abierto {}",
                    age(now, Some(at))
                ))
            ),
            url,
        ),
        InboxItemDto::Token {
            owner, issue, url, ..
        } => (
            "Token",
            format!("{}: {}", clean(owner), token_issue(*issue, now)),
            url,
        ),
    };
    // Escribir en un `String` no falla.
    writeln!(out, "• {kind}: {what}\n  {}", clean(url)).ok();
}

pub(crate) fn token_issue(issue: TokenIssueDto, now: i64) -> String {
    match issue {
        TokenIssueDto::PendingApproval => "pendiente de aprobación".to_owned(),
        TokenIssueDto::Expiring { expires_at } => expiry(expires_at, now),
        TokenIssueDto::Rejected => "rechazado por GitHub".to_owned(),
    }
}

fn expiry(expires_at: i64, now: i64) -> String {
    if expires_at <= now {
        "caducado".to_owned()
    } else {
        format!("caduca en {}", span(expires_at - now))
    }
}

pub(crate) fn repos(report: &ReposReportDto) -> String {
    let data = &report.data;
    let now = data.generated_at;
    let mut out = header("Repositorios", data.updated_at, now);
    for entry in &report.repos {
        repo_line(&mut out, entry, now);
    }
    if report.repos.is_empty() {
        out.push_str("No hay repositorios en la caché.\n");
    }
    if !data.complete {
        out.push_str("Faltan datos o alguna fuente falló.\n");
    }
    out
}

fn known<T: Copy>(value: AvailabilityDto<T>, text: impl FnOnce(T) -> String) -> String {
    match value {
        AvailabilityDto::Known(value) => text(value),
        AvailabilityDto::NoPermission => "sin permiso".to_owned(),
        AvailabilityDto::Unavailable => "no disponible".to_owned(),
        AvailabilityDto::NotSynced => "sin consultar".to_owned(),
    }
}

fn counts(counts: AlertCountsDto) -> String {
    let parts: Vec<String> = [
        (counts.critical, "críticas"),
        (counts.high, "altas"),
        (counts.medium, "medias"),
        (counts.low, "bajas"),
    ]
    .iter()
    .filter(|(count, _)| *count > 0)
    .map(|(count, label)| format!("{label}: {count}"))
    .collect();
    if parts.is_empty() {
        "0".to_owned()
    } else {
        parts.join(", ")
    }
}

fn repo_line(out: &mut String, entry: &RepoReportDto, now: i64) {
    let RepoReportDto { repo, health } = entry;
    let mut tags = String::new();
    for label in &repo.labels {
        tags.push_str(match label {
            LabelDto::Work => " [trabajo]",
            LabelDto::Client => " [cliente]",
        });
    }
    let visibility = match repo.visibility {
        VisibilityDto::Public => "público",
        VisibilityDto::Private => "privado",
        VisibilityDto::Internal => "interno",
    };
    let archived = if repo.archived { ", archivado" } else { "" };
    let ci = known(health.default_branch_ci, |status| {
        match status {
            CiStatusDto::Passing => "correcta",
            CiStatusDto::Broken => "rota",
            CiStatusDto::NoRuns => "sin ejecuciones",
        }
        .to_owned()
    });
    let updated = health.updated;
    // El dato más antiguo de la línea.
    let oldest = [
        updated.dependabot,
        updated.secrets,
        updated.pull_requests,
        updated.runs,
    ]
    .into_iter()
    .flatten()
    .min();
    writeln!(
        out,
        "{}/{}{tags} ({visibility}{archived}) · CI {ci} · Dependabot {} · secretos {} · PR {} · {}",
        clean(&repo.owner),
        clean(&repo.name),
        known(health.dependabot, counts),
        known(health.secrets, |count| count.to_string()),
        known(health.open_pull_requests, |count| count.to_string()),
        age(now, oldest),
    )
    .ok();
}

fn run_status(status: RunStatusDto) -> &'static str {
    match status {
        RunStatusDto::Queued => "en cola",
        RunStatusDto::Waiting => "esperando",
        RunStatusDto::InProgress => "en marcha",
        RunStatusDto::Completed { conclusion } => match conclusion {
            ConclusionDto::Success => "correcta",
            ConclusionDto::Failure => "fallida",
            ConclusionDto::Cancelled => "cancelada",
            ConclusionDto::Skipped => "omitida",
            ConclusionDto::Neutral => "neutra",
            ConclusionDto::TimedOut => "agotó el tiempo",
            ConclusionDto::ActionRequired => "requiere acción",
            ConclusionDto::StartupFailure => "no arrancó",
            ConclusionDto::Stale => "obsoleta",
        },
    }
}

pub(crate) fn ci(report: &CiReportDto) -> String {
    let data = &report.data;
    let now = data.generated_at;
    let mut out = header("CI/CD", data.updated_at, now);
    for entry in &report.runs {
        let run = &entry.run;
        let secs = |value: u64| span(i64::try_from(value).unwrap_or(i64::MAX));
        let mut time = match (run.status, run.elapsed_secs) {
            (RunStatusDto::InProgress, Some(elapsed)) => secs(elapsed),
            _ => age(now, run.started_at),
        };
        if run.status == RunStatusDto::InProgress {
            if let Some(estimated) = run.estimated_secs {
                write!(time, " de ~{}", secs(estimated)).ok();
            }
            if run.long_running {
                time.push_str(" · lleva demasiado");
            }
        }
        writeln!(
            out,
            "{:<9} {} · {} ({}) {} · {} de {} · {time}\n  {}",
            run_status(run.status),
            name(&entry.repo),
            clean(&run.workflow),
            clean(&run.branch),
            clean(&run.sha).chars().take(7).collect::<String>(),
            clean(&run.event),
            clean(&run.actor),
            clean(&run.url),
        )
        .ok();
        job_lines(&mut out, entry, now);
    }
    if report.runs.is_empty() {
        out.push_str("No hay ejecuciones en la caché.\n");
    }
    deployment_lines(&mut out, &report.deployments, now);
    if !data.complete {
        out.push_str("Faltan datos o alguna fuente falló.\n");
    }
    out
}

/// Dónde corre y por qué paso va cada trabajo sin terminar.
fn job_lines(out: &mut String, entry: &CiRunDto, now: i64) {
    let unfinished = |job: &&JobDto| !matches!(job.status, RunStatusDto::Completed { .. });
    for job in entry.jobs.iter().filter(unfinished) {
        let origin = match job.origin {
            RunnerOriginDto::GitHubHosted => "en GitHub",
            RunnerOriginDto::SelfHosted => "en ejecutor propio",
        };
        let runner = job
            .runner
            .as_deref()
            .map_or_else(String::new, |runner| format!(" ({})", clean(runner)));
        let current = job
            .steps
            .iter()
            .find(|step| Some(step.number) == job.current_step);
        let step = match current {
            Some(step) => format!(
                "paso {}/{}: {}",
                step.number,
                job.steps.len(),
                clean(&step.name)
            ),
            None => run_status(job.status).to_owned(),
        };
        writeln!(
            out,
            "    {} {origin}{runner} · {step} · leído {}",
            clean(&job.name),
            age(now, entry.jobs_updated_at),
        )
        .ok();
    }
}

fn deployment_state(state: DeploymentStateDto) -> &'static str {
    match state {
        DeploymentStateDto::Pending => "pendiente",
        DeploymentStateDto::Queued => "en cola",
        DeploymentStateDto::InProgress => "en marcha",
        DeploymentStateDto::Success => "correcto",
        DeploymentStateDto::Failure => "fallido",
        DeploymentStateDto::Error => "con error",
        DeploymentStateDto::Inactive => "inactivo",
    }
}

/// Lo que no se sabe se dice; un repositorio sin despliegues no ocupa línea.
fn deployment_lines(out: &mut String, repos: &[RepoDeploymentsDto], now: i64) {
    out.push_str("Despliegues\n");
    let before = out.len();
    for entry in repos {
        let repo = name(&entry.repo);
        let unknown = match &entry.environments {
            AvailabilityDto::Known(environments) => {
                for deployment in environments {
                    writeln!(
                        out,
                        "  {repo} · {}: {} {} · {} · dato de {}",
                        clean(&deployment.environment),
                        clean(&deployment.version),
                        deployment_state(deployment.state),
                        age(now, Some(deployment.created_at)),
                        age(now, entry.updated_at),
                    )
                    .ok();
                }
                continue;
            }
            AvailabilityDto::NoPermission => "sin permiso",
            AvailabilityDto::Unavailable => "no disponible",
            AvailabilityDto::NotSynced => "sin consultar",
        };
        writeln!(out, "  {repo}: {unknown}").ok();
    }
    if out.len() == before {
        out.push_str("  Sin despliegues.\n");
    }
}

pub(crate) fn resource(resource: ResourceDto) -> &'static str {
    match resource {
        ResourceDto::Repos => "repositorios",
        ResourceDto::DependabotAlerts => "alertas de Dependabot",
        ResourceDto::SecretAlerts => "alertas de secretos",
        ResourceDto::PullRequests => "PR",
        ResourceDto::Runs => "ejecuciones de CI",
        ResourceDto::Deployments => "despliegues",
    }
}

/// Nombre del permiso de lectura en GitHub.
pub(crate) fn permission(resource: ResourceDto) -> &'static str {
    match resource {
        ResourceDto::Repos => "Metadata",
        ResourceDto::DependabotAlerts => "Dependabot alerts",
        ResourceDto::SecretAlerts => "Secret scanning alerts",
        ResourceDto::PullRequests => "Pull requests",
        ResourceDto::Runs => "Actions",
        ResourceDto::Deployments => "Deployments",
    }
}

fn account_line(account: &AccountDto, now: i64) -> String {
    let kind = match account.owner_type {
        OwnerTypeDto::User => "usuario",
        OwnerTypeDto::Organization => "organización",
    };
    let access = match account.access {
        AccessStateDto::Granted => "acceso correcto",
        AccessStateDto::PendingApproval => "pendiente de aprobación",
        AccessStateDto::Unauthorized => "token no válido",
        AccessStateDto::KeyringLocked => "llavero bloqueado",
    };
    let expires = account
        .expires_at
        .map_or_else(String::new, |at| format!(" · {}", expiry(at, now)));
    let hidden = if account.hidden { " · oculto" } else { "" };
    format!(
        "{} · {kind} · {access}{expires}{hidden}",
        clean(&account.owner)
    )
}

pub(crate) fn accounts(accounts: &[AccountDto], now: i64) -> String {
    let mut out = String::new();
    for account in accounts {
        writeln!(out, "{}", account_line(account, now)).ok();
    }
    out
}

pub(crate) fn connected(report: &ConnectedAccountDto, now: i64) -> String {
    let readable: Vec<&str> = report.readable.iter().map(|&r| resource(r)).collect();
    format!(
        "Cuenta conectada: {}\nPuede leer: {}.\n",
        account_line(&report.account, now),
        readable.join(", ")
    )
}
