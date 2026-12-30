//! Lo que el auditor saca de un flujo de Actions y de `dependabot.yml`. Se lee por eventos: los alias no se expanden y
//! un archivo que los use, demasiado anidado o mal escrito queda como «no se ha podido leer».

use std::collections::BTreeSet;

use pluton_domain::audit::WorkflowFacts;
use pluton_domain::insight::{OutlineJob, WorkflowRead};
use pluton_domain::text::plain;
use yaml_rust2::parser::{Event, MarkedEventReceiver, Parser};
use yaml_rust2::scanner::{Marker, ScanError};

const MAX_DEPTH: usize = 32;
const MAX_NODES: usize = 20_000;
/// Cada nodo da como mucho dos eventos; el resto, para los de inicio y fin.
const MAX_EVENTS: usize = 2 * MAX_NODES + 100;
/// Acciones y trabajos que se nombran como mucho por flujo.
const MAX_NAMED: usize = 20;
const MAX_NAME: usize = 120;

#[derive(Debug)]
enum Node {
    Scalar(String),
    Seq(Vec<Node>),
    Map(Vec<(String, Node)>),
}

impl Node {
    fn get(&self, key: &str) -> Option<&Node> {
        match self {
            Self::Map(entries) => entries.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    fn entries(&self) -> &[(String, Node)] {
        match self {
            Self::Map(entries) => entries,
            _ => &[],
        }
    }

    fn items(&self) -> &[Node] {
        match self {
            Self::Seq(items) => items,
            _ => &[],
        }
    }

    fn text(&self) -> Option<&str> {
        match self {
            Self::Scalar(text) => Some(text),
            _ => None,
        }
    }
}

#[derive(Default)]
struct Builder {
    /// Colecciones abiertas, con la clave pendiente si es un mapa.
    open: Vec<(Node, Option<String>)>,
    done: Option<Node>,
    nodes: usize,
    broken: bool,
}

impl Builder {
    fn push(&mut self, node: Node) {
        match self.open.last_mut() {
            None => {
                self.done.get_or_insert(node);
            }
            Some((Node::Seq(items), _)) => items.push(node),
            Some((Node::Map(entries), key)) => match key.take() {
                Some(key) => entries.push((key, node)),
                None => match node {
                    Node::Scalar(text) => *key = Some(text),
                    _ => self.broken = true,
                },
            },
            Some((Node::Scalar(_), _)) => self.broken = true,
        }
    }
}

impl MarkedEventReceiver for Builder {
    fn on_event(&mut self, event: Event, _: Marker) {
        if self.broken {
            return;
        }
        self.nodes += 1;
        if self.nodes > MAX_NODES || self.open.len() >= MAX_DEPTH {
            self.broken = true;
            return;
        }
        match event {
            Event::Scalar(text, ..) => self.push(Node::Scalar(text)),
            Event::SequenceStart(..) => self.open.push((Node::Seq(Vec::new()), None)),
            Event::MappingStart(..) => self.open.push((Node::Map(Vec::new()), None)),
            Event::SequenceEnd | Event::MappingEnd => {
                if let Some((node, _)) = self.open.pop() {
                    self.push(node);
                }
            }
            // Expandirlos permite bombas; sin expandirlos faltaría parte del flujo.
            Event::Alias(_) => self.broken = true,
            _ => {}
        }
    }
}

/// Por qué un texto no se le puede dar a `Parser::load`.
enum Unsafe {
    Syntax(ScanError),
    /// Demasiado anidado, demasiado grande o con alias: puede estar bien escrito.
    TooComplex,
}

/// `Parser::load` es recursivo y un anidado hondo desborda la pila, que aborta el proceso. Antes de dárselo se recorren
/// los eventos de uno en uno (`next_token` guarda su estado en el montón) y se corta al pasar de [`MAX_DEPTH`] o al ver
/// un alias. Se miran todos los documentos.
fn scan(text: &str) -> Result<(), Unsafe> {
    let mut parser = Parser::new_from_str(text);
    let mut depth = 0_usize;
    let mut nodes = 0_usize;
    loop {
        let (event, _) = parser.next_token().map_err(Unsafe::Syntax)?;
        nodes += 1;
        if nodes > MAX_EVENTS {
            return Err(Unsafe::TooComplex);
        }
        match event {
            Event::StreamEnd => return Ok(()),
            Event::SequenceStart(..) | Event::MappingStart(..) => {
                depth += 1;
                if depth > MAX_DEPTH {
                    return Err(Unsafe::TooComplex);
                }
            }
            Event::SequenceEnd | Event::MappingEnd => depth = depth.saturating_sub(1),
            Event::Alias(_) => return Err(Unsafe::TooComplex),
            _ => {}
        }
    }
}

/// Los trabajos que declara un flujo, o por qué no se sabe.
pub(super) fn outline(bytes: &[u8]) -> WorkflowRead {
    let Ok(text) = std::str::from_utf8(bytes) else {
        return WorkflowRead::Unsupported;
    };
    match scan(text) {
        Ok(()) => {}
        Err(Unsafe::Syntax(error)) => {
            return WorkflowRead::Invalid {
                line: u32::try_from(error.marker().line()).ok(),
                message: plain(error.info(), MAX_NAME).0,
            };
        }
        Err(Unsafe::TooComplex) => return WorkflowRead::Unsupported,
    }
    let Some(root) = parse(bytes) else {
        return WorkflowRead::Unsupported;
    };
    let jobs = root.get("jobs").map_or(&[][..], Node::entries);
    WorkflowRead::Understood(jobs.iter().map(|(id, job)| outline_job(id, job)).collect())
}

fn outline_job(id: &str, job: &Node) -> OutlineJob {
    let text = |key| job.get(key).and_then(Node::text).map(str::to_owned);
    let needs = match job.get("needs") {
        Some(Node::Scalar(one)) => vec![one.clone()],
        Some(several) => several
            .items()
            .iter()
            .filter_map(Node::text)
            .map(str::to_owned)
            .collect(),
        None => Vec::new(),
    };
    OutlineJob {
        id: id.to_owned(),
        name: text("name"),
        needs,
        uses: text("uses"),
    }
}

fn parse(bytes: &[u8]) -> Option<Node> {
    let text = std::str::from_utf8(bytes).ok()?;
    if scan(text).is_err() {
        return None;
    }
    let mut builder = Builder::default();
    Parser::new_from_str(text).load(&mut builder, false).ok()?;
    builder.done.filter(|_| !builder.broken)
}

fn named(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_control())
        .take(MAX_NAME)
        .collect()
}

/// Fijada a un commit completo, a la huella de una imagen o dentro del propio repositorio.
fn pinned(uses: &str) -> bool {
    if uses.starts_with("./") {
        return true;
    }
    if let Some(image) = uses.strip_prefix("docker://") {
        return image.contains("@sha256:");
    }
    uses.rsplit_once('@')
        .is_some_and(|(_, at)| at.len() == 40 && at.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// Si el `ref` o el repositorio que se descarga son los del PR.
fn from_pull_request(text: &str) -> bool {
    [
        "github.event.pull_request.head",
        "github.event.pull_request.merge_commit_sha",
        "github.head_ref",
        "refs/pull/",
    ]
    .iter()
    .any(|mark| text.contains(mark))
}

fn triggers(root: &Node) -> Vec<&str> {
    match root.get("on") {
        Some(Node::Scalar(one)) => vec![one],
        Some(Node::Seq(several)) => several.iter().filter_map(Node::text).collect(),
        Some(map @ Node::Map(_)) => map.entries().iter().map(|(key, _)| key.as_str()).collect(),
        None => Vec::new(),
    }
}

/// Si corre al subir a una rama o en un PR. Un `push` filtrado solo por etiquetas no prueba los cambios.
fn checks_changes(root: &Node) -> bool {
    let triggers = triggers(root);
    if triggers
        .iter()
        .any(|t| matches!(*t, "pull_request" | "merge_group"))
    {
        return true;
    }
    let push = root.get("on").and_then(|on| on.get("push"));
    let has = |key| push.is_some_and(|push| push.get(key).is_some());
    let only_tags =
        (has("tags") || has("tags-ignore")) && !has("branches") && !has("branches-ignore");
    triggers.contains(&"push") && !only_tags
}

fn writes_everything(node: Option<&Node>) -> bool {
    node.and_then(Node::text) == Some("write-all")
}

/// Permisos para todo el flujo con alguna escritura: la heredan todos sus trabajos.
fn writes_something(node: Option<&Node>) -> bool {
    writes_everything(node)
        || node.is_some_and(|node| {
            node.entries()
                .iter()
                .any(|(_, level)| level.text() == Some("write"))
        })
}

/// Si `text` usa la variable con ese nombre entero: `$SHA` no es `$SHA_BASE`.
fn uses_variable(text: &str, name: &str) -> bool {
    let whole = |mark: &str| {
        text.match_indices(mark).any(|(at, _)| {
            !text[at + mark.len()..].starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_')
        })
    };
    [
        format!("${name}"),
        format!("${{{name}"),
        format!("env.{name}"),
    ]
    .iter()
    .any(|mark| whole(mark))
}

/// Si nombra el código del PR, directamente o por una variable. `envs` son los `env` que ve el paso.
fn names_pull_request(text: &str, envs: &[Option<&Node>], marked: fn(&str) -> bool) -> bool {
    marked(text)
        || envs.iter().flatten().any(|env| {
            env.entries()
                .iter()
                .any(|(name, value)| value.text().is_some_and(marked) && uses_variable(text, name))
        })
}

/// `git fetch`, `git -C carpeta fetch`…
fn runs_git(line: &str) -> bool {
    let mut words = line.split_whitespace();
    words.any(|word| word.trim_start_matches(['(', '$', '`']) == "git")
        && words.any(|word| {
            matches!(
                word,
                "fetch" | "checkout" | "pull" | "switch" | "merge" | "clone"
            )
        })
}

/// Si la orden trae el código del PR.
fn fetches_pull_request(run: &str, envs: &[Option<&Node>]) -> bool {
    let marked = |text: &str| {
        from_pull_request(text) || text.contains("pull/") || text.contains("FETCH_HEAD")
    };
    // Un comentario no ejecuta nada.
    let run: String = run
        .lines()
        .filter(|line| !line.trim_start().starts_with('#'))
        .flat_map(|line| [line, "\n"])
        .collect();
    run.contains("gh pr checkout")
        || (run.lines().any(runs_git) && names_pull_request(&run, envs, marked))
}

/// Un paso de un flujo con `pull_request_target` que descarga el código del PR.
fn brings_untrusted_code(step: &Node, envs: &[Option<&Node>]) -> bool {
    let checkout = step
        .get("uses")
        .and_then(Node::text)
        .is_some_and(|uses| uses.to_ascii_lowercase().starts_with("actions/checkout@"))
        && step.get("with").is_some_and(|with| {
            ["ref", "repository"].iter().any(|key| {
                with.get(key)
                    .and_then(Node::text)
                    .is_some_and(|text| names_pull_request(text, envs, from_pull_request))
            })
        });
    let run = step.get("run").and_then(Node::text).unwrap_or_default();
    checkout || fetches_pull_request(run, envs)
}

/// Sin `readable` si no se puede entender.
pub(crate) fn workflow(path: &str, sha: &str, bytes: Option<&[u8]>) -> WorkflowFacts {
    let mut facts = WorkflowFacts {
        path: path.to_owned(),
        sha: sha.to_owned(),
        ..WorkflowFacts::default()
    };
    let Some(root) = bytes.and_then(parse) else {
        return facts;
    };
    let jobs = root.get("jobs").map_or(&[][..], Node::entries);
    if jobs.is_empty() {
        return facts;
    }
    facts.readable = true;
    facts.checks_changes = checks_changes(&root);
    let privileged = triggers(&root).contains(&"pull_request_target");
    let top = root.get("permissions");
    let every_job = jobs.iter().all(|(_, job)| job.get("permissions").is_some());
    // Si todos los trabajos declaran los suyos, ninguno hereda los de arriba.
    facts.limits_permissions = (every_job || (top.is_some() && !writes_something(top)))
        && !jobs
            .iter()
            .any(|(_, job)| writes_everything(job.get("permissions")));
    let mut unpinned = BTreeSet::new();
    let mut check = |uses: &str, facts: &mut WorkflowFacts| {
        if !pinned(uses) {
            unpinned.insert(named(uses));
        }
        let lower = uses.to_ascii_lowercase();
        facts.scans_secrets |= lower.contains("gitleaks") || lower.contains("trufflehog");
    };
    for (id, job) in jobs {
        match job.get("uses").and_then(Node::text) {
            // Un flujo reutilizado: el tiempo límite lo pone él.
            Some(uses) => check(uses, &mut facts),
            None => {
                if job.get("timeout-minutes").is_none()
                    && facts.jobs_without_timeout.len() < MAX_NAMED
                {
                    facts.jobs_without_timeout.push(named(id));
                }
            }
        }
        for step in job.get("steps").map_or(&[][..], Node::items) {
            let uses = step.get("uses").and_then(Node::text);
            if let Some(uses) = uses {
                check(uses, &mut facts);
            }
            let run = step.get("run").and_then(Node::text).unwrap_or_default();
            facts.scans_secrets |= run.contains("gitleaks ") || run.contains("trufflehog ");
            if privileged {
                let envs = [root.get("env"), job.get("env"), step.get("env")];
                facts.runs_untrusted_code |= brings_untrusted_code(step, &envs);
            }
        }
    }
    facts.unpinned = unpinned.into_iter().take(MAX_NAMED).collect();
    facts
}

/// Los ecosistemas que actualiza `dependabot.yml`; `None` si no se entiende.
pub(super) fn dependabot(bytes: &[u8]) -> Option<BTreeSet<String>> {
    let root = parse(bytes)?;
    let updates = root.get("updates")?.items();
    Some(
        updates
            .iter()
            .filter_map(|update| update.get("package-ecosystem").and_then(Node::text))
            .map(named)
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::{dependabot, workflow};

    fn read(text: &str) -> pluton_domain::audit::WorkflowFacts {
        workflow(".github/workflows/ci.yml", "abc", Some(text.as_bytes()))
    }

    const SHA: &str = "0123456789012345678901234567890123456789";

    #[test]
    fn a_tidy_workflow_has_nothing_to_report() {
        let facts = read(&format!(
            "on: [push, pull_request]\npermissions:\n  contents: read\njobs:\n  test:\n    runs-on: x\n    \
             timeout-minutes: 5\n    steps:\n      - uses: actions/checkout@{SHA} # v1\n      - uses: ./local\n      \
             - uses: docker://example/tool@sha256:abc\n      - run: |\n          echo 'uses: not/this@v1'\n      \
             - uses: gitleaks/gitleaks-action@{SHA}\n"
        ));

        assert!(facts.readable && facts.checks_changes && facts.limits_permissions);
        assert!(facts.scans_secrets && !facts.runs_untrusted_code);
        assert_eq!(facts.unpinned, Vec::<String>::new());
        assert_eq!(facts.jobs_without_timeout, Vec::<String>::new());
    }

    #[test]
    fn reports_each_problem() {
        let facts = read(
            "on:\n  pull_request_target:\njobs:\n  a:\n    steps:\n      - uses: actions/checkout@v4\n        \
             with:\n          ref: ${{ github.event.pull_request.head.sha }}\n      - uses: docker://example/tool:1\n  \
             b:\n    uses: example/shared/.github/workflows/x.yml@main\n",
        );

        assert!(facts.readable && !facts.checks_changes && !facts.limits_permissions);
        assert!(facts.runs_untrusted_code && !facts.scans_secrets);
        assert_eq!(
            facts.unpinned,
            [
                "actions/checkout@v4",
                "docker://example/tool:1",
                "example/shared/.github/workflows/x.yml@main"
            ]
        );
        assert_eq!(facts.jobs_without_timeout, ["a"]);
    }

    #[test]
    fn a_privileged_trigger_without_the_code_of_the_pr_is_fine() {
        let facts = read(&format!(
            "on: pull_request_target\njobs:\n  a:\n    permissions: {{}}\n    steps:\n      - uses: \
             actions/checkout@{SHA}\n"
        ));

        assert!(!facts.runs_untrusted_code && facts.limits_permissions);
    }

    #[test]
    fn write_all_is_not_a_limit() {
        for text in [
            "on: push\npermissions: write-all\njobs:\n  a: {}\n",
            "on: push\npermissions: {}\njobs:\n  a:\n    permissions: write-all\n",
        ] {
            assert!(!read(text).limits_permissions, "{text}");
        }
    }

    #[test]
    fn what_cannot_be_understood_is_not_judged() {
        let deep = "[".repeat(100_000);
        for text in [
            "on: push\njobs: [",
            "a: &x [1]\nb: *x\njobs:\n  a: {}\n",
            "on: push\n",
            deep.as_str(),
        ] {
            assert!(!read(text).readable);
        }
        assert!(!workflow("x", "y", None).readable);
        assert!(!workflow("x", "y", Some(&[0xff, 0xfe])).readable);
    }

    /// Las formas que anidan sin fin, con `levels` niveles.
    fn nested(levels: usize) -> [String; 4] {
        [
            "- ".repeat(levels),
            "? ".repeat(levels),
            "[\n".repeat(levels),
            "{a: ".repeat(levels),
        ]
    }

    fn indented(levels: usize) -> String {
        let mut text = String::new();
        for level in 0..levels {
            text.push_str(&" ".repeat(level));
            text.push_str("a:\n");
        }
        text
    }

    /// En una pila de 2 MiB, como la de los hilos de la aplicación: desbordarla abortaría las pruebas.
    fn on_a_small_stack(check: impl FnOnce() + Send + 'static) {
        std::thread::Builder::new()
            .stack_size(2 * 1024 * 1024)
            .spawn(check)
            .unwrap()
            .join()
            .unwrap();
    }

    fn assert_rejected(text: &str) {
        let start: String = text.chars().take(40).collect();
        assert!(!read(text).readable, "{start:?} ({} bytes)", text.len());
        assert_eq!(dependabot(text.as_bytes()), None, "{start:?}");
    }

    #[test]
    fn deep_nesting_is_rejected_without_overflowing_the_stack() {
        on_a_small_stack(|| {
            for levels in [1_000, 100_000] {
                for text in nested(levels) {
                    assert_rejected(&text);
                }
            }
            // La sangría crece con el cuadrado: 100.000 niveles serían gigas.
            for levels in [1_000, 5_000] {
                assert_rejected(&indented(levels));
            }
        });
    }

    #[test]
    fn deep_nesting_is_rejected_even_inside_a_valid_workflow_or_a_later_document() {
        on_a_small_stack(|| {
            let workflow = "on: push\njobs:\n  a: {}\n";
            let file = "updates:\n  - package-ecosystem: cargo\n";
            for deep in nested(1_000) {
                for start in [workflow, file] {
                    assert_rejected(&format!("{start}---\n{deep}"));
                }
            }
            assert_rejected(&format!("{workflow}x:\n  {}", "- ".repeat(100_000)));
        });
    }

    #[test]
    fn aliases_are_rejected_in_any_document_and_several_plain_documents_are_read() {
        let workflow = "on: push\njobs:\n  a: {}\n";
        assert_rejected(&format!("{workflow}---\na: &x 1\nb: *x\n"));
        assert_rejected("updates: &u []\nmore: *u\n");
        assert!(read(&format!("---\n{workflow}---\nother: 1\n")).readable);
    }

    #[test]
    fn brackets_inside_a_text_are_not_nesting() {
        let line = "[".repeat(100);
        assert!(read(&format!("on: push\njobs:\n  a:\n    name: '{line}'\n")).readable);
    }

    #[test]
    fn a_push_of_tags_only_is_not_ci() {
        for (on, expected) in [
            ("push:\n    tags: ['v*']", false),
            ("push:\n    tags-ignore: ['v0*']", false),
            ("push:\n    tags: ['v*']\n  workflow_dispatch:", false),
            ("push:\n    tags: ['v*']\n    branches: [main]", true),
            ("push:\n    tags: ['v*']\n    branches-ignore: [docs]", true),
            ("push:\n    paths: ['src/**']", true),
            ("push:", true),
            ("push:\n    tags: ['v*']\n  pull_request:", true),
        ] {
            let facts = read(&format!("on:\n  {on}\njobs:\n  a: {{}}\n"));
            assert_eq!(facts.checks_changes, expected, "{on}");
        }
    }

    #[test]
    fn a_privileged_run_that_brings_the_code_of_the_pr_is_unsafe() {
        for (run, env, expected) in [
            ("git fetch origin pull/1/head", "", true),
            ("git fetch origin refs/pull/1/merge", "", true),
            ("git fetch origin x && git checkout FETCH_HEAD", "", true),
            (
                "git checkout ${{ github.event.pull_request.head.sha }}",
                "",
                true,
            ),
            ("gh pr checkout 1", "", true),
            (
                "git checkout \"$SHA\"",
                "SHA: ${{ github.event.pull_request.head.sha }}",
                true,
            ),
            (
                "git fetch origin \"${REF}\"",
                "REF: ${{ github.head_ref }}",
                true,
            ),
            (
                "git fetch origin main",
                "SHA: ${{ github.event.pull_request.head.sha }}",
                false,
            ),
            ("git -C sub fetch origin pull/1/head", "", true),
            (
                "git clone ${{ github.event.pull_request.head.repo.clone_url }}",
                "",
                true,
            ),
            (
                "git checkout ${{ github.event.pull_request.merge_commit_sha }}",
                "",
                true,
            ),
            (
                "git checkout ${{ env.SHA }}",
                "SHA: ${{ github.event.pull_request.head.sha }}",
                true,
            ),
            (
                "git checkout $SHA_BASE",
                "SHA: ${{ github.event.pull_request.head.sha }}",
                false,
            ),
            ("# ver /pull/12\n          git fetch origin main", "", false),
            ("git checkout main", "", false),
            ("echo pull/1", "", false),
        ] {
            let facts = read(&format!(
                "on: pull_request_target\njobs:\n  a:\n    steps:\n      - run: |\n          {run}\n        \
                 env:\n          {env}\n"
            ));
            assert!(facts.readable, "{run}");
            assert_eq!(facts.runs_untrusted_code, expected, "{run} {env}");
        }
    }

    #[test]
    fn a_privileged_checkout_of_the_pr_is_unsafe_however_it_is_written() {
        for (uses, reference, expected) in [
            ("actions/checkout@v4", "${{ env.SHA }}", true),
            (
                "Actions/Checkout@v4",
                "${{ github.event.pull_request.head.sha }}",
                true,
            ),
            (
                "actions/checkout@v4",
                "${{ github.event.pull_request.merge_commit_sha }}",
                true,
            ),
            ("actions/checkout@v4", "main", false),
        ] {
            let facts = read(&format!(
                "on: pull_request_target\nenv:\n  SHA: ${{{{ github.event.pull_request.head.sha }}}}\njobs:\n  a:\n    \
                 steps:\n      - uses: {uses}\n        with:\n          ref: {reference}\n"
            ));
            assert!(facts.readable, "{uses} {reference}");
            assert_eq!(facts.runs_untrusted_code, expected, "{uses} {reference}");
        }
    }

    #[test]
    fn too_many_nodes_are_rejected_before_building_the_tree() {
        assert_rejected(&"- a\n".repeat(60_000));
    }

    #[test]
    fn a_write_for_the_whole_workflow_is_not_a_limit_but_one_for_a_job_is() {
        let top = "on: push\npermissions:\n  contents: read\n  packages: write\njobs:\n  a: {}\n";
        assert!(!read(top).limits_permissions);
        let job = "on: push\npermissions:\n  contents: read\njobs:\n  a:\n    permissions:\n      \
                   contents: write\n";
        assert!(read(job).limits_permissions);
        let nobody_inherits = "on: push\npermissions:\n  contents: write\njobs:\n  a:\n    permissions:\n      \
                               contents: read\n";
        assert!(read(nobody_inherits).limits_permissions);
    }

    #[test]
    fn reads_the_ecosystems_of_dependabot() {
        let found = dependabot(
            b"version: 2\nupdates:\n  - package-ecosystem: cargo\n    directory: /\n  - package-ecosystem: \
              \"github-actions\"\n",
        )
        .unwrap();

        assert_eq!(
            found.into_iter().collect::<Vec<_>>(),
            ["cargo", "github-actions"]
        );
        assert_eq!(dependabot(b"version: 2\n"), None);
    }
}
