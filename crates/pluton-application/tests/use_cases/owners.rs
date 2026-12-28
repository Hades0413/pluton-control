//! Propietarios ocultos: no se ven ni se sincronizan, pero no se pierde nada.

use pluton_application::GetDataStatus;
use pluton_domain::id::AccountId;
use pluton_domain::inbox::InboxItem;
use pluton_domain::preferences::HiddenOwners;
use pluton_domain::status::IconColor;
use pluton_domain::sync::Resource;

use crate::fakes::{World, block_on, critical, leaked, lock};

#[test]
fn a_hidden_owner_leaves_views_counts_icon_and_sync_but_keeps_everything() {
    let world = World::synced();
    world.remote().alerts = vec![critical(10, 1), leaked(20, 2)];
    world.sync().unwrap();
    world.hide("Example-Org");
    world.remote().calls.clear();
    world.advance(3600);

    world.sync().unwrap();
    let today = world.today(&world.ctx).unwrap();
    let status = block_on(
        GetDataStatus {
            data: &world.data,
            config: &world.config,
        }
        .execute(&world.ctx, &Resource::ALL),
    )
    .unwrap();

    assert!(
        world
            .remote()
            .calls
            .iter()
            .all(|call| !call.contains("beta") && !call.contains("example-org"))
    );
    assert!(
        world
            .remote()
            .calls
            .iter()
            .any(|call| call.contains("alpha"))
    );
    assert_eq!(today.items.len(), 1);
    assert!(matches!(
        today.items[..],
        [InboxItem::DependencyAlert { .. }]
    ));
    assert!(
        today
            .sources
            .iter()
            .all(|source| source.account_id == AccountId(1))
    );
    assert_ne!(today.icon, IconColor::Green);
    assert_eq!(status.hidden_owners, 1);
    assert_eq!(status.accounts.len(), 1);
    // Cuenta, token y caché siguen.
    assert_eq!(world.db().accounts.len(), 2);
    assert!(world.keyring().tokens.contains_key("example-org"));
    assert!(world.db().repos.iter().any(|repo| repo.name == "beta"));
    assert!(world.db().alerts.iter().any(|alert| alert.number == 2));

    lock(&world.config.preferences).hidden_owners = HiddenOwners::default();
    assert_eq!(world.today(&world.ctx).unwrap().items.len(), 2);
}
