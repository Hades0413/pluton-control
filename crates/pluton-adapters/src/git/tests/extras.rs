//! Personas, plantilla, petición por adelantado, imágenes, crear y mirar sin espacios.

use pluton_domain::git::extra::{ImageKind, ImageSide, ImageSource};

use super::*;

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR\0\0\0\x01\0\0\0\x01";
const OTHER_PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR\0\0\0\x02\0\0\0\x01";
/// 60000 por 60000 en cuatro líneas de bytes.
const BOMB: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR\0\0\xea\x60\0\0\xea\x60";

fn by(world: &World, name: &str, email: &str, file: &str) {
    world.write(file, name);
    world.run(&["add", "--", file]);
    let author = format!("{name} <{email}>");
    world.run(&["commit", "-q", "-m", file, "--author", &author]);
}

#[test]
fn co_authors_are_picked_by_id_and_end_in_the_message() {
    let world = World::seeded();
    by(&world, "Bruno Example", "bruno@example.test", "b");
    by(&world, "Bruno Again", "BRUNO@example.test", "b2");
    by(&world, "robot[bot]", "robot@example.test", "r");
    let help = world.git.commit_help(&world.repo).unwrap();
    // Ni quien usa el equipo, ni repetidos, ni robots; y sin el correo.
    let [person] = &help.people[..] else {
        panic!("{:?}", help.people)
    };
    assert_eq!(person.name, "Bruno Again");

    world.write("c.txt", "c\n");
    world.done(GitAction::StageAll);
    let with = |ids: &[&str]| GitAction::Commit {
        message: "juntos\n\nUn cuerpo.".to_owned(),
        amend: false,
        allow_secrets: false,
        co_authors: paths(ids),
    };
    assert_eq!(world.fails(with(&["0000"])), GitProblem::Changed);
    world.done(with(&[&person.id]));
    assert_eq!(
        world.run(&["log", "-1", "--format=%B"]).trim_end(),
        "juntos\n\nUn cuerpo.\n\nCo-authored-by: Bruno Again <BRUNO@example.test>"
    );
}

#[test]
fn the_template_of_a_repository_cannot_read_files_outside_it() {
    let world = World::seeded();
    let template = || world.git.commit_help(&world.repo).unwrap().template;
    assert_eq!(template(), None);
    world.write("plantilla.txt", "# aviso\nPor qué:\n\n");
    world.run(&["config", "commit.template", "plantilla.txt"]);
    assert_eq!(template().as_deref(), Some("Por qué:"));
    let outside = world.root.join("home/secreto");
    fs::write(&outside, "secreto").unwrap();
    world.run(&["config", "commit.template", outside.to_str().unwrap()]);
    assert_eq!(template(), None);
    // Lo que elige la persona en su propia configuración sí vale.
    world.run(&["config", "--unset", "commit.template"]);
    world.run(&[
        "config",
        "--global",
        "commit.template",
        outside.to_str().unwrap(),
    ]);
    assert_eq!(template().as_deref(), Some("secreto"));
}

#[test]
fn a_pull_request_is_seen_before_it_is_opened() {
    let world = World::seeded();
    let start = world.head();
    world.run(&["switch", "-q", "-c", "feature/uno"]);
    world.commit_file("a.txt", "mine\n", "mine");
    world.commit_file("b.txt", "b\n", "second\n\nbody");
    world.run(&["switch", "-q", "main"]);
    world.commit_file("a.txt", "theirs\n", "theirs");
    world.run(&["switch", "-q", "feature/uno"]);

    let preview = world.git.pull_preview(&world.repo, "main").unwrap();
    assert_eq!((&preview.start, &preview.head), (&start, &world.head()));
    let titles: Vec<_> = preview.commits.iter().map(|c| c.title.as_str()).collect();
    assert_eq!(titles, ["second", "mine"]);
    assert_eq!((preview.merge.own, preview.merge.incoming), (2, 1));
    assert_eq!(preview.merge.conflicts, ["a.txt"]);
    assert_eq!(preview.target, None);

    world.run(&["remote", "add", "origin", "git@github.com:example/app.git"]);
    for name in ["main", "feature/uno"] {
        world.run(&["update-ref", &format!("refs/remotes/origin/{name}"), name]);
    }
    let preview = world.git.pull_preview(&world.repo, "origin/main").unwrap();
    assert_eq!(
        preview.target.map(|target| target.url).as_deref(),
        Some("https://github.com/example/app/compare/main...feature/uno?expand=1")
    );
    world.run(&["checkout", "-q", "--orphan", "sola"]);
    world.run(&["commit", "-q", "-m", "sola"]);
    let failure = world.git.pull_preview(&world.repo, "main").unwrap_err();
    assert_eq!(failure.problem, GitProblem::NotPossible);
}

#[test]
fn both_versions_of_an_image_are_read_without_following_links() {
    let world = World::new();
    world.write("logo.png", PNG);
    world.run(&["add", "-A"]);
    world.run(&["commit", "-q", "-m", "logo"]);
    let first = world.head();
    world.write("logo.png", OTHER_PNG);
    let images = |source: &ImageSource, path: &str| {
        world.git.images(&world.repo, source, path, None).unwrap()
    };
    let bytes = |side: &ImageSide| match side {
        ImageSide::Image(image) if image.kind == ImageKind::Png => image.bytes.clone(),
        side => panic!("{side:?}"),
    };
    let unstaged = ImageSource::Area(Area::Unstaged);
    let pair = images(&unstaged, "logo.png");
    assert_eq!(
        (bytes(&pair.before), bytes(&pair.after)),
        (PNG.to_vec(), OTHER_PNG.to_vec())
    );
    let pair = images(&ImageSource::Commit(first), "logo.png");
    assert_eq!(pair.before, ImageSide::Missing);
    assert_eq!(bytes(&pair.after), PNG);

    fs::write(world.root.join("fuera.png"), PNG).unwrap();
    std::os::unix::fs::symlink(world.root.join("fuera.png"), world.repo.join("l.png")).unwrap();
    assert_eq!(images(&unstaged, "l.png").after, ImageSide::Other);
    world.write("bomb.png", BOMB);
    assert_eq!(images(&unstaged, "bomb.png").after, ImageSide::TooBig);
    let mut big = PNG.to_vec();
    big.resize(6 * 1024 * 1024, 0);
    world.write("big.png", big);
    assert_eq!(images(&unstaged, "big.png").after, ImageSide::TooBig);
    world.run(&["add", "big.png"]);
    assert_eq!(
        images(&ImageSource::Area(Area::Staged), "big.png").after,
        ImageSide::TooBig
    );
}

#[test]
fn a_repository_is_created_only_in_a_free_place() {
    let world = World::seeded();
    let free = AtomicBool::new(false);
    let target = world.root.join("nuevo");
    world.git.init(&target, &free).unwrap();
    assert_eq!(
        world.run_in(&target, &["symbolic-ref", "--short", "HEAD"]),
        "main"
    );
    assert_eq!(world.git.state(&target).unwrap().head, None);
    for taken in [target, world.repo.join("dentro")] {
        let failure = world.git.init(&taken, &free).unwrap_err();
        assert_eq!(failure.problem, GitProblem::NotPossible);
    }
}

#[test]
fn changes_of_spaces_can_be_left_out_and_then_nothing_can_be_staged() {
    let world = World::seeded();
    world.commit_file("f.txt", "a\nb\n", "f");
    let from = world.head();
    world.write("f.txt", "  a\nb\nc\n");
    let diff = |spaces| {
        world
            .git
            .diff(&world.repo, Area::Unstaged, "f.txt", spaces)
            .unwrap()
    };
    assert_eq!((diff(true).file.additions, diff(true).hunks.len()), (2, 1));
    assert_eq!(
        (diff(false).file.additions, diff(false).hunks.len()),
        (1, 0)
    );
    let compare = world.git.compare(&world.repo, &from, None, false).unwrap();
    assert_eq!(compare.files[0].additions, 1);
}

#[test]
fn a_focused_history_leaves_out_the_other_branches() {
    let world = World::seeded();
    world.run(&["switch", "-q", "-c", "otra"]);
    world.commit_file("o.txt", "o\n", "otra");
    world.run(&["switch", "-q", "main"]);
    world.run(&["switch", "-q", "-c", "mia"]);
    world.commit_file("m.txt", "m\n", "mia");
    world.run(&["switch", "-q", "main"]);
    world.commit_file("p.txt", "p\n", "principal");
    world.run(&["switch", "-q", "mia"]);
    let messages = |focused| {
        let history = world.git.history(&world.repo, 10, None, focused).unwrap();
        let mut all: Vec<_> = history
            .commits
            .into_iter()
            .map(|commit| commit.message.trim().to_owned())
            .collect();
        all.sort();
        all
    };
    assert_eq!(messages(true), ["first", "mia", "principal"]);
    assert_eq!(messages(false), ["first", "mia", "otra", "principal"]);
}

/// Un repositorio recibido con su `.git`: una rama que se llama como una opción de `git log`.
#[test]
fn a_hostile_upstream_cannot_make_the_history_write_files() {
    let world = World::seeded();
    let victim = world.root.join("home/victima");
    fs::write(&victim, "intacto").unwrap();
    std::os::unix::fs::symlink(&victim, world.repo.join("out")).unwrap();
    world.run(&["update-ref", "refs/heads/--output=out", "HEAD"]);
    world.run(&["config", "branch.main.remote", "."]);
    for merge in ["--output=out", "refs/heads/--output=out"] {
        world.run(&["config", "branch.main.merge", merge]);
        for path in [None, Some("a.txt")] {
            let history = world.git.history(&world.repo, 10, path, true).unwrap();
            assert_eq!(history.commits.len(), 1, "{merge}");
        }
        assert_eq!(fs::read_to_string(&victim).unwrap(), "intacto", "{merge}");
    }
}

#[test]
fn without_spaces_each_file_keeps_its_own_changes() {
    let world = World::seeded();
    let odd = "con \"comillas\"\ty ñ.txt";
    for file in ["app.txt", "config/.env", odd, "z.txt"] {
        world.write(file, "uno\ndos\n");
    }
    world.run(&["add", "-A"]);
    world.run(&["commit", "-q", "-m", "base"]);
    let from = world.head();
    world.write("app.txt", "  uno\ndos\n");
    world.write("config/.env", "uno\nNOTA=perro-verde\n");
    world.write(odd, "uno\nraro\n");
    world.write("z.txt", "uno\nfinal\n");
    let compare = world.git.compare(&world.repo, &from, None, false).unwrap();
    let of = |name: &str| {
        compare
            .files
            .iter()
            .find(|f| f.path.contains(name))
            .unwrap()
    };
    assert_eq!(of("app").diff, Diff::Withheld(NoDiff::OnlySpaces));
    assert_eq!(of(".env").diff, Diff::Withheld(NoDiff::SecretsFile));
    for (name, text) in [("comillas", "raro"), ("z.txt", "final")] {
        assert_eq!((of(name).additions, of(name).deletions), (1, 1));
        let Diff::Lines { hunks, .. } = &of(name).diff else {
            panic!("{name}")
        };
        assert!(
            hunks[0].lines.iter().any(|line| line.text == text),
            "{name}"
        );
    }
}

#[test]
fn the_template_of_a_repository_cannot_show_its_credentials() {
    let world = World::seeded();
    let template = || world.git.commit_help(&world.repo).unwrap().template;
    world.run(&["config", "remote.x.url", "https://u:clave@example.test/a"]);
    world.run(&["config", "commit.template", ".git/config"]);
    assert_eq!(template(), None);
    world.write(
        "t.txt",
        "Por qué:\nhttps://u:clave-secreta@example.test/a\n",
    );
    world.run(&["config", "commit.template", "t.txt"]);
    assert_eq!(template(), None);
    world.write("t.txt", "Por qué:\n\nReviewed-by: Ada <ada@example.test>\n");
    assert!(template().unwrap().starts_with("Por qué:"));
}

#[test]
fn an_image_that_cannot_be_read_is_not_said_to_be_missing() {
    let world = World::new();
    world.write("logo.png", PNG);
    world.run(&["add", "-A"]);
    world.run(&["commit", "-q", "-m", "logo"]);
    let blob = world.run(&["rev-parse", "HEAD:logo.png"]);
    let blob = blob.trim();
    fs::remove_file(
        world
            .repo
            .join(format!(".git/objects/{}/{}", &blob[..2], &blob[2..])),
    )
    .unwrap();
    let source = ImageSource::Commit(world.head());
    let failure = world
        .git
        .images(&world.repo, &source, "logo.png", None)
        .unwrap_err();
    assert_eq!(failure.problem, GitProblem::Failed);
}

#[test]
fn a_tag_named_like_the_branch_does_not_hide_its_page() {
    let world = World::seeded();
    world.run(&["switch", "-q", "-c", "uno"]);
    world.commit_file("b.txt", "b\n", "b");
    world.run(&["tag", "uno"]);
    world.run(&["remote", "add", "origin", "git@github.com:example/app.git"]);
    for name in ["main", "uno"] {
        let from = format!("refs/heads/{name}");
        world.run(&["update-ref", &format!("refs/remotes/origin/{name}"), &from]);
    }
    let preview = world.git.pull_preview(&world.repo, "main").unwrap();
    assert_eq!(
        preview.target.map(|target| target.url).as_deref(),
        Some("https://github.com/example/app/compare/main...uno?expand=1")
    );
}

/// El PR se fusiona con la base de GitHub: comparar con la copia local escondería commits.
#[test]
fn a_pull_request_is_compared_with_the_base_that_is_on_github() {
    let world = World::seeded();
    world.run(&["remote", "add", "github", "git@github.com:example/app.git"]);
    world.run(&["update-ref", "refs/remotes/github/main", "main"]);
    world.commit_file("x.txt", "x\n", "sin subir");
    world.run(&["switch", "-q", "-c", "uno"]);
    world.commit_file("b.txt", "b\n", "b");
    world.run(&["update-ref", "refs/remotes/github/uno", "uno"]);

    let preview = world.git.pull_preview(&world.repo, "main").unwrap();
    let titles: Vec<_> = preview.commits.iter().map(|c| c.title.as_str()).collect();
    assert_eq!(titles, ["b", "sin subir"]);
    assert!(
        preview
            .target
            .is_some_and(|target| target.in_sync && target.base == "main")
    );

    world.commit_file("c.txt", "c\n", "c");
    let preview = world.git.pull_preview(&world.repo, "main").unwrap();
    assert!(preview.target.is_some_and(|target| !target.in_sync));
}
