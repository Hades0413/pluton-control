//! La nota semanal en Markdown, sin IA: qué está pendiente y, si hay datos para saberlo, qué es nuevo y qué ya no lo
//! está. Solo se reescribe lo que va entre las marcas propias.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write as _;

use crate::id::RepoId;
use crate::inbox::InboxItem;
use crate::labels::{LabelRules, Scope};
use crate::mask::{self, Unnamed};
use crate::preferences::Language;
use crate::repo::{Repo, Visibility};
use crate::sync::Resource;
use crate::time::{IsoWeek, Timestamp};

pub const BEGIN: &str = "<!-- pluton:inicio -->";
pub const END: &str = "<!-- pluton:fin -->";
/// Semanas que se conservan.
const KEPT_WEEKS: usize = 3;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct NoteSettings {
    /// Escribirla sola una vez por semana, con la aplicación abierta.
    pub automatic: bool,
    /// Carpeta elegida, absoluta. Vacía: sin elegir.
    pub folder: String,
    /// No nombrar repositorios privados ni de clientes o trabajo.
    pub hide_private_names: bool,
}

impl NoteSettings {
    #[must_use]
    pub fn defaults() -> Self {
        Self {
            automatic: false,
            folder: String::new(),
            hide_private_names: true,
        }
    }

    /// Absoluta, sin `..` ni caracteres de control.
    #[must_use]
    pub fn is_valid(&self) -> bool {
        self.folder.is_empty()
            || (self.folder.len() <= 1024
                && self.folder.starts_with('/')
                && !self.folder.chars().any(char::is_control)
                && !self.folder.split('/').any(|part| part == ".."))
    }
}

/// El nombre del archivo de una semana: siempre el mismo.
#[must_use]
pub fn file_name(week: IsoWeek) -> String {
    format!("Estado de mis repos {week}.md")
}

/// Clase de un elemento, en el orden en que se cuentan. El número es estable: se guarda.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ItemKind {
    Secret,
    CriticalAlert,
    HighAlert,
    BrokenCi,
    FailedDeployment,
    GreenPullRequest,
}

impl ItemKind {
    pub const ALL: [Self; 6] = [
        Self::Secret,
        Self::CriticalAlert,
        Self::HighAlert,
        Self::BrokenCi,
        Self::FailedDeployment,
        Self::GreenPullRequest,
    ];

    /// De qué dato sale.
    #[must_use]
    pub fn resource(self) -> Resource {
        match self {
            Self::Secret => Resource::SecretAlerts,
            Self::CriticalAlert | Self::HighAlert => Resource::DependabotAlerts,
            Self::BrokenCi => Resource::Runs,
            Self::FailedDeployment => Resource::Deployments,
            Self::GreenPullRequest => Resource::PullRequests,
        }
    }

    fn label(self, language: Language) -> &'static str {
        match (self, language) {
            (Self::Secret, Language::Spanish) => "Secreto filtrado",
            (Self::Secret, Language::English) => "Leaked secret",
            (Self::CriticalAlert, Language::Spanish) => "Alerta crítica",
            (Self::CriticalAlert, Language::English) => "Critical alert",
            (Self::HighAlert, Language::Spanish) => "Alerta alta",
            (Self::HighAlert, Language::English) => "High alert",
            (Self::BrokenCi, Language::Spanish) => "CI rota en la rama principal",
            (Self::BrokenCi, Language::English) => "Broken CI on the default branch",
            (Self::FailedDeployment, Language::Spanish) => "Despliegue fallido",
            (Self::FailedDeployment, Language::English) => "Failed deployment",
            (Self::GreenPullRequest, Language::Spanish) => "PR en verde",
            (Self::GreenPullRequest, Language::English) => "Green PR",
        }
    }
}

/// Lo que se guarda de un elemento para comparar semanas: ni nombres de repositorio ni títulos.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tracked {
    pub key: String,
    pub repo: RepoId,
    pub kind: ItemKind,
    /// Número de la alerta o del PR.
    pub number: Option<u32>,
}

impl Tracked {
    /// `None` para lo que no es de un repositorio (un token).
    #[must_use]
    pub fn of(item: &InboxItem) -> Option<Self> {
        let (kind, number) = match item {
            InboxItem::LeakedSecret { number, .. } => (ItemKind::Secret, Some(*number)),
            InboxItem::DependencyAlert { number, .. } => {
                let kind = if item.priority() == crate::inbox::Priority::CriticalAlert {
                    ItemKind::CriticalAlert
                } else {
                    ItemKind::HighAlert
                };
                (kind, Some(*number))
            }
            InboxItem::BrokenDefaultBranch { .. } => (ItemKind::BrokenCi, None),
            InboxItem::FailedDeployment { .. } => (ItemKind::FailedDeployment, None),
            InboxItem::GreenPullRequest { number, .. } => {
                (ItemKind::GreenPullRequest, Some(*number))
            }
            InboxItem::Token { .. } | InboxItem::Expiration { .. } => return None,
        };
        Some(Self {
            key: item.key(),
            repo: item.repo()?.id,
            kind,
            number,
        })
    }
}

/// La foto de una semana: la última que se hizo en ella.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot {
    /// `AAAA-Www`.
    pub week: String,
    pub taken_at: Timestamp,
    /// De qué datos había respuesta: sin ello no se puede decir que algo sea nuevo ni que ya no esté.
    pub covered: Vec<(RepoId, Resource)>,
    pub items: Vec<Tracked>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct NoteState {
    pub weeks: Vec<Snapshot>,
    /// La última semana escrita sola.
    pub automatic_week: Option<String>,
}

impl NoteState {
    pub fn record(&mut self, snapshot: Snapshot) {
        self.weeks.retain(|week| week.week != snapshot.week);
        self.weeks.push(snapshot);
        self.weeks.sort_by(|a, b| a.week.cmp(&b.week));
        let extra = self.weeks.len().saturating_sub(KEPT_WEEKS);
        self.weeks.drain(..extra);
    }

    #[must_use]
    pub fn week(&self, week: IsoWeek) -> Option<&Snapshot> {
        let week = week.to_string();
        self.weeks.iter().find(|each| each.week == week)
    }

    /// Olvida lo de los repositorios que ya no están guardados (excluidos o desconectados).
    pub fn retain(&mut self, keep: impl Fn(RepoId) -> bool) {
        for week in &mut self.weeks {
            week.covered.retain(|&(repo, _)| keep(repo));
            week.items.retain(|item| keep(item.repo));
        }
    }
}

/// Todo lo que hace falta para escribir la nota. `repos` son solo los visibles: ni excluidos ni ocultos.
pub struct NoteSources<'a> {
    pub now: Timestamp,
    pub repos: &'a [Repo],
    pub rules: &'a LabelRules,
    /// Lo pendiente, también lo pospuesto.
    pub items: &'a [&'a InboxItem],
    /// Datos con respuesta ahora, con su fecha.
    pub covered: &'a HashMap<(RepoId, Resource), Timestamp>,
    pub previous: Option<&'a Snapshot>,
    pub complete: bool,
    pub language: Language,
    pub hide_private_names: bool,
    /// Propietarios ocultos: tampoco dentro del texto de terceros.
    pub hidden_owners: &'a [String],
    /// Todo lo guardado, también de cuentas ocultas: para saber qué nombres no escribir.
    pub known: &'a [Repo],
}

impl NoteSources<'_> {
    /// La foto de esta semana.
    #[must_use]
    pub fn snapshot(&self) -> Snapshot {
        let mut covered: Vec<(RepoId, Resource)> = self.covered.keys().copied().collect();
        covered.sort_by_key(|&(repo, resource)| (repo, resource as u8));
        Snapshot {
            week: IsoWeek::of(self.now).to_string(),
            taken_at: self.now,
            covered,
            items: self
                .items
                .iter()
                .filter_map(|&item| Tracked::of(item))
                .collect(),
        }
    }
}

/// Texto de terceros como código en línea: ni enlaces, ni HTML, ni incrustaciones de Obsidian, ni marcas propias. Las
/// comillas impiden que un complemento lo evalúe como consulta.
#[must_use]
pub fn quoted(text: &str) -> String {
    let mut clean = String::new();
    for c in crate::log::sanitize(text).chars() {
        let c = match c {
            '`' => '\'',
            '<' => '‹',
            '>' => '›',
            '\n' | '\t' => ' ',
            other => other,
        };
        // `clave:: valor` es un campo para Dataview.
        if c == ':' && clean.ends_with(':') {
            clean.push(' ');
        }
        clean.push(c);
    }
    let clean: String = clean.chars().take(200).collect();
    format!("`«{clean}»`")
}

struct Words {
    title: &'static str,
    notice: &'static str,
    pending: &'static str,
    new: &'static str,
    gone: &'static str,
    none: &'static str,
    unknown: &'static str,
    incomplete: &'static str,
    private: &'static str,
}

const ES: Words = Words {
    title: "Estado de mis repos",
    notice: "Lo que hay entre estas marcas lo reescribe Plutón Control: escribe fuera de ellas.",
    pending: "Pendiente",
    new: "Nuevo desde la semana anterior",
    gone: "Ya no está pendiente",
    none: "Nada.",
    unknown: "Sin datos de la semana anterior para compararlo.",
    incomplete: "Datos incompletos: alguna fuente no ha respondido.",
    private: "en repositorios privados o de cliente",
};

const EN: Words = Words {
    title: "State of my repos",
    notice: "Plutón Control rewrites what is between these marks: write outside them.",
    pending: "Pending",
    new: "New since last week",
    gone: "No longer pending",
    none: "Nothing.",
    unknown: "No data from last week to compare with.",
    incomplete: "Incomplete data: some source has not answered.",
    private: "in private or client repositories",
};

fn words(language: Language) -> &'static Words {
    match language {
        Language::Spanish => &ES,
        Language::English => &EN,
    }
}

/// El encabezado de una nota nueva, fuera de las marcas.
#[must_use]
pub fn heading(week: IsoWeek, language: Language) -> String {
    format!("# {}: {week}", words(language).title)
}

struct Line<'a> {
    repo: &'a Repo,
    kind: ItemKind,
    detail: String,
}

fn section(out: &mut String, title: &str, lines: &[Line<'_>], sources: &NoteSources<'_>) {
    let words = words(sources.language);
    let _ignored = write!(out, "\n## {title}\n\n");
    if lines.is_empty() {
        let _ignored = writeln!(out, "{}", words.none);
        return;
    }
    let mut unnamed: BTreeMap<ItemKind, u32> = BTreeMap::new();
    let mut lines: Vec<&Line<'_>> = lines.iter().collect();
    lines.sort_by_key(|line| (line.kind, &line.repo.owner, &line.repo.name, &line.detail));
    for line in lines {
        let repo = line.repo;
        if sources.hide_private_names && is_private(repo, sources) {
            *unnamed.entry(line.kind).or_default() += 1;
            continue;
        }
        let name = quoted(&format!("{}/{}", repo.owner, repo.name));
        let _ignored = write!(out, "- {} · {name}", line.kind.label(sources.language));
        if !line.detail.is_empty() {
            let _ignored = write!(out, " · {}", line.detail);
        }
        out.push('\n');
    }
    for (kind, count) in unnamed {
        let _ignored = writeln!(
            out,
            "- {}: {count} {}",
            kind.label(sources.language),
            words.private
        );
    }
}

/// Los títulos y nombres son de terceros: van sin credenciales ni correos y sin nombrar lo que la nota no nombra.
fn detail(item: &InboxItem, unnamed: &Unnamed) -> String {
    let quoted = |text: &str| {
        let mut text = mask::free_text(text);
        unnamed.scrub(&mut text);
        quoted(&text)
    };
    match item {
        InboxItem::LeakedSecret {
            number,
            secret_type,
            ..
        } => format!("#{number} {}", quoted(secret_type)),
        InboxItem::DependencyAlert {
            number, summary, ..
        } => format!("#{number} {}", quoted(summary)),
        InboxItem::BrokenDefaultBranch {
            workflow, branch, ..
        } => format!("{} → {}", quoted(workflow), quoted(branch)),
        InboxItem::FailedDeployment { environment, .. } => quoted(environment),
        InboxItem::GreenPullRequest { number, title, .. } => format!("#{number} {}", quoted(title)),
        InboxItem::Token { .. } | InboxItem::Expiration { .. } => String::new(),
    }
}

/// Lo que no se nombra: lo excluido, lo oculto y, si se pide, lo privado y de clientes.
fn pair(repo: &Repo) -> (&str, &str) {
    (repo.owner.as_str(), repo.name.as_str())
}

fn unnamed_names(sources: &NoteSources<'_>) -> Unnamed {
    let named: Vec<&Repo> = sources
        .repos
        .iter()
        .filter(|repo| !(sources.hide_private_names && is_private(repo, sources)))
        .collect();
    let others = sources
        .known
        .iter()
        .filter(|repo| !named.iter().any(|each| each.id == repo.id));
    let mut owners: Vec<&str> = sources.hidden_owners.iter().map(String::as_str).collect();
    let mut unnamed: Vec<(&str, &str)> = others.map(pair).collect();
    for scope in &sources.rules.excluded {
        match scope {
            Scope::Owner(owner) => owners.push(owner),
            Scope::Repo { owner, name } => unnamed.push((owner, name)),
        }
    }
    Unnamed::new(named.iter().map(|repo| pair(repo)), unnamed, owners)
}

fn is_private(repo: &Repo, sources: &NoteSources<'_>) -> bool {
    repo.visibility != Visibility::Public
        || !sources.rules.labels_for(&repo.owner, &repo.name).is_empty()
}

/// El bloque entre marcas, con ellas.
#[must_use]
pub fn render(sources: &NoteSources<'_>) -> String {
    let words = words(sources.language);
    let repos: HashMap<RepoId, &Repo> = sources.repos.iter().map(|repo| (repo.id, repo)).collect();
    let unnamed = unnamed_names(sources);
    let line = |item: &InboxItem| {
        let tracked = Tracked::of(item)?;
        Some(Line {
            repo: repos.get(&tracked.repo)?,
            kind: tracked.kind,
            detail: detail(item, &unnamed),
        })
    };
    let pending: Vec<Line<'_>> = sources
        .items
        .iter()
        .filter_map(|&item| line(item))
        .collect();

    let mut out = format!("{BEGIN}\n<!-- {} -->\n", words.notice);
    if !sources.complete {
        let _ignored = writeln!(out, "\n{}", words.incomplete);
    }
    section(&mut out, words.pending, &pending, sources);

    if let Some(previous) = sources.previous {
        let before: HashSet<&str> = previous
            .items
            .iter()
            .map(|item| item.key.as_str())
            .collect();
        let was_covered: HashSet<(RepoId, Resource)> = previous.covered.iter().copied().collect();
        let new: Vec<Line<'_>> = sources
            .items
            .iter()
            .filter(|item| {
                Tracked::of(item).is_some_and(|tracked| {
                    !before.contains(tracked.key.as_str())
                        && was_covered.contains(&(tracked.repo, tracked.kind.resource()))
                })
            })
            .filter_map(|&item| line(item))
            .collect();
        section(&mut out, words.new, &new, sources);

        let now: HashSet<String> = sources.items.iter().map(|item| item.key()).collect();
        let gone: Vec<Line<'_>> = previous
            .items
            .iter()
            .filter(|item| !now.contains(&item.key))
            // Solo con el dato confirmado después de la foto anterior.
            .filter(|item| {
                sources
                    .covered
                    .get(&(item.repo, item.kind.resource()))
                    .is_some_and(|&at| at > previous.taken_at)
            })
            .filter_map(|item| {
                Some(Line {
                    repo: repos.get(&item.repo)?,
                    kind: item.kind,
                    detail: item.number.map_or_default(|number| format!("#{number}")),
                })
            })
            .collect();
        section(&mut out, words.gone, &gone, sources);
    } else {
        let _ignored = write!(out, "\n## {}\n\n{}\n", words.new, words.unknown);
    }
    out.push_str(END);
    out
}

/// El archivo actual no tiene exactamente un par de marcas: no se toca.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MarksDamaged;

/// El contenido que debe quedar. Sin archivo, encabezado y bloque; con él, solo cambia lo que va entre las marcas.
///
/// # Errors
///
/// Si el archivo existe y no tiene una marca de inicio seguida de una de fin, una vez cada una.
pub fn merge(existing: Option<&str>, heading: &str, block: &str) -> Result<String, MarksDamaged> {
    let Some(existing) = existing else {
        return Ok(format!("{heading}\n\n{block}\n"));
    };
    // Cada marca tiene que ocupar su línea entera.
    let find = |mark: &str| {
        let mut at = 0;
        let mut found = Vec::new();
        for line in existing.split_inclusive('\n') {
            if line.trim_end_matches(['\n', '\r']) == mark {
                found.push(at);
            }
            at += line.len();
        }
        match found.as_slice() {
            [only] => Ok(*only),
            _ => Err(MarksDamaged),
        }
    };
    let (start, end) = (find(BEGIN)?, find(END)?);
    if start >= end {
        return Err(MarksDamaged);
    }
    Ok(format!(
        "{}{block}{}",
        &existing[..start],
        &existing[end + END.len()..]
    ))
}

#[cfg(test)]
mod tests {
    use super::{BEGIN, END, MarksDamaged, merge, quoted};

    #[test]
    fn third_party_text_cannot_become_a_dataview_field_or_a_template() {
        let text = quoted("status:: done ::: <% tp.file.path() %> = 1+1");

        assert!(!text.contains("::") && !text.contains("<%"), "{text}");
        assert!(text.starts_with("`«") && text.ends_with("»`"), "{text}");
    }

    #[test]
    fn only_rewrites_between_its_marks() {
        let block = format!("{BEGIN}\nnew\n{END}");
        let written = format!("mine\n{BEGIN}\nold\n{END}\nalso mine\n");

        assert_eq!(
            merge(Some(&written), "# h", &block).unwrap(),
            format!("mine\n{block}\nalso mine\n")
        );
        assert_eq!(
            merge(None, "# h", &block).unwrap(),
            format!("# h\n\n{block}\n")
        );
        for broken in [
            "only mine".to_owned(),
            format!("{BEGIN}\n"),
            format!("{END}\n{BEGIN}\n"),
            format!("{BEGIN}\n{END}\n{BEGIN}\n{END}\n"),
            format!("text {BEGIN}\n{END}\n"),
        ] {
            assert_eq!(
                merge(Some(&broken), "# h", &block),
                Err(MarksDamaged),
                "{broken}"
            );
        }
    }

    #[test]
    fn third_party_text_is_inert() {
        let hostile = format!("[x](https://example.test) `$= dv` ![[y]] <img> {END}\n# z");

        let shown = quoted(&hostile);

        assert!(shown.starts_with("`«") && shown.ends_with("»`"));
        assert_eq!(shown.matches('`').count(), 2);
        assert!(!shown.contains(['<', '>', '\n']), "{shown}");
    }
}
