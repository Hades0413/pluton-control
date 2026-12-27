//! La bandeja sale de la caché.

use pluton_application::Context;
use pluton_domain::id::AccountId;
use pluton_domain::inbox::InboxItem;
use pluton_domain::status::IconColor;

use crate::fakes::{World, critical, leaked};

#[test]
fn reads_only_the_cache_and_filters_by_account() {
    let world = World::synced();
    world.remote().alerts = vec![critical(10, 1), leaked(20, 2)];
    world.sync().unwrap();
    world.remote().calls.clear();
    let uses = world.keyring().uses;

    let all = world.today(&world.ctx).unwrap();
    let one = world
        .today(&Context::local().for_account(AccountId(1)))
        .unwrap();

    assert!(matches!(all.items[0], InboxItem::LeakedSecret { .. }));
    assert_eq!(all.items.len(), 2);
    assert_eq!(all.icon, IconColor::Red);
    assert!(matches!(one.items[..], [InboxItem::DependencyAlert { .. }]));
    assert_eq!(world.remote().calls.len(), 0);
    assert_eq!(world.keyring().uses, uses);
}

#[test]
fn stale_data_turns_the_icon_yellow() {
    let world = World::synced();
    world.advance(3_601);

    assert_eq!(world.today(&world.ctx).unwrap().icon, IconColor::Yellow);
}
