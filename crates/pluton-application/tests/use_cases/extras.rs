//! La foto diaria de «Tendencias» y la puerta de «Mi PC».

use std::future::ready;
use std::sync::Mutex;

use pluton_application::ports::{DataError, SystemProbe, TrendStore};
use pluton_application::{AppError, Context, ReadPc, Trends};
use pluton_domain::labels::Scope;
use pluton_domain::pc::PcStatus;
use pluton_domain::trend::{Snapshot, record};

use crate::fakes::{World, block_on, lock};

#[derive(Default)]
struct FakeTrends(Mutex<Vec<Snapshot>>);

impl TrendStore for FakeTrends {
    fn trends(
        &self,
        _ctx: &Context,
    ) -> impl Future<Output = Result<Vec<Snapshot>, DataError>> + Send {
        ready(Ok(lock(&self.0).clone()))
    }

    fn record_trend(
        &self,
        _ctx: &Context,
        taken: Snapshot,
    ) -> impl Future<Output = Result<(), DataError>> + Send {
        record(&mut lock(&self.0), taken);
        ready(Ok(()))
    }
}

fn take(world: &World, store: &FakeTrends) -> Result<(), AppError> {
    let trends = Trends {
        data: &world.data,
        config: &world.config,
        clock: &world.clock,
        store,
    };
    block_on(trends.record(&world.ctx, 0))
}

fn days(store: &FakeTrends) -> Vec<Snapshot> {
    lock(&store.0).clone()
}

fn repos_counted(taken: &Snapshot) -> Option<u32> {
    taken.alerts.map(|found| found.total)
}

#[test]
fn the_snapshot_leaves_out_what_is_excluded_or_hidden_and_marks_the_change() {
    let world = World::synced();
    let store = FakeTrends::default();
    assert!(take(&world, &store).is_ok());
    let first = days(&store);
    assert_eq!(first.len(), 1);
    assert_eq!(repos_counted(&first[0]), Some(2));

    world.rules().excluded.push(Scope::Repo {
        owner: "example-org".to_owned(),
        name: "beta".to_owned(),
    });
    assert!(take(&world, &store).is_ok());
    let excluded = days(&store);
    assert_eq!(repos_counted(&excluded[0]), Some(1));
    assert_ne!(excluded[0].scope, first[0].scope);

    world.rules().excluded.clear();
    world.hide("example-user");
    assert!(take(&world, &store).is_ok());
    let hidden = days(&store);
    assert_eq!(repos_counted(&hidden[0]), Some(1));
    assert_ne!(hidden[0].scope, first[0].scope);
    assert_ne!(hidden[0].scope, excluded[0].scope);
}

#[test]
fn each_local_day_keeps_its_own_snapshot() {
    let world = World::synced();
    let store = FakeTrends::default();
    assert!(take(&world, &store).is_ok());
    world.advance(24 * 60 * 60);
    assert!(world.sync().is_ok());
    assert!(take(&world, &store).is_ok());

    let taken = days(&store);

    assert_eq!(taken.len(), 2);
    assert_eq!(taken[1].day, taken[0].day + 1);
}

#[test]
fn a_day_left_empty_by_an_exclusion_drops_what_still_counted_it() {
    let world = World::synced();
    let store = FakeTrends::default();
    assert!(take(&world, &store).is_ok());
    for owner in ["example-user", "example-org"] {
        world.rules().excluded.push(Scope::Owner(owner.to_owned()));
    }

    assert!(take(&world, &store).is_ok());

    assert_eq!(days(&store), []);
}

#[test]
fn with_unreadable_exclusions_nothing_is_written_down() {
    let world = World::synced();
    let store = FakeTrends::default();
    *lock(&world.config.broken) = true;

    assert!(take(&world, &store).is_err());
    assert_eq!(days(&store), []);
}

#[derive(Default)]
struct FakeProbe(Mutex<u32>);

impl SystemProbe for FakeProbe {
    fn read(&self) -> impl Future<Output = PcStatus> + Send {
        *lock(&self.0) += 1;
        ready(PcStatus::default())
    }
}

#[test]
fn the_computer_is_only_read_when_turned_on() {
    let world = World::new();
    let probe = FakeProbe::default();
    let read = || {
        let use_case = ReadPc {
            config: &world.config,
            probe: &probe,
        };
        block_on(use_case.execute(&world.ctx))
    };

    assert!(matches!(read(), Ok(None)));
    assert_eq!(*lock(&probe.0), 0);

    lock(&world.config.preferences).my_pc = true;

    assert!(matches!(read(), Ok(Some(_))));
    assert_eq!(*lock(&probe.0), 1);
}
