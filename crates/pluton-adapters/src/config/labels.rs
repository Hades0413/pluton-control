//! `labels.toml`. Estricto a propósito: una clave mal escrita que se ignorase dejaría sin efecto una exclusión.

use pluton_domain::account::is_owner_name;
use pluton_domain::config::{ConfigFile, ConfigProblem, ProblemKind};
use pluton_domain::labels::{Label, LabelRules, Scope};
use toml_edit::{Document, Item, Value};

use super::line_of;

pub const TEMPLATE: &str = r#"# Etiquetas y exclusiones de Plutón Control. Contiene nombres privados: no lo subas a un repositorio público.
# Si este archivo tiene un error, no se consulta ni se muestra ningún repositorio hasta corregirlo.
#
# Lo excluido no se muestra ni se consulta. Va antes de [labels].
# exclude = ["example-owner", "example-org/example-repo"]
#
# Etiquetas "work" (trabajo) o "client" (cliente), por propietario o por repositorio.
# [labels]
# "example-org" = ["work"]
# "example-org/example-repo" = ["client"]
"#;

const MAX_REPO_NAME: usize = 100;

struct Source<'a>(&'a str);

impl Source<'_> {
    fn problem(
        &self,
        kind: ProblemKind,
        offset: Option<usize>,
        key: Option<&str>,
    ) -> ConfigProblem {
        ConfigProblem {
            file: ConfigFile::Labels,
            kind,
            line: offset.map(|offset| line_of(self.0, offset)),
            key: key.map(str::to_owned),
        }
    }
}

fn scope(text: &str) -> Option<Scope> {
    let Some((owner, name)) = text.split_once('/') else {
        return is_owner_name(text).then(|| Scope::Owner(text.to_owned()));
    };
    let valid_name = !name.is_empty()
        && name.len() <= MAX_REPO_NAME
        && !matches!(name, "." | "..")
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'));
    (is_owner_name(owner) && valid_name).then(|| Scope::Repo {
        owner: owner.to_owned(),
        name: name.to_owned(),
    })
}

pub fn parse(text: &str) -> Result<LabelRules, ConfigProblem> {
    let source = Source(text);
    let document = Document::parse(text).map_err(|error| {
        source.problem(
            ProblemKind::Syntax,
            error.span().map(|span| span.start),
            None,
        )
    })?;
    let mut rules = LabelRules::default();
    let root = document.as_table();
    for (name, item) in root {
        let at = root
            .key(name)
            .and_then(toml_edit::Key::span)
            .map(|span| span.start);
        let invalid = |key: &str, offset: Option<usize>| {
            source.problem(ProblemKind::InvalidValue, offset.or(at), Some(key))
        };
        match name {
            "exclude" => {
                let list = item.as_array().ok_or_else(|| invalid(name, None))?;
                for value in list {
                    let start = value.span().map(|span| span.start);
                    let found = value.as_str().and_then(scope);
                    rules
                        .excluded
                        .push(found.ok_or_else(|| invalid(name, start))?);
                }
            }
            "labels" => {
                let entries = item.as_table_like().ok_or_else(|| invalid(name, None))?;
                for (target, labels) in entries.iter() {
                    let start = entries
                        .get_key_value(target)
                        .and_then(|(key, item)| key.span().or_else(|| item.span()))
                        .map(|span| span.start);
                    let found = scope(target).ok_or_else(|| invalid(target, start))?;
                    for label in labels_of(labels).ok_or_else(|| invalid(target, start))? {
                        rules.labels.push((found.clone(), label));
                    }
                }
            }
            _ => return Err(source.problem(ProblemKind::UnknownKey, at, Some(name))),
        }
    }
    Ok(rules)
}

/// Una lista no vacía de etiquetas conocidas.
fn labels_of(item: &Item) -> Option<Vec<Label>> {
    let list = item.as_array().filter(|list| !list.is_empty())?;
    list.iter()
        .map(
            |value| match value.as_str().map(str::to_ascii_lowercase)?.as_str() {
                "work" => Some(Label::Work),
                "client" => Some(Label::Client),
                _ => None,
            },
        )
        .collect::<Option<_>>()
        .filter(|_| list.iter().all(Value::is_str))
}
