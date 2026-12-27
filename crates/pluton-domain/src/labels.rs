//! Etiquetas y lista de exclusión, por propietario o por repositorio.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Label {
    Work,
    Client,
}

/// A qué se aplica una etiqueta o una exclusión.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Scope {
    Owner(String),
    Repo { owner: String, name: String },
}

impl Scope {
    /// GitHub no distingue mayúsculas en propietarios ni en repositorios.
    #[must_use]
    pub fn covers(&self, owner: &str, name: &str) -> bool {
        match self {
            Self::Owner(scoped) => scoped.eq_ignore_ascii_case(owner),
            Self::Repo {
                owner: scoped_owner,
                name: scoped_name,
            } => scoped_owner.eq_ignore_ascii_case(owner) && scoped_name.eq_ignore_ascii_case(name),
        }
    }
}

/// Qué implican las etiquetas. Sin etiquetas, las escrituras tampoco existen en el MVP.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LabelPolicy {
    pub read_only: bool,
    /// Exclusión de la IA por defecto.
    pub ai_excluded: bool,
    /// Ninguna acción de escritura salvo activación explícita.
    pub writes_need_opt_in: bool,
}

impl LabelPolicy {
    #[must_use]
    pub fn for_labels(labels: &[Label]) -> Self {
        // `work` y `client` implican lo mismo.
        let restricted = !labels.is_empty();
        Self {
            read_only: restricted,
            ai_excluded: restricted,
            writes_need_opt_in: restricted,
        }
    }
}

/// Contenido de `labels.toml`, ya interpretado.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LabelRules {
    pub labels: Vec<(Scope, Label)>,
    pub excluded: Vec<Scope>,
}

impl LabelRules {
    /// Etiquetas de un repositorio, sin repetir y en orden estable.
    #[must_use]
    pub fn labels_for(&self, owner: &str, name: &str) -> Vec<Label> {
        let mut found: Vec<Label> = self
            .labels
            .iter()
            .filter(|(scope, _)| scope.covers(owner, name))
            .map(|&(_, label)| label)
            .collect();
        found.sort_unstable();
        found.dedup();
        found
    }

    /// Un repositorio excluido no se muestra ni se consulta.
    #[must_use]
    pub fn is_excluded(&self, owner: &str, name: &str) -> bool {
        self.excluded.iter().any(|scope| scope.covers(owner, name))
    }

    /// El propietario entero está excluido.
    #[must_use]
    pub fn is_owner_excluded(&self, owner: &str) -> bool {
        self.excluded.iter().any(
            |scope| matches!(scope, Scope::Owner(scoped) if scoped.eq_ignore_ascii_case(owner)),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{Label, LabelPolicy, LabelRules, Scope};

    fn repo(owner: &str, name: &str) -> Scope {
        Scope::Repo {
            owner: owner.to_owned(),
            name: name.to_owned(),
        }
    }

    #[test]
    fn labels_come_from_owner_and_repo_without_duplicates() {
        let rules = LabelRules {
            labels: vec![
                (repo("example-org", "tool"), Label::Client),
                (Scope::Owner("Example-Org".to_owned()), Label::Work),
                (repo("example-org", "tool"), Label::Work),
            ],
            excluded: vec![],
        };

        assert_eq!(
            rules.labels_for("example-org", "TOOL"),
            [Label::Work, Label::Client]
        );
        assert_eq!(rules.labels_for("example-org", "other"), [Label::Work]);
        assert_eq!(rules.labels_for("someone", "tool"), []);
    }

    #[test]
    fn both_labels_imply_the_same_restrictions() {
        for label in [Label::Work, Label::Client] {
            let policy = LabelPolicy::for_labels(&[label]);

            assert!(policy.read_only && policy.ai_excluded && policy.writes_need_opt_in);
        }
        assert_eq!(LabelPolicy::for_labels(&[]), LabelPolicy::default());
    }

    #[test]
    fn excludes_by_owner_or_repo() {
        let rules = LabelRules {
            labels: vec![],
            excluded: vec![
                Scope::Owner("hidden".to_owned()),
                repo("shown", "secret-lab"),
            ],
        };

        assert!(rules.is_excluded("Hidden", "anything"));
        assert!(rules.is_excluded("shown", "secret-lab"));
        assert!(!rules.is_excluded("shown", "other"));
        assert!(!rules.is_excluded("other", "secret-lab"));
        assert!(rules.is_owner_excluded("HIDDEN"));
        assert!(!rules.is_owner_excluded("shown"));
    }
}
