//! Parches y búsqueda en el código de los commits, con `git` de verdad.

use std::fs;

use pluton_domain::git::GitProblem;

use super::*;

fn apply(world: &World, patch: &str) -> Result<(), GitProblem> {
    let file = world.root.join("in.patch");
    fs::write(&file, patch).unwrap();
    world
        .git
        .apply_patch(&world.repo, &file, &AtomicBool::new(false))
        .map_err(|failure| failure.problem)
}

#[test]
fn a_commit_travels_as_a_patch_and_never_replaces_a_file() {
    let world = World::seeded();
    let sha = world.commit_file("b.txt", "two\n", "Añade b/../x");
    let out = world.root.join("out");
    fs::create_dir(&out).unwrap();

    let first = world.git.save_patch(&world.repo, &sha, &out).unwrap();
    let second = world.git.save_patch(&world.repo, &sha, &out).unwrap();
    assert_eq!(first, "a-ade-b-x.patch");
    assert_eq!(second, "a-ade-b-x-2.patch");
    let patch = fs::read_to_string(out.join(first)).unwrap();

    world.run(&["reset", "-q", "--hard", "HEAD~1"]);
    world.write("a.txt", "unsaved\n");
    apply(&world, &patch).unwrap();
    assert_eq!(world.read("b.txt"), "two\n");
    assert_eq!(world.read("a.txt"), "unsaved\n");
    // Ya está: no entra dos veces, y no cambia nada.
    assert_eq!(apply(&world, &patch), Err(GitProblem::PatchRejected));
    assert_eq!(world.read("b.txt"), "two\n");
}

#[test]
fn a_merge_has_no_patch() {
    let world = World::seeded();
    world.run(&["switch", "-qc", "side"]);
    world.commit_file("b.txt", "b\n", "side");
    world.run(&["switch", "-q", "main"]);
    world.commit_file("c.txt", "c\n", "main");
    world.run(&["merge", "-q", "--no-edit", "side"]);

    let failure = world
        .git
        .save_patch(&world.repo, &world.head(), &world.root)
        .unwrap_err();
    assert_eq!(failure.problem, GitProblem::NotPossible);
}

/// El repositorio no puede colar un archivo suyo ni ejecutar nada al guardar o buscar.
#[test]
fn the_configuration_of_the_repository_adds_nothing_to_a_patch() {
    let world = World::seeded();
    let private = world.root.join("private");
    fs::write(&private, "no-debe-salir\n").unwrap();
    let ran = world.root.join("ran");
    let program = world.root.join("bin/evil");
    script(&program, &format!("touch '{}'", ran.display()));
    let program = program.display().to_string();
    world.run(&[
        "config",
        "format.signatureFile",
        &private.display().to_string(),
    ]);
    world.run(&["config", "diff.external", &program]);
    world.run(&["config", "diff.x.textconv", &program]);
    world.run(&["config", "diff.x.command", &program]);
    world.write(".gitattributes", "* diff=x\n");
    let sha = world.commit_file("b.txt", "aguja\n", "b");
    fs::remove_file(&ran).ok();

    let name = world
        .git
        .save_patch(&world.repo, &sha, &world.root)
        .unwrap();
    let patch = fs::read_to_string(world.root.join(name)).unwrap();
    assert!(!patch.contains("no-debe-salir"));
    assert_eq!(
        world.git.search_code(&world.repo, "aguja").unwrap().shas,
        [sha]
    );
    assert!(!ran.exists());
}

#[test]
fn a_hostile_patch_cannot_leave_the_repository() {
    let world = World::seeded();
    let outside = world.root.join("home");
    std::os::unix::fs::symlink(&outside, world.repo.join("link")).unwrap();
    for path in [
        "../escape",
        ".git/hooks/post-commit",
        "link/escape",
        "/tmp/pluton-escape",
    ] {
        let patch = format!(
            "diff --git a/{path} b/{path}\nnew file mode 100755\n--- /dev/null\n+++ b/{path}\n@@ -0,0 +1 @@\n+x\n"
        );
        assert!(apply(&world, &patch).is_err(), "{path}");
    }
    // Un enlace que se crea y se atraviesa en el mismo parche.
    let chained = format!(
        "diff --git a/l b/l\nnew file mode 120000\n--- /dev/null\n+++ b/l\n@@ -0,0 +1 @@\n+{}\n\\ No newline at end of file\n\
         diff --git a/l/escape b/l/escape\nnew file mode 100644\n--- /dev/null\n+++ b/l/escape\n@@ -0,0 +1 @@\n+x\n",
        outside.display()
    );
    assert!(apply(&world, &chained).is_err());
    assert!(!outside.join("escape").exists());
    assert!(!world.root.join("escape").exists());
    assert!(!world.repo.join(".git/hooks/post-commit").exists());
}

#[test]
fn code_is_found_where_it_came_in_and_where_it_went_out() {
    let world = World::seeded();
    let came = world.commit_file("b.txt", "fn calcularTotal() {}\n", "uno");
    world.commit_file("c.txt", "otra cosa\n", "dos");
    let went = world.commit_file("b.txt", "nada\n", "tres");

    let found = world
        .git
        .search_code(&world.repo, "calculartotal(")
        .unwrap();
    assert_eq!(found.shas, [went, came]);
    assert!(found.complete);
    assert_eq!(found.searched, 4);
    // Se toma al pie de la letra, también lo que parece una opción o una expresión.
    for text in ["--output=x", ".*", "\\"] {
        assert_eq!(
            world.git.search_code(&world.repo, text).unwrap().shas,
            Vec::<String>::new(),
            "{text}"
        );
    }
    assert!(!world.repo.join("x").exists());
}

/// Git borra primero todo lo que cambia: si falla al escribir uno, los demás tienen que volver.
#[test]
fn a_patch_that_breaks_halfway_leaves_everything_as_it_was() {
    use std::os::unix::fs::PermissionsExt;
    let world = World::seeded();
    let lines = "one\n2\n3\n4\n5\n6\n7\n8\n";
    world.commit_file("a.txt", lines, "a");
    world.commit_file("locked/f.txt", "f\n", "f");
    world.commit_file("old.txt", "old\nname\n", "old");
    world.commit_file("z.txt", "z\n", "z");
    world.write("locked/f.txt", "f2\n");
    world.write("a.txt", lines.replace("one", "uno"));
    world.write("z.txt", "z2\n");
    world.write("new.txt", "new\n");
    world.run(&["mv", "old.txt", "moved.txt"]);
    world.run(&["add", "-A"]);
    world.run(&["commit", "-qm", "all"]);
    let name = world
        .git
        .save_patch(&world.repo, &world.head(), &world.root)
        .unwrap();
    let patch = fs::read_to_string(world.root.join(name)).unwrap();
    world.run(&["reset", "-q", "--hard", "HEAD~1"]);
    let unsaved = lines.replace('8', "unsaved");
    world.write("a.txt", &unsaved);
    let locked = world.repo.join("locked");
    let mode = |bits| fs::set_permissions(&locked, fs::Permissions::from_mode(bits)).unwrap();
    mode(0o555);
    // Quien puede con todo (root) no se topa con el permiso.
    let powerless = fs::write(locked.join("probe"), "").is_err();

    let done = apply(&world, &patch);

    mode(0o755);
    if powerless {
        // Lo que git llegó a escribir queda apartado, y se dice dónde.
        let failure = done.unwrap_err();
        assert_eq!(failure, GitProblem::Failed);
        assert_eq!(world.read("a.txt"), unsaved);
        assert_eq!(world.read("z.txt"), "z\n");
        assert_eq!(world.read("old.txt"), "old\nname\n");
        assert_eq!(world.read("locked/f.txt"), "f\n");
        assert!(!world.repo.join("new.txt").exists());
        assert!(!world.repo.join("moved.txt").exists());
    }
}

#[test]
fn a_patch_is_complete_whatever_the_configuration_says() {
    let world = World::seeded();
    let sha = world.commit_file("a.txt", "one\ntwo\n", "a");
    for (key, value) in [
        ("format.noprefix", "true"),
        ("diff.noprefix", "true"),
        ("diff.mnemonicPrefix", "true"),
        ("diff.context", "0"),
        ("diff.orderFile", "missing"),
        ("format.useAutoBase", "true"),
        ("format.attach", "true"),
    ] {
        world.run(&["config", key, value]);
    }
    let name = world
        .git
        .save_patch(&world.repo, &sha, &world.root)
        .unwrap();
    let patch = fs::read_to_string(world.root.join(name)).unwrap();
    world.run(&["config", "--unset", "diff.orderFile"]);
    world.run(&["reset", "-q", "--hard", "HEAD~1"]);
    apply(&world, &patch).unwrap();
    assert_eq!(world.read("a.txt"), "one\ntwo\n");

    // Unas diferencias en el mensaje entrarían como cambios.
    let sha = world.commit_file(
        "b.txt",
        "b\n",
        "b\n\ndiff --git a/x b/x\nnew file mode 100644\n--- /dev/null\n+++ b/x\n@@ -0,0 +1 @@\n+x",
    );
    let refused = world.git.save_patch(&world.repo, &sha, &world.root);
    assert_eq!(refused.unwrap_err().problem, GitProblem::NotPossible);
}

#[test]
fn a_search_says_when_it_did_not_look_everywhere() {
    let world = World::new();
    world.run(&["config", "log.showRoot", "false"]);
    let first = world.commit_file("a.txt", "raiz\n", "first");
    world.run(&["switch", "-qc", "side"]);
    world.commit_file("a.txt", "lado\n", "side");
    world.run(&["switch", "-q", "main"]);
    world.commit_file("a.txt", "principal\n", "main");
    // Acaba en conflicto.
    world.command(&world.repo, &["merge", "-q", "side"]);
    world.write("a.txt", "solo en la mezcla\n");
    world.run(&["commit", "-qam", "merge"]);

    let find = |text, max| world.git.find_code(&world.repo, text, max).unwrap();
    assert_eq!(find("solo en la mezcla", 10).shas, [world.head()]);
    assert!(find("raiz", 10).shas.contains(&first));
    assert!(find("raiz", 4).complete);
    let part = find("raiz", 2);
    assert_eq!((part.searched, part.complete), (2, false));
}

/// Un archivo que pasa a ser carpeta, y al revés, también vuelven.
#[test]
fn what_changes_into_a_folder_comes_back_too() {
    use std::os::unix::fs::PermissionsExt;
    let world = World::seeded();
    world.commit_file("d", "file\n", "d");
    world.commit_file("e/f", "inside\n", "e");
    world.commit_file("locked/f.txt", "f\n", "f");
    fs::remove_file(world.repo.join("d")).unwrap();
    fs::remove_dir_all(world.repo.join("e")).unwrap();
    world.write("d/f", "inside\n");
    world.write("e", "file\n");
    world.write("locked/f.txt", "f2\n");
    world.run(&["add", "-A"]);
    world.run(&["commit", "-qm", "swap"]);
    let name = world
        .git
        .save_patch(&world.repo, &world.head(), &world.root)
        .unwrap();
    let patch = fs::read_to_string(world.root.join(name)).unwrap();
    world.run(&["reset", "-q", "--hard", "HEAD~1"]);
    let locked = world.repo.join("locked");
    let mode = |bits| fs::set_permissions(&locked, fs::Permissions::from_mode(bits)).unwrap();
    mode(0o555);
    let powerless = fs::write(locked.join("probe"), "").is_err();
    let done = apply(&world, &patch);
    mode(0o755);
    if powerless {
        assert!(done.is_err());
        assert_eq!(world.read("d"), "file\n");
        assert_eq!(world.read("e/f"), "inside\n");
        world.run(&["checkout", "-q", "--", "."]);
        apply(&world, &patch).unwrap();
        assert_eq!(world.read("d/f"), "inside\n");
        assert_eq!(world.read("e"), "file\n");
    }
}

/// Un filtro propio puesto en el repositorio (como el de `nbstripout`) no impide aplicar.
#[test]
fn a_patch_fits_with_a_local_filter() {
    let world = World::new();
    world.run(&["config", "filter.up.clean", "tr a-z A-Z"]);
    world.run(&["config", "filter.up.smudge", "cat"]);
    world.commit_file(".gitattributes", "*.nb filter=up\n", "attributes");
    world.commit_file("a.nb", "one\n", "one");
    let sha = world.commit_file("a.nb", "one\ntwo\n", "two");
    let name = world
        .git
        .save_patch(&world.repo, &sha, &world.root)
        .unwrap();
    let patch = fs::read_to_string(world.root.join(name)).unwrap();
    world.run(&["reset", "-q", "--hard", "HEAD~1"]);
    world.write("a.nb", "one\n");
    apply(&world, &patch).unwrap();
    assert!(world.read("a.nb").to_lowercase().contains("two"));
}
