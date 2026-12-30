//! Con claves ficticias, construidas aquí: el repositorio no lleva cadenas con forma de credencial.

use pluton_domain::diff::DiffLineKind::{Added, Context, Removed};
use pluton_domain::diff::{Diff, DiffLine, MAX_FILE_LINES, NoDiff};
use pluton_domain::mask::MASK;

use super::{Changed, diff};

fn fake(prefix: &str) -> String {
    format!("{prefix}{}", "a1B2".repeat(8))
}

/// Una línea del cuerpo de una clave.
fn body(seed: char) -> String {
    format!("{}{seed}", "QkFTRTY0x".repeat(7))
}

fn marker(edge: &str) -> String {
    format!("-----{edge} {}-----", "PRIVATE KEY")
}

fn of(file: &str, text: &str) -> Diff {
    diff(&Changed {
        path: file,
        previous_path: None,
        changes: 1,
        patch: Some(text),
    })
}

fn lines(found: &Diff) -> Vec<DiffLine> {
    match found {
        Diff::Lines { hunks, .. } => hunks.iter().flat_map(|hunk| hunk.lines.clone()).collect(),
        Diff::Withheld(reason) => panic!("withheld: {reason:?}"),
    }
}

/// Todo lo que se enseñaría, cabeceras incluidas.
fn text(found: &Diff) -> String {
    match found {
        Diff::Lines { hunks, .. } => hunks
            .iter()
            .flat_map(|hunk| {
                std::iter::once(hunk.header.clone())
                    .chain(hunk.lines.iter().map(|line| line.text.clone()))
            })
            .collect::<Vec<_>>()
            .join("\n"),
        Diff::Withheld(_) => String::new(),
    }
}

fn hidden(found: &Diff, secrets: &[&str]) {
    let shown = text(found);
    for secret in secrets {
        assert!(!shown.contains(secret), "{secret} in:\n{shown}");
    }
    assert!(shown.contains(MASK), "{shown}");
}

#[test]
fn numbers_both_versions_and_keeps_the_spaces() {
    let found = of(
        "src/lib.rs",
        "@@ -3,3 +3,4 @@ fn main() {\n     let a = 1;\n-\tlet b = 2;\n+\tlet b = 3;\n+\n }\n\\ No newline at end of file",
    );

    let numbered: Vec<_> = lines(&found)
        .into_iter()
        .map(|line| (line.kind, line.old, line.new, line.text))
        .collect();
    assert_eq!(
        numbered,
        [
            (Context, Some(3), Some(3), "    let a = 1;".to_owned()),
            (Removed, Some(4), None, "\tlet b = 2;".to_owned()),
            (Added, None, Some(4), "\tlet b = 3;".to_owned()),
            (Added, None, Some(5), String::new()),
            (Context, Some(5), Some(6), "}".to_owned()),
        ]
    );
    assert!(text(&found).starts_with("@@ -3,3 +3,4 @@ fn main() {\n"));
}

#[test]
fn secrets_files_are_never_shown_by_either_name() {
    let patch = "@@ -1 +1 @@\n-A=1\n+A=2";
    for path in [
        ".env",
        "app/.env.example",
        "certs/server.pem",
        "id_ed25519",
        ".npmrc",
        "aws/credentials",
        "k8s/secrets.yaml",
        "infra/prod.tfvars",
        "home/.git-credentials",
        "x/.docker/config.json",
    ] {
        assert_eq!(
            of(path, patch),
            Diff::Withheld(NoDiff::SecretsFile),
            "{path}"
        );
    }
    let renamed = diff(&Changed {
        path: "notes.txt",
        previous_path: Some("config/.env"),
        changes: 1,
        patch: Some(patch),
    });
    assert_eq!(renamed, Diff::Withheld(NoDiff::SecretsFile));
}

#[test]
fn credentials_are_hidden_in_added_removed_and_context_lines() {
    let (added, removed, context) = (fake("ghp_"), fake("sk-"), fake("AKIA"));
    // Sin la forma literal, que el escáner de secretos del repositorio tomaría por real.
    let colon = ':';
    let patch = format!(
        "@@ -1,3 +1,3 @@\n let id = \"{context}\";\n-let old = \"{removed}\";\n+let new = \"{added}\";\n+// ask person@example.test\n+password = hunter22x\n+curl -u user{colon}pa55word9 https://me:t0psecret9@host.test/"
    );
    let found = of("src/a.rs", &patch);

    hidden(
        &found,
        &[
            &added,
            &removed,
            &context,
            "person@example",
            "hunter22x",
            "pa55word9",
            "t0psecret9",
        ],
    );
    assert!(text(&found).contains("let new = "));
}

#[test]
fn a_value_found_once_is_hidden_wherever_it_repeats() {
    let found = of(
        "src/a.py",
        "@@ -1,2 +1,2 @@\n+password = \"tr0ub4dor9\"\n print(\"ok\")\n+connect(tr0ub4dor9)",
    );
    hidden(&found, &["tr0ub4dor9"]);
}

#[test]
fn a_key_block_is_hidden_whole_in_every_kind_of_line() {
    for sign in ["+", "-", " "] {
        let patch = [
            "@@ -1,5 +1,5 @@".to_owned(),
            format!("{sign}{}", marker("BEGIN")),
            format!("{sign}{}", body('a')),
            format!("{sign}shortBody9"),
            format!("{sign}{}", marker("END")),
            format!("{sign}after"),
        ]
        .join("\n");
        let found = of("src/a.rs", &patch);
        hidden(&found, &[&body('a'), "shortBody9"]);
        assert!(text(&found).ends_with("after"));
    }
}

#[test]
fn a_hunk_that_starts_inside_a_key_hides_it_too() {
    let ending = format!(
        "@@ -20,4 +20,4 @@\n shortstart1\n-{}\n+{}\n {}\n ab==\n {}",
        body('b'),
        body('c'),
        body('d'),
        marker("END")
    );
    let found = of("src/a.rs", &ending);
    hidden(
        &found,
        &["shortstart1", &body('b'), &body('c'), &body('d'), "ab=="],
    );
    // Sin ningún marcador a la vista.
    let middle = format!(
        "@@ -9,3 +9,3 @@\n {}\n+  \"{}\\n\",\n tail99==",
        body('e'),
        body('f')
    );
    hidden(
        &of("src/a.json.in", &middle),
        &[&body('e'), &body('f'), "tail99=="],
    );
}

#[test]
fn a_block_opened_in_one_version_does_not_confuse_the_other() {
    // La versión nueva borra el cierre de la cadena; en la antigua sí cierra.
    let patch =
        "@@ -1,3 +1,3 @@\n secret = \"\"\"\n alpha-one\n-\"\"\"\n+beta-two\n+gamma-three\n+\"\"\"";
    hidden(
        &of("a.py", patch),
        &["alpha-one", "beta-two", "gamma-three"],
    );
    // Y un bloque que solo abre la versión antigua no deja sin tapar la nueva.
    let patch = "@@ -1,3 +1,3 @@\n-api_key: |\n+api_key: |\n+    newvaluehere\n-    oldvaluehere\n other: 1";
    hidden(&of("a.yaml", patch), &["newvaluehere", "oldvaluehere"]);
}

#[test]
fn the_line_after_the_hunk_marks_counts_as_where_it_starts() {
    let patch = "@@ -8,2 +8,3 @@ password: |\n     firstpiece\n+    secondpiece\n     third";
    let found = of("a.yaml", patch);
    hidden(&found, &["firstpiece", "secondpiece"]);

    let quoted = format!("@@ -8 +8 @@ let k = \"{}\";\n+x", fake("ghp_"));
    let found = of("a.rs", &quoted);
    assert_eq!(text(&found), "@@ -8 +8 @@\nx");
}

#[test]
fn strings_the_block_rules_miss_stay_covered() {
    for patch in [
        "@@ -1 +1,3 @@\n+let token = r#\"\n+insidevalue\n+\"#;",
        "@@ -1 +1,3 @@\n+TOKEN = f\"\"\"\n+insidevalue\n+\"\"\"",
        "@@ -1 +1,3 @@\n+cat <<EOF > secret.txt\n+insidevalue\n+EOF",
        "@@ -1 +1,2 @@\n+export API_TOKEN=abc \\\n+insidevalue",
    ] {
        hidden(&of("a.sh", patch), &["insidevalue"]);
    }
}

#[test]
fn long_lines_and_hostile_characters_do_not_get_through() {
    let long = "x".repeat(500);
    let split = format!("ghp_\u{202e}{}", "a1B2".repeat(8));
    let found = of(
        "a.js",
        &format!("@@ -1 +1,2 @@\n+{long}\n+\u{1b}[31m{split}"),
    );
    hidden(&found, &[&long, "a1B2a1B2"]);
}

#[test]
fn what_cannot_be_read_is_withheld_and_never_panics() {
    for patch in [
        "not a patch",
        "@@ -a +b @@\n+x",
        "@@ -1 +1 @@\n*x",
        "@@",
        "@@ -1,2,3 +1 @@",
        "@@ -99999999999999999999 +1 @@",
    ] {
        assert_eq!(
            of("a.rs", patch),
            Diff::Withheld(NoDiff::NotSent),
            "{patch}"
        );
    }
    assert_eq!(
        of("a.rs", "@@ -1 +1 @@\n+\0"),
        Diff::Withheld(NoDiff::Binary)
    );
    let huge = format!("@@ -1 +1 @@\n+{}", "y".repeat(300 * 1024));
    assert_eq!(of("a.rs", &huge), Diff::Withheld(NoDiff::TooLarge));
    let top = format!("@@ -{0} +{0} @@\n x\n x\n+ñ€😀", u32::MAX);
    assert_eq!(lines(&of("a.rs", &top)).len(), 3);
    for odd in [
        "@@ -1 +1 @@\n+password = \"ñ",
        "@@ -1 +1 @@\n+€token€:€",
        "@@ -1 +1 @@ €\n+-----END",
    ] {
        of("a.rs", odd);
    }
}

#[test]
fn without_a_patch_it_says_why() {
    let none = |path, changes| {
        diff(&Changed {
            path,
            previous_path: None,
            changes,
            patch: None,
        })
    };
    assert_eq!(none("a.png", 0), Diff::Withheld(NoDiff::Binary));
    assert_eq!(none("a.lock", 9000), Diff::Withheld(NoDiff::TooLarge));
    assert_eq!(none("moved.rs", 0), Diff::Withheld(NoDiff::NotSent));
}

#[test]
fn a_file_stops_at_its_limit() {
    let patch = format!("@@ -0,0 +1,900 @@{}", "\n+line".repeat(900));
    let found = of("a.txt", &patch);

    assert_eq!(lines(&found).len(), MAX_FILE_LINES);
    assert!(matches!(
        found,
        Diff::Lines {
            truncated: true,
            ..
        }
    ));
}

#[test]
fn passwords_written_in_less_usual_ways_are_hidden() {
    for patch in [
        "ENV DB_PASSWORD hunter2",
        "PASSWORD hunter2",
        "  passwd hunter2",
        "password = (\n+    'hunter2'\n+)",
        "\"passwords\": [\n+  \"hunter2\",\n+  \"hunter2\"\n+]",
        "password =\n+'hunter2'",
        "password = 'x' +\n+  'hunter2'",
        "  - --password\n+  - hunter2",
        "- name: DB_PASSWORD\n+  # nota\n+  value: hunter2",
        "- value: hunter2\n+  name: DB_PASSWORD",
        "{\n+  \"value\": \"hunter2\",\n+  \"name\": \"DB_PASSWORD\"\n+}",
        "cat > password <<eof\n+hunter2\n+eof",
        "curl -uroot{:}hunter2 https://example.test",
        "curl --user=root{:}hunter2 https://example.test",
        "docker login -u bob -p hunter2",
        "sshpass -p hunter2 ssh example",
        "mysql -uroot -phunter2",
        "machine example.test login bob password hunter2",
    ] {
        let patch = patch.replace("{:}", ":");
        hidden(
            &of("a.txt", &format!("@@ -1 +1 @@\n+{patch}")),
            &["hunter2"],
        );
    }
}

#[test]
fn everyday_code_stays_readable() {
    for line in [
        "mkdir -p target/deb",
        "docker run -p 8080:80 example",
        "let total = count << shift;",
        "- name: Run tests",
        "passwords are never stored",
        "fn render(line: &str) -> String {",
    ] {
        let found = of("a.txt", &format!("@@ -1 +1 @@\n+{line}"));
        assert_eq!(lines(&found)[0].text, line);
    }
}

#[test]
fn files_that_only_hold_credentials_are_never_shown() {
    for file in [
        ".vault_pass",
        "passwords.txt",
        "token.txt",
        "htpasswd",
        ".my.cnf",
        ".s3cfg",
        ".aws/config",
        ".kube/config",
        "auth.json",
        "credentials.csv",
        ".npmrc.bak",
        "server.key.bak",
        "terraform.tfstate.backup",
        "prod.auto.tfvars.json",
        "prod.env.local",
        "env.production",
        "config/secrets.yml.erb",
        "secrets/prod.yaml",
        ".secrets/db.txt",
        "AuthKey.p8",
    ] {
        let found = of(file, "@@ -1 +1 @@\n+hunter2");
        assert_eq!(found, Diff::Withheld(NoDiff::SecretsFile), "{file}");
    }
    for file in [
        "src/env.ts",
        "package.json",
        "src/tokenizer.rs",
        "docs/compass.md",
    ] {
        assert!(
            matches!(of(file, "@@ -1 +1 @@\n+x"), Diff::Lines { .. }),
            "{file}"
        );
    }
}

#[test]
fn the_short_end_of_a_key_is_hidden_behind_any_prefix() {
    for prefix in ["-- ", "> ", "| ", "- ", "//! ", "<!-- ", "REM ", "; "] {
        let patch = format!(
            "@@ -10,3 +10,3 @@\n+{prefix}{}\n+{prefix}{}\n+{prefix}QmFzZTY0VGFpbA==\n fin",
            body('a'),
            body('b')
        );
        hidden(&of("a.txt", &patch), &["QkFTRTY0", "QmFzZTY0VGFpbA"]);
    }
    let glued = format!("{}{}", marker("END"), marker("BEGIN"));
    let patch = format!("@@ -1,3 +1,3 @@\n+{glued}\n+abcdEFGHijklMNOP\n+abcd");
    hidden(&of("a.txt", &patch), &["abcdEFGHijklMNOP"]);
}
