//! Mirar cada pocos segundos: lo que no cambia no se vuelve a preguntar, y lo que cambia se ve a la primera.

use std::fs;

use pluton_application::ports::GitWorkspace;

use super::{World, script};

fn merged(world: &World, name: &str) -> bool {
    let state = world.state();
    let found = state.branches.iter().find(|branch| branch.name == name);
    found.unwrap().merged
}

#[test]
fn what_depends_on_the_history_follows_every_move() {
    let world = World::seeded();
    world.run(&["branch", "old"]);
    world.run(&["switch", "-qc", "side"]);
    world.commit_file("b.txt", "two\n", "second");
    world.run(&["switch", "-q", "main"]);
    // Dos veces cada una: la segunda sale de lo recordado.
    for _ in 0..2 {
        assert!(merged(&world, "old"));
        assert!(!merged(&world, "side"));
        assert_eq!(world.state().last_message.as_deref(), Some("first"));
    }

    world.run(&["merge", "-q", "--ff-only", "side"]);
    assert!(merged(&world, "side"));
    assert_eq!(world.state().last_message.as_deref(), Some("second"));

    // Volver a donde se estaba también cuenta.
    world.run(&["update-ref", "refs/heads/main", "main~1"]);
    assert!(!merged(&world, "side"));
    assert_eq!(world.state().last_message.as_deref(), Some("first"));

    // En un commit suelto, con las mismas ramas.
    world.run(&["checkout", "-q", "side~0"]);
    assert_eq!(world.state().last_message.as_deref(), Some("second"));
    assert!(merged(&world, "main"));
}

#[test]
fn a_push_done_elsewhere_is_seen() {
    let world = World::seeded();
    for _ in 0..2 {
        assert!(!world.state().last_pushed);
    }
    world.run(&["update-ref", "refs/remotes/origin/main", "HEAD"]);
    for _ in 0..2 {
        assert!(world.state().last_pushed);
    }
    world.commit_file("a.txt", "two\n", "second");
    assert!(!world.state().last_pushed);
}

#[test]
fn a_quiet_repository_costs_fewer_processes() {
    let world = World::seeded();
    let real = world.run(&["--exec-path"]);
    let log = world.root.join("calls");
    script(
        &world.root.join("bin/git"),
        &format!(
            "echo \"$*\" >> '{}'\nexec '{real}/git' \"$@\"",
            log.display()
        ),
    );
    let calls = || {
        fs::remove_file(&log).ok();
        world.state();
        fs::read_to_string(&log).unwrap()
    };
    // La versión se pregunta una vez en la vida de la aplicación.
    world.git.version();
    let first = calls();
    let second = calls();
    assert!(first.contains("--merged="), "{first}");
    assert!(!second.contains("--merged="), "{second}");
    assert!(!second.contains("--contains="), "{second}");
    // La distancia al remoto, que también recorre la historia.
    assert!(first.contains("upstream:track"), "{first}");
    assert!(!second.contains("upstream:track"), "{second}");
    assert_eq!(first.lines().count() - second.lines().count(), 4);
}
