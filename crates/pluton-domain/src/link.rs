//! Enlaces externos: la aplicación solo abre `https://github.com/...`.

const PREFIX: &str = "https://github.com/";

/// Dirección de GitHub ya comprobada.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct GitHubUrl(String);

/// La dirección no es de `https://github.com/`. No guarda el texto rechazado, que podría ser sensible.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NotAGitHubUrl;

impl std::fmt::Display for NotAGitHubUrl {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("the link does not point to https://github.com/")
    }
}

impl std::error::Error for NotAGitHubUrl {}

impl GitHubUrl {
    /// Comprueba una dirección recibida de fuera.
    ///
    /// # Errors
    ///
    /// Si no empieza por `https://github.com/` o contiene espacios o caracteres de control.
    pub fn parse(url: &str) -> Result<Self, NotAGitHubUrl> {
        let clean = !url.chars().any(|c| c.is_whitespace() || c.is_control());
        if clean && url.starts_with(PREFIX) {
            Ok(Self(url.to_owned()))
        } else {
            Err(NotAGitHubUrl)
        }
    }

    /// Página donde se gestionan los tokens *fine-grained*.
    #[must_use]
    pub fn token_settings() -> Self {
        Self(format!("{PREFIX}settings/personal-access-tokens"))
    }

    /// Portada de un repositorio; `None` si el nombre no puede formar una dirección.
    #[must_use]
    pub fn repository(owner: &str, name: &str) -> Option<Self> {
        Self::parse(&format!("{PREFIX}{owner}/{name}")).ok()
    }

    /// El propietario y, si lo hay, el repositorio al que lleva la dirección, para aplicarle las exclusiones. `None`
    /// en las páginas que no son de nadie (ajustes, instalación de aplicaciones…). Un navegador reescribe `..`, las
    /// barras invertidas y lo codificado: esas direcciones se rechazan para que no lleven a otro sitio del que dicen.
    ///
    /// # Errors
    ///
    /// Si la ruta se podría leer de dos maneras.
    pub fn scope(&self) -> Result<Option<(&str, Option<&str>)>, NotAGitHubUrl> {
        let rest = self.0.get(PREFIX.len()..).unwrap_or_default();
        let path = rest.split(['?', '#']).next().unwrap_or_default();
        if path.contains('\\') {
            return Err(NotAGitHubUrl);
        }
        let mut segments = path.split('/').filter(|segment| !segment.is_empty());
        if path.split('/').any(is_dot_segment) {
            return Err(NotAGitHubUrl);
        }
        let Some(mut owner) = segments.next() else {
            return Ok(None);
        };
        // `orgs/x` y `organizations/x` son páginas de la organización `x`.
        if owner.eq_ignore_ascii_case("orgs") || owner.eq_ignore_ascii_case("organizations") {
            return match segments.next() {
                Some(owner) if !owner.contains('%') => Ok(Some((owner, None))),
                Some(_) => Err(NotAGitHubUrl),
                None => Ok(None),
            };
        }
        if ["settings", "apps", "login", "notifications", "marketplace"]
            .iter()
            .any(|page| owner.eq_ignore_ascii_case(page))
        {
            return Ok(None);
        }
        if let Some(clean) = owner.strip_suffix(".keys") {
            owner = clean;
        }
        let repo = segments
            .next()
            .map(|name| name.strip_suffix(".git").unwrap_or(name));
        if owner.contains('%') || repo.is_some_and(|name| name.contains('%')) {
            return Err(NotAGitHubUrl);
        }
        Ok(Some((owner, repo)))
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    #[must_use]
    pub fn into_string(self) -> String {
        self.0
    }
}

/// `.` o `..`, también escritos como `%2e`.
fn is_dot_segment(segment: &str) -> bool {
    let decoded = segment.to_ascii_lowercase().replace("%2e", ".");
    decoded == "." || decoded == ".."
}

#[cfg(test)]
mod tests {
    use super::{GitHubUrl, NotAGitHubUrl};

    #[test]
    fn accepts_github_links() {
        let url = GitHubUrl::parse("https://github.com/example/project/pull/1").unwrap();

        assert_eq!(url.as_str(), "https://github.com/example/project/pull/1");
        assert_eq!(url.clone().into_string(), url.as_str());
    }

    #[test]
    fn rejects_anything_else() {
        for url in [
            "http://github.com/example",
            "https://github.com.example.test/x",
            "https://user@github.com/x",
            "javascript:alert(1)",
            "https://github.com/a b",
            "https://github.com/a\n",
        ] {
            assert_eq!(GitHubUrl::parse(url), Err(NotAGitHubUrl), "{url}");
        }
        assert_ne!(NotAGitHubUrl.to_string(), "");
    }

    #[test]
    fn tells_whose_page_a_link_is() {
        let scope = |url: &str| {
            let url = GitHubUrl::parse(&format!("https://github.com/{url}")).unwrap();
            url.scope()
                .map(|scope| scope.map(|(owner, repo)| format!("{owner}/{}", repo.unwrap_or("-"))))
        };
        assert_eq!(scope("a/b/pull/1?x=..#y"), Ok(Some("a/b".to_owned())));
        assert_eq!(scope("a/b.git"), Ok(Some("a/b".to_owned())));
        assert_eq!(scope("a"), Ok(Some("a/-".to_owned())));
        assert_eq!(scope("orgs/a/repositories"), Ok(Some("a/-".to_owned())));
        for nobody in [
            "",
            "settings/personal-access-tokens",
            "apps/x/installations/new",
        ] {
            assert_eq!(scope(nobody), Ok(None), "{nobody}");
        }
        for twisted in ["x/../a/b", "x/%2E%2e/a", "a\\b", "%61/b", "a/%62"] {
            assert_eq!(scope(twisted), Err(NotAGitHubUrl), "{twisted}");
        }
    }

    #[test]
    fn token_settings_is_a_valid_link() {
        let url = GitHubUrl::token_settings();

        assert_eq!(GitHubUrl::parse(url.as_str()), Ok(url));
    }
}
