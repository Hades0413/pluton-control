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

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    #[must_use]
    pub fn into_string(self) -> String {
        self.0
    }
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
    fn token_settings_is_a_valid_link() {
        let url = GitHubUrl::token_settings();

        assert_eq!(GitHubUrl::parse(url.as_str()), Ok(url));
    }
}
