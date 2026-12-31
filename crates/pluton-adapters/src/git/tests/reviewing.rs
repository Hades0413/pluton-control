//! La revisión de seguridad. Las credenciales se construyen: el repositorio no lleva cadenas con esa forma.

use pluton_domain::git::review::{Finding, FindingKind, Review, ReviewScope};
use pluton_domain::mask;

use super::*;

fn token(prefix: &str) -> String {
    format!("{prefix}{}", "a1B2".repeat(8))
}

fn key_header() -> String {
    format!("-----BEGIN {}-----", "PRIVATE KEY")
}

fn review(world: &World, scope: ReviewScope) -> Review {
    world.git.review(&world.repo, scope).unwrap()
}

/// Clase, ruta, línea y si solo está en el historial.
fn found(review: &Review) -> Vec<(FindingKind, &str, Option<u32>, bool)> {
    review
        .findings
        .iter()
        .map(|f| (f.kind, f.path.as_str(), f.line, f.only_history))
        .collect()
}

fn paths_of(review: &Review, kind: FindingKind) -> Vec<&str> {
    let of_kind = review.findings.iter().filter(|f| f.kind == kind);
    of_kind.map(|f| f.path.as_str()).collect()
}

fn unpushable(world: &World, repo: &Path) -> Vec<String> {
    let head = world.run_in(repo, &["rev-parse", "HEAD"]);
    let idle = AtomicBool::new(false);
    world.git.unpushable(repo, &head, "origin", &idle).unwrap()
}

/// Lo que responde una subida parada.
fn stopped(world: &World, action: &GitAction) -> String {
    let failure = world.act(action).unwrap_err();
    assert_eq!(failure.problem, GitProblem::Secrets);
    failure.output.unwrap()
}

fn push(allow_secrets: bool) -> GitAction {
    GitAction::Push {
        replace: false,
        any_key: false,
        allow_secrets,
    }
}

const SECRET: FindingKind = FindingKind::Secret;
const SENSITIVE: FindingKind = FindingKind::SensitiveFile;

#[test]
fn a_key_added_and_then_deleted_is_still_reported_and_stops_the_push() {
    let world = World::seeded();
    let (bare, _) = world.with_remote();
    let pushed = world.run_in(&bare, &["rev-parse", "main"]);
    let key = token("ghp_");
    let added = world.commit_file("src/a.ts", &format!("ok\nconst t = \"{key}\";\n"), "add");
    world.commit_file("src/a.ts", "ok\n", "remove");

    let review = review(&world, ReviewScope::Outgoing);

    assert_eq!(review.commits, 2);
    assert!(review.complete);
    assert_eq!(found(&review), [(SECRET, "src/a.ts", Some(2), true)]);
    assert_eq!(review.findings[0].commit.as_deref(), Some(added.as_str()));
    assert!(!format!("{review:?}").contains(&key));

    let failure = world.act(&push(false)).unwrap_err();
    assert_eq!(failure.problem, GitProblem::Secrets);
    assert_eq!(failure.output.as_deref(), Some("src/a.ts"));
    // Antes de tocar el remoto.
    assert_eq!(world.run_in(&bare, &["rev-parse", "main"]), pushed);
    world.done(push(true));
    assert_eq!(world.run_in(&bare, &["rev-parse", "main"]), world.head());
}

#[test]
fn what_is_already_on_a_remote_is_not_reported_nor_stops_anything() {
    let world = World::seeded();
    world.commit_file("old.txt", &format!("{}\n", token("glpat-")), "old");
    world.commit_file(".env", "A=1\n", "env");
    let (bare, _) = world.with_remote();

    let nothing = review(&world, ReviewScope::Outgoing);
    assert_eq!((nothing.commits, nothing.findings.len()), (0, 0));
    world.done(push(false));

    world.commit_file("new.txt", "clean\n", "clean");
    assert_eq!(found(&review(&world, ReviewScope::Outgoing)), []);
    world.done(push(false));
    assert_eq!(world.run_in(&bare, &["rev-parse", "main"]), world.head());
    // Con todo el repositorio sí salen: están en la carpeta.
    let all = review(&world, ReviewScope::All);
    assert_eq!(
        found(&all),
        [
            (SECRET, "old.txt", Some(1), false),
            (SENSITIVE, ".env", None, false)
        ]
    );
    assert!(all.findings.iter().all(|f| f.commit.is_none()));
}

#[test]
fn without_remotes_the_whole_history_is_outgoing_and_hostile_names_are_read_back() {
    let world = World::new();
    let key = token("AKIA");
    let names = [
        "with space.txt",
        "quo\"te.txt",
        "new\nline.txt",
        "ñandú.txt",
        "-option",
        "+++ b",
    ];
    for name in names {
        world.commit_file(name, &format!("x\n{key}\n"), "add");
    }
    // Un nombre con forma de credencial va tapado.
    world.commit_file(
        &format!("k/{}", token("ghp_")),
        &format!("{key}\n"),
        "named",
    );
    world.commit_file("big.bin", &format!("\0\u{1}\n{}\n", key_header()), "binary");

    let review = review(&world, ReviewScope::Outgoing);

    assert_eq!(review.commits, 8);
    let mut paths = paths_of(&review, SECRET);
    paths.sort_unstable();
    let masked = format!("k/{}", mask::MASK);
    let mut expected: Vec<String> = names.iter().map(|name| mask::path(name)).collect();
    expected.extend([masked, "big.bin".to_owned()]);
    expected.sort_unstable();
    assert_eq!(paths, expected);
    let shown = format!("{review:?}");
    assert!(
        !shown.contains(&key) && !shown.contains(&token("ghp_")),
        "{shown}"
    );
}

#[test]
fn a_merge_only_answers_for_what_no_parent_had() {
    let world = World::seeded();
    world.commit_file("shared.txt", "base\n", "base");
    world.run(&["switch", "-q", "-c", "other"]);
    let theirs = token("npm_");
    world.commit_file("shared.txt", &format!("{theirs}\n"), "theirs");
    world.run(&["switch", "-q", "main"]);
    world.commit_file("shared.txt", "mine\n", "mine");
    // Lo de la otra rama ya está subido.
    let bare = world.root.join("remote.git");
    let bare = bare.to_str().unwrap();
    world.run_in(&world.root, &["init", "-q", "--bare", bare]);
    world.run(&["remote", "add", "origin", bare]);
    world.run(&["push", "-q", "origin", "other", "main"]);
    let resolved = token("AIza");
    world.command(&world.repo, &["merge", "-q", "other"]);
    world.write("shared.txt", format!("mine\n{theirs}\n{resolved}\n"));
    world.run(&["commit", "-q", "-a", "-m", "merge"]);

    let review = review(&world, ReviewScope::Outgoing);

    assert_eq!(review.commits, 1);
    assert_eq!(found(&review), [(SECRET, "shared.txt", Some(3), false)]);
}

#[test]
fn everything_tracked_is_searched_in_both_encodings_with_every_mark() {
    let world = World::seeded();
    let mut expected = Vec::new();
    for (index, prefix) in mask::PREFIXES.iter().enumerate() {
        let line = format!("x = {}\n", token(prefix));
        assert!(mask::known_credential(&line), "{prefix}");
        let wide = |big: bool| -> Vec<u8> {
            line.encode_utf16()
                .flat_map(|unit| {
                    if big {
                        unit.to_be_bytes()
                    } else {
                        unit.to_le_bytes()
                    }
                })
                .collect()
        };
        for (kind, bytes) in [
            ("u8", line.clone().into_bytes()),
            ("le", wide(false)),
            ("be", wide(true)),
        ] {
            let path = format!("{kind}/{index:02}.txt");
            world.write(&path, bytes);
            expected.push(path);
        }
    }
    world.write("pem.txt", format!("a\n{}\n", key_header()));
    expected.push("pem.txt".to_owned());
    world.write("untracked.txt", token("ghp_"));
    world.run(&["add", "--", "u8", "le", "be", "pem.txt"]);

    let review = review(&world, ReviewScope::All);

    let mut paths = paths_of(&review, SECRET);
    paths.sort_unstable();
    expected.sort_unstable();
    assert!(review.complete);
    assert_eq!(review.more, 0);
    assert_eq!(paths, expected);
}

#[test]
fn a_key_both_in_history_and_in_the_folder_is_one_finding() {
    let world = World::new();
    let key = token("ghp_");
    let added = world.commit_file("a.txt", &format!("{key}\n"), "add");
    world.commit_file("a.txt", &format!("x\ny\n{key}\n"), "moved");
    world.commit_file(".env.production", "A=1\n", "env");
    world.commit_file(
        ".env.example",
        &format!("A=\nB={}\n", token("sk-")),
        "example",
    );

    let review = review(&world, ReviewScope::All);

    // La plantilla no es un archivo sensible, pero su contenido se mira.
    assert_eq!(paths_of(&review, SENSITIVE), [".env.production"]);
    let secrets: Vec<&Finding> = review
        .findings
        .iter()
        .filter(|f| f.kind == SECRET)
        .collect();
    assert_eq!(secrets.len(), 2);
    assert_eq!(secrets[0].path, ".env.example");
    assert_eq!(
        (secrets[1].path.as_str(), secrets[1].line),
        ("a.txt", Some(3))
    );
    assert_eq!(secrets[1].commit.as_deref(), Some(added.as_str()));
    assert!(!secrets[1].only_history);
}

#[test]
fn a_deleted_secret_file_and_a_utf16_key_stay_in_the_history() {
    let world = World::new();
    let key = token("ghp_");
    let wide: Vec<u8> = key.encode_utf16().flat_map(u16::to_le_bytes).collect();
    world.commit_file(".env", "A=1\n", "env");
    world.write("wide.txt", &wide);
    world.run(&["add", "wide.txt"]);
    world.run(&["commit", "-q", "-m", "wide"]);
    let kept = review(&world, ReviewScope::Outgoing);
    assert_eq!(
        found(&kept),
        [
            (SECRET, "wide.txt", Some(1), false),
            (SENSITIVE, ".env", None, false)
        ]
    );
    world.run(&["rm", "-q", ".env", "wide.txt"]);
    world.run(&["commit", "-q", "-m", "gone"]);

    let gone = review(&world, ReviewScope::Outgoing);

    assert_eq!(
        found(&gone),
        [
            (SECRET, "wide.txt", Some(1), true),
            (SENSITIVE, ".env", None, true)
        ]
    );
}

#[test]
fn an_example_file_can_be_committed() {
    let world = World::seeded();
    world.write(".env.example", "A=\n");
    world.run(&["add", ".env.example"]);
    world.done(commit("example"));
    world.write(".env", "A=1\n");
    world.run(&["add", "-f", ".env"]);
    assert_eq!(world.fails(commit("env")), GitProblem::Secrets);
}

#[test]
fn workflows_lockfiles_and_what_is_not_read_are_reported() {
    let world = World::seeded();
    world.write(
        ".github/workflows/risky.yml",
        "on: pull_request_target\njobs:\n  a:\n    runs-on: ubuntu-latest\n    steps:\n      - uses: actions/checkout@v4\n        with:\n          ref: ${{ github.event.pull_request.head.sha }}\n",
    );
    world.write("package.json", r#"{"dependencies":{"a":"^1"}}"#);
    world.write("web/package.json", r#"{"dependencies":{"a":"^1"}}"#);
    world.write(
        "web/package-lock.json",
        r#"{"lockfileVersion":3,"packages":{"node_modules/a":{"version":"1.0.0"},"node_modules/@own/b":{"version":"1.0.0"}}}"#,
    );
    world.write("web/.npmrc", "@own:registry=https://npm.example.test/\n");
    world.write("node_modules/x/package-lock.json", "{}");
    world.write("requirements.txt", "a==1.0\nb>=2\n");
    world.write("bad/Cargo.lock", "[[[");
    world.write("untracked/yarn.lock", "# yarn lockfile v1\n");
    world.run(&[
        "add",
        "-f",
        ".github",
        "package.json",
        "web/package.json",
        "web/package-lock.json",
        "node_modules",
        "requirements.txt",
        "bad",
    ]);

    let review = review(&world, ReviewScope::All);

    assert_eq!(
        review
            .findings
            .iter()
            .map(|f| (f.kind, f.detail.as_deref()))
            .collect::<Vec<_>>(),
        [
            (FindingKind::UntrustedCode, None),
            (FindingKind::BroadPermissions, None),
            (FindingKind::UnpinnedAction, Some("actions/checkout@v4")),
        ]
    );
    let lockfiles: Vec<_> = review
        .lockfiles
        .iter()
        .map(|file| (file.path.as_str(), file.packages))
        .collect();
    assert_eq!(
        lockfiles,
        [("requirements.txt", 1), ("web/package-lock.json", 1)]
    );
    assert_eq!(
        review.unread,
        ["bad/Cargo.lock", "package.json", "requirements.txt"]
    );

    let declared = world.git.packages(&world.repo).unwrap();
    let names: Vec<_> = declared.packages.keys().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["a", "a"]);
    assert_eq!(declared.skipped, 1);
    assert!(!declared.complete);
}

/// Regla: revisar no ejecuta nada del repositorio, ni siquiera para subir.
#[test]
fn reviewing_runs_no_hook_filter_nor_driver() {
    let world = World::seeded();
    let marker = world.root.join("ran");
    let spy = world.root.join("spy.sh");
    script(&spy, &format!("echo x >> '{}'\ncat", marker.display()));
    let spy = spy.to_str().unwrap();
    world.commit_file(
        ".gitattributes",
        "* filter=spy diff=spy merge=spy\n",
        "attributes",
    );
    world.commit_file("a.txt", &format!("{}\n", token("ghp_")), "key");
    world.commit_file("b.txt", "PRIVATE KEY\n", "mark");
    for (key, value) in [
        ("filter.spy.clean", spy),
        ("filter.spy.smudge", spy),
        ("filter.spy.process", spy),
        ("diff.spy.textconv", spy),
        ("diff.spy.command", spy),
        ("diff.external", spy),
        ("core.fsmonitor", spy),
        ("log.showSignature", "true"),
        ("gpg.program", spy),
    ] {
        world.run(&["config", key, value]);
    }
    for hook in ["pre-push", "post-index-change", "reference-transaction"] {
        script(
            &world.repo.join(".git/hooks").join(hook),
            &format!("echo h >> '{}'", marker.display()),
        );
    }
    // Con la fecha cambiada, git tendría que comparar el contenido.
    fs::write(world.repo.join("b.txt"), "PRIVATE KEY\n").unwrap();
    fs::remove_file(&marker).ok();

    let review = review(&world, ReviewScope::All);
    world.git.packages(&world.repo).unwrap();

    assert_eq!(paths_of(&review, SECRET), ["a.txt"]);
    assert!(
        !marker.exists(),
        "{}",
        fs::read_to_string(&marker).unwrap_or_default()
    );
}

#[test]
#[expect(clippy::print_stdout, reason = "la medición se lee en la salida")]
fn checking_before_a_push_is_quick_with_a_few_commits() {
    let world = World::seeded();
    world.with_remote();
    for n in 0..5 {
        world.commit_file(&format!("f{n}.txt"), &"line\n".repeat(200), "work");
    }
    let started = Instant::now();

    assert_eq!(unpushable(&world, &world.repo), Vec::<String>::new());

    let taken = started.elapsed();
    println!("unpushable, 5 commits: {taken:?}");
    assert!(taken < Duration::from_secs(2), "{taken:?}");
}

/// A mano: `REVIEW_REPO=<repo sintético> cargo test --release -- --ignored --nocapture measures_a_big`.
#[test]
#[ignore = "necesita un repositorio grande"]
#[expect(clippy::print_stdout, reason = "la medición se lee en la salida")]
fn measures_a_big_repository() {
    let repo = PathBuf::from(std::env::var("REVIEW_REPO").unwrap());
    let world = World::bare_world(&[]);
    for (name, scope) in [
        ("all", ReviewScope::All),
        ("outgoing", ReviewScope::Outgoing),
    ] {
        let started = Instant::now();
        let review = world.git.review(&repo, scope).unwrap();
        println!(
            "{name}: {:?}, commits {}, complete {}",
            started.elapsed(),
            review.commits,
            review.complete
        );
    }
    let started = Instant::now();
    unpushable(&world, &repo);
    println!("unpushable: {:?}", started.elapsed());
}

#[test]
fn a_key_added_while_merging_a_binary_file_is_seen() {
    let world = World::seeded();
    world.write(".gitattributes", "*.dat -diff\n");
    world.run(&["add", ".gitattributes"]);
    let theirs = token("npm_");
    world.commit_file("a.dat", "base\n", "base");
    world.run(&["switch", "-q", "-c", "other"]);
    world.commit_file("a.dat", &format!("{theirs}\n"), "theirs");
    world.run(&["switch", "-q", "main"]);
    world.commit_file("a.dat", "mine\n", "mine");
    world.with_remote();
    world.run(&["push", "-q", "origin", "other"]);
    world.command(&world.repo, &["merge", "-q", "other"]);
    let resolved = token("ghp_");
    world.write("a.dat", format!("mine\n{theirs}\n{resolved}\n"));
    world.run(&["commit", "-q", "-a", "-m", "merge"]);

    let review = review(&world, ReviewScope::Outgoing);

    assert!(review.complete);
    // Solo la nueva: la de la otra rama ya estaba en un padre.
    assert_eq!(found(&review), [(SECRET, "a.dat", None, false)]);
    assert_eq!(stopped(&world, &push(false)), "a.dat");
}

#[test]
fn a_tag_takes_its_commits_along_and_is_reviewed_too() {
    let world = World::seeded();
    let (bare, _) = world.with_remote();
    world.run(&["switch", "-q", "-c", "side"]);
    world.commit_file("k.txt", &format!("{}\n", token("ghp_")), "key");
    world.run(&["tag", "v1"]);
    world.run(&["tag", "-a", "-m", "x", "v2"]);
    world.run(&["switch", "-q", "main"]);
    let tag = |name: &str, allow_secrets| GitAction::PushTag {
        name: name.to_owned(),
        any_key: false,
        allow_secrets,
    };
    for name in ["v1", "v2"] {
        assert_eq!(stopped(&world, &tag(name, false)), "k.txt");
    }
    assert_eq!(world.run_in(&bare, &["tag"]), "");
    world.done(tag("v1", true));
    assert_eq!(world.run_in(&bare, &["tag"]), "v1");
}

#[test]
fn a_huge_commit_does_not_hide_the_others_and_is_said() {
    let world = World::seeded();
    world.with_remote();
    world.commit_file("k.txt", &format!("{}\n", token("ghp_")), "key");
    world.commit_file("big.csv", &"1,2,3,4,5,6,7\n".repeat(2_600_000), "big");

    let seen = review(&world, ReviewScope::Outgoing);

    assert!(!seen.complete);
    assert_eq!(found(&seen), [(SECRET, "k.txt", Some(1), false)]);
    assert_eq!(stopped(&world, &push(false)), "k.txt\n…");

    // Aunque no se vea ninguna, se para: hay algo sin mirar.
    let world = World::seeded();
    world.with_remote();
    world.commit_file("big.csv", &"1,2,3,4,5,6,7\n".repeat(2_600_000), "big");
    assert_eq!(stopped(&world, &push(false)), "…");
    world.done(push(true));
}

#[test]
fn what_only_another_remote_has_is_still_outgoing() {
    let world = World::seeded();
    world.with_remote();
    world.commit_file("k.txt", &format!("{}\n", token("ghp_")), "key");
    world.run(&["update-ref", "refs/remotes/private/main", "HEAD"]);

    assert_eq!(
        paths_of(&review(&world, ReviewScope::Outgoing), SECRET),
        ["k.txt"]
    );
    assert_eq!(stopped(&world, &push(false)), "k.txt");
}

#[test]
fn a_file_called_head_confuses_nothing() {
    let world = World::seeded();
    world.with_remote();
    world.commit_file("HEAD", "x\n", "file");
    assert!(review(&world, ReviewScope::All).complete);
    world.done(push(false));
}

#[test]
fn a_partial_clone_says_what_it_lacks_instead_of_failing() {
    let world = World::seeded();
    let (bare, _) = world.with_remote();
    world.run_in(&bare, &["config", "uploadpack.allowFilter", "true"]);
    let repo = world.root.join("partial");
    let url = format!("file://{}", bare.display());
    world.run_in(
        &world.root,
        &[
            "clone",
            "-q",
            "--filter=blob:none",
            "--no-checkout",
            &url,
            repo.to_str().unwrap(),
        ],
    );
    // Cambia un archivo sin tener su contenido anterior.
    world.run_in(&repo, &["read-tree", "HEAD"]);
    fs::write(repo.join("a.txt"), "changed\n").unwrap();
    world.run_in(&repo, &["add", "a.txt"]);
    world.run_in(&repo, &["commit", "-q", "-m", "change"]);

    let review = world.git.review(&repo, ReviewScope::Outgoing).unwrap();

    assert!(!review.complete);
    assert_eq!(unpushable(&world, &repo), ["…"]);
}

#[test]
fn files_that_git_does_not_look_at_are_not_taken_for_clean() {
    for flag in ["--skip-worktree", "--assume-unchanged"] {
        let world = World::seeded();
        assert!(review(&world, ReviewScope::All).complete);
        world.run(&["update-index", flag, "a.txt"]);
        assert!(!review(&world, ReviewScope::All).complete, "{flag}");
    }
}

/// Lo de la carpeta con «todo»; antes de subir, solo lo de los archivos que tocan esos commits.
#[test]
fn risky_code_is_found_in_what_changes_and_in_the_whole_repository() {
    let world = World::seeded();
    let value = format!("Qw7{}!", "z9".repeat(4));
    world.commit_file("src/old.py", "requests.get(u, verify=False)\n", "old");
    world.with_remote();
    world.commit_file(
        "src/new.ts",
        &format!("const x = 1;\nconst password = '{value}';\n"),
        "new",
    );
    world.commit_file("Dockerfile", "FROM node:26\nUSER app\n", "image");
    world.commit_file("tests/new.ts", "eval(req.body)\n", "test");

    let outgoing = review(&world, ReviewScope::Outgoing);
    let written = FindingKind::HardcodedPassword;
    assert_eq!(found(&outgoing), [(written, "src/new.ts", Some(2), false)]);
    assert_eq!(outgoing.findings[0].detail.as_deref(), Some("password"));
    assert!(!format!("{outgoing:?}").contains(&value));

    let all = review(&world, ReviewScope::All);
    assert_eq!(
        found(&all),
        [
            (written, "src/new.ts", Some(2), false),
            (FindingKind::InsecureTls, "src/old.py", Some(1), false)
        ]
    );
    // Avisa, pero no para la subida: puede ser una falsa alarma.
    world.done(push(false));
}

#[test]
fn a_symlink_out_of_the_repository_is_not_read() {
    let world = World::seeded();
    let outside = world.root.join("outside.py");
    fs::write(&outside, "requests.get(u, verify=False)\n").unwrap();
    std::os::unix::fs::symlink(&outside, world.repo.join("link.py")).unwrap();
    world.run(&["add", "link.py"]);

    assert_eq!(found(&review(&world, ReviewScope::All)), []);
}

#[test]
fn the_published_history_tells_what_was_uploaded_even_if_it_was_deleted_later() {
    let world = World::seeded();
    let key = token("ghp_");
    let sha = world.commit_file("src/a.txt", &format!("{key}\n"), "add");
    world.commit_file(".env", "A=1\n", "env");
    world.commit_file("src/a.txt", "clean\n", "clean");
    world.run(&["rm", "-q", ".env"]);
    world.run(&["commit", "-qm", "gone"]);
    world.with_remote();

    assert_eq!(found(&review(&world, ReviewScope::All)), []);
    let history = review(&world, ReviewScope::History);

    assert_eq!(
        found(&history),
        [
            (FindingKind::LeakedSecret, "src/a.txt", Some(1), true),
            (FindingKind::LeakedFile, ".env", None, true)
        ]
    );
    assert_eq!(history.findings[0].commit.as_deref(), Some(sha.as_str()));
    assert!(history.complete);
    assert!(!format!("{history:?}").contains(&key));
}

/// Con miles de avisos de código, la clave y el `.env` siguen saliendo, y se dice que falta algo.
#[test]
fn a_noisy_repository_does_not_hide_its_keys() {
    let world = World::seeded();
    let key = token("ghp_");
    for at in 0..45 {
        let noisy = "requests.get(u, verify=False)\n".repeat(50);
        fs::write(world.repo.join(format!("a{at}.py")), noisy).unwrap();
    }
    fs::write(world.repo.join("zz.txt"), format!("{key}\n")).unwrap();
    fs::write(world.repo.join(".env"), "A=1\n").unwrap();
    world.run(&["add", "-f", "."]);
    world.run(&["commit", "-q", "-m", "all"]);
    world.with_remote();

    for (scope, kinds) in [
        (
            ReviewScope::All,
            vec![FindingKind::Secret, FindingKind::SensitiveFile],
        ),
        (
            ReviewScope::History,
            vec![
                FindingKind::Secret,
                FindingKind::LeakedSecret,
                FindingKind::SensitiveFile,
                FindingKind::LeakedFile,
            ],
        ),
    ] {
        let review = review(&world, scope);
        let first: Vec<_> = review
            .findings
            .iter()
            .take(kinds.len())
            .map(|each| each.kind)
            .collect();
        for kind in &kinds {
            assert!(first.contains(kind), "{scope:?} {kind:?}");
        }
        assert!(review.more > 0 && !review.complete);
    }
}

#[test]
fn a_huge_source_is_not_taken_for_clean() {
    let world = World::seeded();
    world.commit_file("big.py", &"x = 1\n".repeat(200_000), "big");
    assert!(!review(&world, ReviewScope::All).complete);
}

#[test]
fn an_old_git_is_asked_for_what_is_put_aside() {
    use super::super::says_stashes;
    for (version, says) in [
        ("2.31.1", false),
        ("2.34.8", false),
        ("2.35.0", true),
        ("2.50.1 (Apple Git-155)", true),
        ("3.0.0", true),
        ("raro", false),
    ] {
        assert_eq!(says_stashes(version), says, "{version}");
    }
}
