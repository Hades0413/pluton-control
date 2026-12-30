//! `pluton audit` y `pluton expirations`: los mismos casos de uso que la aplicación.

use std::collections::HashSet;
use std::fmt::Write;
use std::future::Future;

use pluton_application::ports::{
    AlertSource, AuditSource, AuditStore, CalendarFileError, CalendarFiles, CiSource, Clock,
    ConfigRepository, DataRepository, DeploymentSource, IdentityProvider, PullRequestSource,
    RepoSource, SecretStore,
};
use pluton_application::{
    AuditRun, CalendarError, Context, ExportCalendar, GetAuditReport, GetExpirations, RunAudit,
};
use pluton_contract::{
    AuditReportDto, AuditRuleDto, CalendarDto, CheckDto, ExpirationDto, NaReasonDto, OutcomeDto,
    RuleLevelDto, UnknownReasonDto,
};
use pluton_domain::sync::SyncError;
use tokio::runtime::Runtime;

use crate::args::{Cli, Command};
use crate::commands::{App, Streams, only, refresh, unless_interrupted};
use crate::exit;
use crate::text::{age, clean};

/// «vence en 3 d», «vence hoy», «venció hace 2 d».
pub(crate) fn due(days_left: i64) -> String {
    match days_left {
        0 => "vence hoy".to_owned(),
        days if days > 0 => format!("vence en {days} d"),
        days => format!("venció hace {} d", -days),
    }
}

/// Una caducidad en `pluton today`: no tiene enlace.
pub(crate) fn item_lines(out: &mut String, name: &str, renew_at: &str, date: &str, days_left: i64) {
    let when = due(days_left);
    // Escribir en un `String` no falla.
    writeln!(out, "Caducidad: {} {when} ({date})", clean(name)).ok();
    if !renew_at.is_empty() {
        writeln!(out, "  se renueva en: {}", clean(renew_at)).ok();
    }
}

/// Qué pide cada regla y cómo se cumple, sin jerga.
fn rule_text(rule: AuditRuleDto) -> (&'static str, &'static str) {
    match rule {
        AuditRuleDto::SecretScanning => (
            "Búsqueda de secretos de GitHub activada",
            "Settings > Code security: activa «Secret scanning» y «Push protection».",
        ),
        AuditRuleDto::NoEnvFiles => (
            "Sin archivos .env subidos",
            "Sácalos del repositorio, añádelos a .gitignore y cambia las claves que tuvieran.",
        ),
        AuditRuleDto::DependabotAlerts => (
            "Alertas de Dependabot activadas",
            "Settings > Code security: activa «Dependabot alerts».",
        ),
        AuditRuleDto::BranchProtection => (
            "Rama principal protegida",
            "Settings > Rules: crea una regla para la rama principal que exija PR.",
        ),
        AuditRuleDto::SafePullRequestTarget => (
            "Ningún flujo ejecuta código de un PR ajeno con secretos",
            "Usa «pull_request» en vez de «pull_request_target», o no descargues el código del PR.",
        ),
        AuditRuleDto::PinnedActions => (
            "Acciones fijadas a un commit",
            "Cambia cada «@v4» por el SHA completo del commit, con la versión en un comentario.",
        ),
        AuditRuleDto::WorkflowPermissions => (
            "Flujos con permisos mínimos",
            "Añade «permissions: contents: read» al principio de cada flujo.",
        ),
        AuditRuleDto::CiPresent => (
            "Hay comprobaciones automáticas (CI)",
            "Añade un flujo en .github/workflows que pruebe cada push y cada PR.",
        ),
        AuditRuleDto::SecretScanInCi => (
            "La CI busca secretos",
            "Añade un paso de gitleaks al flujo de comprobaciones.",
        ),
        AuditRuleDto::DependabotConfig => (
            "Dependencias que se actualizan solas",
            "Añade .github/dependabot.yml (con --json sale uno preparado).",
        ),
        AuditRuleDto::Lockfile => (
            "Versiones de dependencias fijadas en un archivo",
            "Sube el archivo de bloqueo que genera tu gestor de paquetes.",
        ),
        AuditRuleDto::Gitignore => (
            "Tiene .gitignore",
            "Añade uno que deje fuera claves, .env y lo que se genera.",
        ),
        AuditRuleDto::SecurityPolicy => (
            "Dice cómo avisar de un fallo de seguridad",
            "Añade un SECURITY.md (o uno en tu repositorio público .github para todos).",
        ),
        AuditRuleDto::License => ("Tiene licencia", "Añade un archivo LICENSE."),
        AuditRuleDto::JobTimeouts => (
            "Los trabajos de CI tienen tiempo límite",
            "Añade «timeout-minutes» a cada trabajo.",
        ),
        AuditRuleDto::Readme => (
            "Tiene README",
            "Añade un README que diga qué es y cómo se usa.",
        ),
    }
}

fn level_text(level: RuleLevelDto) -> &'static str {
    match level {
        RuleLevelDto::Important => "importante",
        RuleLevelDto::Recommended => "recomendable",
        RuleLevelDto::Off => "apagada",
    }
}

fn unknown_text(reason: UnknownReasonDto) -> &'static str {
    match reason {
        UnknownReasonDto::NotChecked => "aún sin mirar",
        UnknownReasonDto::NoPermission => "el token no tiene permiso para verlo",
        UnknownReasonDto::Plan => "tu plan de GitHub no lo ofrece aquí",
        UnknownReasonDto::Incomplete => "no se ha podido leer entero",
    }
}

fn not_applicable(checks: &[CheckDto]) -> Option<&'static str> {
    checks.iter().find_map(|check| match check.outcome {
        OutcomeDto::NotApplicable {
            reason: NaReasonDto::Archived,
        } => Some("archivado: no se audita"),
        OutcomeDto::NotApplicable {
            reason: NaReasonDto::Fork,
        } => Some("copia de otro repositorio: no se audita"),
        _ => None,
    })
}

pub(crate) fn audit_text(report: &AuditReportDto, now: i64) -> String {
    let mut out = match report.checked_at {
        Some(_) => format!("Auditoría · datos de {}\n", age(now, report.checked_at)),
        None => "Auditoría · sin datos todavía\n".to_owned(),
    };
    let missing: Vec<_> = report
        .rules
        .iter()
        .filter(|rule| rule.failing > 0)
        .collect();
    if !missing.is_empty() {
        out.push_str("\nLo que falta en más repositorios:\n");
        for rule in missing {
            let total = rule.failing + rule.passing;
            let unknown = if rule.unknown > 0 {
                format!(" (no se sabe en {})", rule.unknown)
            } else {
                String::new()
            };
            // Escribir en un `String` no falla.
            writeln!(
                out,
                "  [{}] {}: falta en {} de {total}{unknown}",
                level_text(rule.level),
                rule_text(rule.rule).0,
                rule.failing,
            )
            .ok();
        }
    }
    for repo in &report.repos {
        writeln!(
            out,
            "\n{}/{}",
            clean(&repo.repo.owner),
            clean(&repo.repo.name)
        )
        .ok();
        if let Some(why) = not_applicable(&repo.checks) {
            writeln!(out, "  {why}").ok();
            continue;
        }
        if repo.checked_at.is_none() {
            out.push_str("  aún sin mirar\n");
            continue;
        }
        let mut passing = 0;
        for check in &repo.checks {
            let (title, fix) = rule_text(check.rule);
            let level = level_text(check.level);
            match check.outcome {
                OutcomeDto::Pass => passing += 1,
                OutcomeDto::Fail => {
                    writeln!(out, "  ✗ [{level}] {title}").ok();
                    if !check.detail.is_empty() {
                        let detail: Vec<String> =
                            check.detail.iter().map(|each| clean(each)).collect();
                        writeln!(out, "      en: {}", detail.join(", ")).ok();
                    }
                    writeln!(out, "      {fix}").ok();
                }
                OutcomeDto::Unknown { reason } => {
                    writeln!(out, "  ? [{level}] {title}: {}", unknown_text(reason)).ok();
                }
                OutcomeDto::NotApplicable { .. } => {}
            }
        }
        writeln!(out, "  ✓ cumple {passing}").ok();
    }
    if report.repos.is_empty() {
        out.push_str("No hay repositorios que auditar.\n");
    }
    out
}

fn expirations_text(calendar: &CalendarDto) -> String {
    if calendar.entries.is_empty() {
        return "No hay caducidades: apúntalas en la aplicación (pantalla «Caducidades»).\n"
            .to_owned();
    }
    let mut out = String::from("Caducidades\n");
    for entry in &calendar.entries {
        line(&mut out, entry);
    }
    out
}

fn line(out: &mut String, entry: &ExpirationDto) {
    let what = if entry.id.is_some() {
        clean(&entry.name)
    } else {
        format!("Token de GitHub de {}", clean(&entry.name))
    };
    // Escribir en un `String` no falla.
    writeln!(out, "{}  {what}: {}", entry.date, due(entry.days_left)).ok();
    if !entry.purpose.is_empty() {
        writeln!(out, "    para: {}", clean(&entry.purpose)).ok();
    }
    if !entry.renew_at.is_empty() {
        writeln!(out, "    se renueva en: {}", clean(&entry.renew_at)).ok();
    }
}

fn audit_code(run: AuditRun, pending: u32) -> u8 {
    match run.error {
        Some(SyncError::Unauthorized | SyncError::Keyring) => exit::ACCESS,
        Some(_) => exit::INCOMPLETE,
        None if pending > 0 => exit::INCOMPLETE,
        None => exit::OK,
    }
}

pub fn run_planning<G, S, D, C, K, F>(
    app: &App<'_, G, S, D, C, K>,
    files: &impl CalendarFiles,
    cli: &Cli,
    runtime: &Runtime,
    streams: &mut Streams<'_>,
    interrupt: impl FnOnce() -> F,
) -> u8
where
    G: IdentityProvider
        + RepoSource
        + AlertSource
        + PullRequestSource
        + CiSource
        + DeploymentSource
        + AuditSource,
    S: SecretStore,
    D: DataRepository + AuditStore,
    C: ConfigRepository,
    K: Clock,
    F: Future<Output = ()>,
{
    let audit = matches!(cli.command, Some(Command::Audit));
    let mut ctx = Context::local();
    if audit && let Some(wanted) = &cli.only_owner {
        match runtime.block_on(only(app, wanted, &ctx)) {
            Ok(Ok(found)) => ctx = found,
            Ok(Err(message)) => {
                streams.note(message);
                return exit::FAILURE;
            }
            Err(error) => return streams.fail(error),
        }
    }
    let mut run = AuditRun::default();
    if !cli.offline {
        let work = async {
            refresh(app, &ctx, streams).await?;
            if !audit {
                return Ok(AuditRun::default());
            }
            streams.note("Auditando los repositorios a los que les toca…");
            RunAudit {
                github: app.github,
                secrets: app.secrets,
                data: app.data,
                config: app.config,
                clock: app.clock,
            }
            .execute(&ctx, None, usize::MAX, &mut HashSet::new())
            .await
        };
        match runtime.block_on(async { unless_interrupted(work, interrupt()).await }) {
            None => {
                streams.note("Interrumpido: lo ya leído queda en la caché.");
                return exit::INTERRUPTED;
            }
            Some(Err(error)) => return streams.fail(error),
            Some(Ok(found)) => run = found,
        }
    }
    let now = app.clock.now().0;
    if audit {
        let use_case = GetAuditReport {
            data: app.data,
            config: app.config,
            state: app.state,
        };
        let overview = match runtime.block_on(use_case.execute(&ctx)) {
            Ok(overview) => overview,
            Err(error) => return streams.fail(error),
        };
        let report = AuditReportDto::new(overview, false, run.error);
        if run.error.is_some() {
            streams.note(
                "No se ha podido leer todo de GitHub: lo que falta sale como «aún sin mirar».",
            );
        }
        let code = audit_code(run, report.pending);
        return streams.report(cli.json, &report, |report| audit_text(report, now), code);
    }

    let list = || GetExpirations {
        data: app.data,
        config: app.config,
        clock: app.clock,
        state: app.state,
    };
    let entries = match runtime.block_on(list().execute(&ctx)) {
        Ok(entries) => entries,
        Err(error) => return streams.fail(error),
    };
    if let Some(Command::Expirations { ics: Some(path) }) = &cli.command {
        let export = ExportCalendar {
            list: list(),
            files,
        };
        match runtime.block_on(export.execute(&ctx, path)) {
            Ok((written, count)) => {
                streams.note(&format!(
                    "{count} caducidades exportadas a {}.",
                    clean(&written)
                ));
            }
            Err(CalendarError::App(error)) => return streams.fail(error),
            Err(CalendarError::File(CalendarFileError::Path)) => {
                streams.note(
                    "No se puede usar esa ruta: tiene que ser absoluta, acabar en .ics y estar en una carpeta que \
                     exista.",
                );
                return exit::FAILURE;
            }
            Err(CalendarError::File(CalendarFileError::Io) | CalendarError::Invalid(_)) => {
                streams.note("No se ha podido escribir el calendario.");
                return exit::FAILURE;
            }
        }
    }
    let calendar = CalendarDto {
        entries: entries.into_iter().map(Into::into).collect(),
    };
    streams.report(cli.json, &calendar, expirations_text, exit::OK)
}
