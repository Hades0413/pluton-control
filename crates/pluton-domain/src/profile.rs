//! La ficha de un repositorio, pedida al abrirla. No se guarda. Los textos llegan ya tapados.

use crate::graph::Commit;
use crate::time::Timestamp;

pub const MAX_LANGUAGES: usize = 6;
pub const RECENT_COMMITS: usize = 5;
pub const CONTRIBUTORS: usize = 5;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Language {
    /// Vacío: el resto junto.
    pub name: String,
    /// Décimas de porcentaje.
    pub tenths: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LatestVersion {
    pub tag: String,
    pub name: String,
    pub published_at: Option<Timestamp>,
    pub url: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Contributor {
    pub login: String,
    pub commits: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RepoProfile {
    pub description: Option<String>,
    pub topics: Vec<String>,
    pub license: Option<String>,
    pub languages: Vec<Language>,
    pub stars: u32,
    pub forks: u32,
    pub watchers: u32,
    pub size_kb: u64,
    pub created_at: Option<Timestamp>,
    pub pushed_at: Option<Timestamp>,
    pub latest_release: Option<LatestVersion>,
    pub recent_commits: Vec<Commit>,
    pub contributors: Vec<Contributor>,
    /// Alguna parte no se pudo leer.
    pub partial: bool,
}

/// Los lenguajes por bytes: los [`MAX_LANGUAGES`] mayores y el resto junto.
#[must_use]
pub fn languages(mut bytes: Vec<(String, u64)>) -> Vec<Language> {
    let total: u64 = bytes
        .iter()
        .fold(0, |sum, (_, size)| sum.saturating_add(*size));
    if total == 0 {
        return Vec::new();
    }
    bytes.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let rest = bytes
        .iter()
        .skip(MAX_LANGUAGES)
        .fold(0_u64, |sum, (_, size)| sum.saturating_add(*size));
    bytes.truncate(MAX_LANGUAGES);
    if rest > 0 {
        bytes.push((String::new(), rest));
    }
    let share = |size: u64| {
        let tenths = (u128::from(size) * 1000 + u128::from(total) / 2) / u128::from(total);
        u32::try_from(tenths).unwrap_or(1000)
    };
    bytes
        .into_iter()
        .map(|(name, size)| Language {
            name,
            tenths: share(size),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::languages;

    #[test]
    fn the_smaller_languages_go_together() {
        let sizes = (1..=8).map(|n| (format!("l{n}"), n * 100)).collect();
        let found = languages(sizes);

        assert_eq!(found.len(), 7);
        assert_eq!((found[0].name.as_str(), found[0].tenths), ("l8", 222));
        assert_eq!((found[6].name.as_str(), found[6].tenths), ("", 83));
        assert_eq!(languages(vec![("x".to_owned(), 0)]), []);
    }
}
