//! Auditor, caducidades e inventario con los falsos.

#![expect(
    clippy::unwrap_used,
    clippy::unused_async_trait_impl,
    reason = "pruebas con falsos que responden al instante"
)]

use std::collections::HashSet;

use pluton_application::ports::{
    AuditReading, AuditSource, CalendarFileError, CalendarFiles, FetchError,
};
use pluton_application::{
    AppError, AuditOverview, AuditRun, CalendarEntryView, CalendarError, ExpirationDraft,
    ExportCalendar, GetAuditReport, GetExpirations, GetInventory, Inventory, PostponeItems,
    RemoveExpiration, RunAudit, SaveExpiration, SecretString, SetInventoryMonths, SetRepoKept,
};
use pluton_domain::audit::{AuditFacts, AuditRule, Outcome};
use pluton_domain::expiry::{Date, ExpiryStatus, InvalidExpiration};
use pluton_domain::id::RepoId;
use pluton_domain::inbox::InboxItem;
use pluton_domain::labels::Scope;
use pluton_domain::preferences::Language;
use pluton_domain::repo::Repo;
use pluton_domain::sync::SyncError;
use pluton_domain::time::Timestamp;
use pluton_domain::triage::Postpone;

use crate::fakes::{World, block_on, repo};

const DAY: i64 = 86_400;

fn audit(world: &World, since: Option<Timestamp>, limit: usize) -> AuditRun {
    let use_case = RunAudit {
        github: &world.github,
        secrets: &world.secrets,
        data: &world.data,
        config: &world.config,
        clock: &world.clock,
    };
    let mut tried = HashSet::new();
    block_on(use_case.execute(&world.ctx, since, limit, &mut tried)).unwrap()
}

fn report(world: &World) -> AuditOverview {
    let use_case = GetAuditReport {
        data: &world.data,
        config: &world.config,
        state: &world.local,
    };
    block_on(use_case.execute(&world.ctx)).unwrap()
}

fn audited(world: &World) -> Vec<String> {
    std::mem::take(&mut world.remote().audited)
}

#[test]
fn each_repo_is_read_once_a_day_and_on_demand() {
    let world = World::synced();

    assert_eq!(audit(&world, None, 1).pending, 1);
    assert_eq!(audit(&world, None, 1).checked, 1);
    assert_eq!(audited(&world), ["alpha", "beta"]);
    // Recién mirados: nada que pedir.
    assert_eq!(audit(&world, None, 9), AuditRun::default());
    world.advance(DAY - 1);
    assert_eq!(audit(&world, None, 9).checked, 0);
    world.advance(1);
    assert_eq!(audit(&world, None, 9).checked, 2);
    // A mano, sin esperar al día.
    audited(&world);
    world.advance(10);
    let since = Timestamp(*world.clock.0.lock().unwrap());
    assert_eq!(audit(&world, Some(since), 9).checked, 2);
    assert_eq!(audit(&world, Some(since), 9).checked, 0);
}

#[test]
fn excluded_hidden_archived_and_forked_repos_are_never_read() {
    let world = World::synced();
    world.db().repos[0].archived = true;
    world.hide("example-org");

    assert_eq!(audit(&world, None, 9), AuditRun::default());
    assert_eq!(audited(&world), Vec::<String>::new());

    world.db().repos[0].archived = false;
    world.db().repos[0].fork = true;
    assert_eq!(audit(&world, None, 9).checked, 0);
    world.db().repos[0].fork = false;
    world
        .rules()
        .excluded
        .push(Scope::Owner("example-user".to_owned()));
    assert_eq!(audit(&world, None, 9).checked, 0);
    assert_eq!(audited(&world), Vec::<String>::new());
    assert_eq!(report(&world).repos.len(), 0);
}

#[test]
fn a_limited_account_stops_and_nothing_is_stored() {
    let world = World::synced();
    world.remote().audit_error = Some(FetchError::Failed(SyncError::Network));

    let run = audit(&world, None, 9);

    assert_eq!(run.error, Some(SyncError::Network));
    assert_eq!(run.checked, 0);
    // Una por cuenta: la segunda también falla y se para.
    assert_eq!(audited(&world).len(), 2);
    assert!(world.db().audits.is_empty());
    assert_eq!(report(&world).pending, 2);
}

#[test]
fn the_report_orders_rules_and_counts_each_state() {
    let world = World::synced();
    audit(&world, None, 9);

    let overview = report(&world);

    assert_eq!(overview.repos.len(), 2);
    assert_eq!(overview.pending, 0);
    assert_eq!(overview.checked_at, Some(Timestamp(10_000_000)));
    let branch = overview
        .rules
        .iter()
        .find(|rule| rule.rule == AuditRule::BranchProtection)
        .unwrap();
    // Los falsos dicen «vacío»: no aplica, ni cumple ni falla.
    assert_eq!(
        (branch.failing, branch.passing, branch.not_applicable),
        (0, 0, 2)
    );
    assert!(
        overview.repos[0]
            .checks
            .iter()
            .all(|check| matches!(check.outcome, Outcome::NotApplicable(_)))
    );
}

fn draft(name: &str, date: &str) -> ExpirationDraft {
    ExpirationDraft {
        name: name.to_owned(),
        date: date.to_owned(),
        ..ExpirationDraft::default()
    }
}

fn save(world: &World, draft: ExpirationDraft) -> Result<u32, CalendarError> {
    block_on(
        SaveExpiration {
            state: &world.local,
        }
        .execute(&world.ctx, draft),
    )
}

fn expirations(world: &World) -> Vec<CalendarEntryView> {
    let use_case = GetExpirations {
        data: &world.data,
        config: &world.config,
        clock: &world.clock,
        state: &world.local,
    };
    block_on(use_case.execute(&world.ctx)).unwrap()
}

/// El día del reloj falso (10 000 000 s).
fn day(offset: i64) -> String {
    Date(10_000_000 / DAY + offset).to_string()
}

#[test]
fn entries_are_kept_edited_and_removed_and_credentials_are_refused() {
    let world = World::synced();

    let first = save(&world, draft("Dominio", &day(30))).unwrap();
    let second = save(&world, draft("Certificado", &day(3))).unwrap();
    assert_ne!(first, second);
    let secret = save(&world, draft("ghp_abcdefghijklmnop", &day(1)));
    assert_eq!(
        secret,
        Err(CalendarError::Invalid(InvalidExpiration::Credential))
    );
    let edited = ExpirationDraft {
        id: Some(first),
        ..draft("Dominio nuevo", &day(60))
    };
    assert_eq!(save(&world, edited), Ok(first));
    let gone = ExpirationDraft {
        id: Some(999),
        ..draft("Nada", &day(1))
    };
    assert_eq!(
        save(&world, gone),
        Err(CalendarError::App(AppError::NotFound))
    );

    let names: Vec<String> = expirations(&world).into_iter().map(|e| e.name).collect();
    assert_eq!(names, ["Certificado", "Dominio nuevo"]);

    block_on(
        RemoveExpiration {
            state: &world.local,
        }
        .execute(&world.ctx, second),
    )
    .unwrap();
    assert_eq!(expirations(&world).len(), 1);
}

#[test]
fn a_connected_token_is_listed_with_its_date() {
    let world = World::synced();
    world.db().accounts[0].expires_at = Some(Timestamp(10_000_000 + 5 * DAY));

    let entries = expirations(&world);

    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].id, None);
    assert_eq!(entries[0].days_left, 5);
    assert_eq!(entries[0].status, ExpiryStatus::Soon);
}

#[test]
fn what_is_due_shows_in_today_and_can_be_postponed_until_it_expires() {
    let world = World::synced();
    save(&world, draft("Dominio", &day(10))).unwrap();
    save(&world, draft("Lejano", &day(90))).unwrap();
    let shown = |world: &World| -> Vec<String> {
        world
            .today(&world.ctx)
            .unwrap()
            .items
            .iter()
            .filter(|item| matches!(item, InboxItem::Expiration { .. }))
            .map(InboxItem::key)
            .collect()
    };
    assert_eq!(shown(&world), ["expiry:1"]);
    assert!(!world.today(&world.ctx).unwrap().all_good);

    let postpone = PostponeItems {
        data: &world.data,
        config: &world.config,
        clock: &world.clock,
        triage: &world.local,
    };
    let keys = ["expiry:1".to_owned()];
    assert_eq!(
        block_on(postpone.execute(&world.ctx, &keys, Postpone::Month)),
        Ok(1)
    );
    assert_eq!(shown(&world), Vec::<String>::new());
    // Al vencer empeora y vuelve aunque siga pospuesto.
    world.advance(11 * DAY);
    assert_eq!(shown(&world), ["expiry:1"]);
}

#[derive(Default)]
struct Written(std::sync::Mutex<Vec<(String, String)>>);

impl CalendarFiles for Written {
    async fn write(&self, path: &str, text: String) -> Result<String, CalendarFileError> {
        self.0.lock().unwrap().push((path.to_owned(), text));
        Ok(path.to_owned())
    }
}

#[test]
fn the_calendar_carries_entries_and_tokens_but_never_excluded_owners() {
    let world = World::synced();
    world.db().accounts[0].expires_at = Some(Timestamp(10_000_000 + 5 * DAY));
    world.db().accounts[1].expires_at = Some(Timestamp(10_000_000 + 6 * DAY));
    world.hide("example-org");
    save(&world, draft("Dominio", &day(30))).unwrap();
    let files = Written::default();
    let export = ExportCalendar {
        list: GetExpirations {
            data: &world.data,
            config: &world.config,
            clock: &world.clock,
            state: &world.local,
        },
        files: &files,
    };

    let (_, count) = block_on(export.execute(&world.ctx, "/tmp/x.ics")).unwrap();

    assert_eq!(count, 2);
    let text = files.0.lock().unwrap()[0].1.clone();
    assert!(text.contains("SUMMARY:Dominio"));
    assert!(text.contains("Token de GitHub de example-user"));
    assert!(!text.contains("example-org"));
}

fn inventory(world: &World) -> Inventory {
    let use_case = GetInventory {
        data: &world.data,
        config: &world.config,
        clock: &world.clock,
        state: &world.local,
    };
    block_on(use_case.execute(&world.ctx)).unwrap()
}

#[test]
fn idle_repos_are_suggested_until_kept() {
    let world = World::synced();
    for repo in &mut world.db().repos {
        repo.last_activity = Some(Timestamp(0));
    }
    world.advance(200 * DAY);
    let names = |list: &[pluton_application::Candidate]| -> Vec<String> {
        list.iter().map(|each| each.repo.name.clone()).collect()
    };
    assert_eq!(names(&inventory(&world).suggested), ["alpha", "beta"]);

    let keep = SetRepoKept {
        data: &world.data,
        config: &world.config,
        state: &world.local,
    };
    let kept_id = world.db().repos[0].id;
    block_on(keep.execute(&world.ctx, kept_id, true)).unwrap();
    let found = inventory(&world);
    assert_eq!(names(&found.suggested), ["beta"]);
    assert_eq!(names(&found.kept), ["alpha"]);
    assert_eq!(
        block_on(keep.execute(&world.ctx, RepoId(999), true)),
        Err(AppError::NotFound)
    );

    let months = SetInventoryMonths {
        state: &world.local,
    };
    block_on(months.execute(&world.ctx, 12)).unwrap();
    assert_eq!(inventory(&world).suggested.len(), 0);
    assert!(block_on(months.execute(&world.ctx, 5)).is_err());

    world.hide("example-org");
    block_on(months.execute(&world.ctx, 6)).unwrap();
    assert_eq!(inventory(&world).suggested.len(), 0);
}

#[test]
fn an_account_without_token_neither_uses_up_the_batch_nor_keeps_the_pass_open() {
    let world = World::synced();
    for n in 0..25 {
        let extra = repo(100 + n, 1, "example-user", &format!("extra-{n}"));
        world.db().repos.push(extra);
    }
    world.db().repos.retain(|each| each.id != RepoId(20));
    world.db().repos.push(repo(5000, 2, "example-org", "gamma"));
    world.keyring().tokens.remove("example-user");

    let run = audit(&world, None, 1);

    assert_eq!(audited(&world), ["gamma"]);
    assert_eq!(run.error, Some(SyncError::Unauthorized));
    assert_eq!((run.checked, run.pending), (1, 0));
}

/// Hace algo mientras se lee el primer repositorio.
struct Meanwhile<'a, F>(&'a World, F);

impl<F: Fn(&World) + Send + Sync> AuditSource for Meanwhile<'_, F> {
    async fn audit(
        &self,
        repo: &Repo,
        known: Option<&AuditFacts>,
        token: &SecretString,
    ) -> Result<AuditReading, FetchError> {
        (self.1)(self.0);
        self.0.github.audit(repo, known, token).await
    }
}

fn audit_while(world: &World, change: impl Fn(&World) + Send + Sync) -> Result<AuditRun, AppError> {
    let source = Meanwhile(world, change);
    let use_case = RunAudit {
        github: &source,
        secrets: &world.secrets,
        data: &world.data,
        config: &world.config,
        clock: &world.clock,
    };
    block_on(use_case.execute(&world.ctx, None, 9, &mut HashSet::new()))
}

#[test]
fn what_is_excluded_hidden_or_disconnected_during_a_batch_is_not_requested() {
    let excluding = |world: &World| {
        let owner = Scope::Owner("example-org".to_owned());
        world.rules().excluded.push(owner);
    };
    let hiding = |world: &World| world.hide("example-org");
    let disconnecting = |world: &World| world.db().accounts.retain(|each| each.id.0 == 1);

    for change in [
        &excluding as &(dyn Fn(&World) + Send + Sync),
        &hiding,
        &disconnecting,
    ] {
        let world = World::synced();

        let run = audit_while(&world, change).unwrap();

        assert_eq!(audited(&world), ["alpha"]);
        assert_eq!((run.checked, run.pending), (1, 0));
    }
}

#[test]
fn what_is_excluded_while_it_is_being_read_is_not_stored() {
    let world = World::synced();

    let run = audit_while(&world, |world| {
        for owner in ["example-user", "example-org"] {
            world.rules().excluded.push(Scope::Owner(owner.to_owned()));
        }
    })
    .unwrap();

    assert_eq!(run.checked, 0);
    assert_eq!(audited(&world), ["alpha"]);
    assert!(world.db().audits.is_empty());
}

#[test]
fn if_the_exclusions_stop_being_readable_the_batch_stops() {
    let world = World::synced();

    let run = audit_while(&world, |world| *world.config.broken.lock().unwrap() = true);

    assert!(run.is_err());
    assert_eq!(audited(&world), ["alpha"]);
    assert!(world.db().audits.is_empty());
}

#[test]
fn the_exported_token_title_follows_the_interface_language() {
    let world = World::synced();
    world.db().accounts[0].expires_at = Some(Timestamp(10_000_000 + 5 * DAY));
    world.config.preferences.lock().unwrap().language = Language::English;
    let files = Written::default();
    let export = ExportCalendar {
        list: GetExpirations {
            data: &world.data,
            config: &world.config,
            clock: &world.clock,
            state: &world.local,
        },
        files: &files,
    };

    block_on(export.execute(&world.ctx, "/tmp/x.ics")).unwrap();

    let text = files.0.lock().unwrap()[0].1.clone();
    assert!(
        text.contains("SUMMARY:GitHub token of example-user"),
        "{text}"
    );
}
