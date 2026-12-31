//! Comparar versiones y saber si una cae en el tramo que afecta un aviso, con las reglas de cada ecosistema. Lo que no
//! se entiende no se da por seguro: es `None`, y el informe queda como incompleto.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};

use super::review::{Advisory, Package, PackageEcosystem, Vulnerability};

/// Más larga no es una versión.
const MAX_VERSION: usize = 100;

/// Un tramo de una versión: los textos van antes que los números.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Part {
    Text(String),
    Number(u64),
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Pep440 {
    epoch: u64,
    release: Vec<u64>,
    /// 0 solo `.dev`, 1 `a`, 2 `b`, 3 `rc`, 4 sin preliminar.
    pre: (u8, u64),
    /// 0 sin `.post`.
    post: u64,
    /// `(0, n)` en desarrollo, `(1, 0)` si no.
    dev: (u8, u64),
}

/// Sin los ceros finales: `1.0` es `1.0.0`.
fn numbers(text: &str) -> Option<Vec<u64>> {
    let mut numbers = text
        .split('.')
        .map(|part| {
            let digits = !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
            digits.then(|| part.parse().ok()).flatten()
        })
        .collect::<Option<Vec<u64>>>()?;
    while numbers.last() == Some(&0) {
        numbers.pop();
    }
    Some(numbers)
}

/// El número que va al principio y lo que sigue; sin número, 0.
fn leading(text: &str) -> Option<(u64, &str)> {
    let end = text
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(text.len());
    let number = if end == 0 {
        0
    } else {
        text[..end].parse().ok()?
    };
    Some((number, &text[end..]))
}

fn pep440(text: &str) -> Option<Pep440> {
    let text = text.to_ascii_lowercase();
    // La etiqueta local no cambia en qué tramo cae.
    let text = text.split('+').next().unwrap_or_default();
    let (epoch, text) = match text.split_once('!') {
        Some((epoch, rest)) => (epoch.parse().ok()?, rest),
        None => (0, text),
    };
    let end = text
        .find(|c: char| !(c.is_ascii_digit() || c == '.'))
        .unwrap_or(text.len());
    let release = numbers(text[..end].trim_end_matches('.'))?;
    if end == 0 {
        return None;
    }
    let mut rest = &text[end..];
    let (mut pre, mut post, mut dev) = (None, None, None);
    let separator = ['.', '-', '_'];
    while !rest.is_empty() {
        let bare = rest.trim_start_matches(separator);
        let word = bare
            .find(|c: char| !c.is_ascii_alphabetic())
            .unwrap_or(bare.len());
        let (word, tail) = bare.split_at(word);
        let (number, tail) = leading(tail.trim_start_matches(separator))?;
        let slot = match word {
            "a" | "alpha" => pre.replace((1, number)).is_some(),
            "b" | "beta" => pre.replace((2, number)).is_some(),
            "c" | "rc" | "pre" | "preview" => pre.replace((3, number)).is_some(),
            "post" | "rev" | "r" => post.replace(number.checked_add(1)?).is_some(),
            // `1.0-1` es `1.0.post1`.
            "" if rest.starts_with('-') && rest.len() > 1 => {
                post.replace(number.checked_add(1)?).is_some()
            }
            "dev" => dev.replace(number).is_some(),
            _ => return None,
        };
        if slot || tail.len() == rest.len() {
            return None;
        }
        rest = tail;
    }
    let pre = pre.unwrap_or(if post.is_none() && dev.is_some() {
        (0, 0)
    } else {
        (4, 0)
    });
    Some(Pep440 {
        epoch,
        release,
        pre,
        post: post.unwrap_or(0),
        dev: dev.map_or((1, 0), |dev| (0, dev)),
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Semantic {
    release: Vec<u64>,
    /// `None`: la versión definitiva.
    pre: Option<Vec<Part>>,
}

impl Ord for Semantic {
    fn cmp(&self, other: &Self) -> Ordering {
        self.release
            .cmp(&other.release)
            .then_with(|| match (&self.pre, &other.pre) {
                (None, None) => Ordering::Equal,
                (None, Some(_)) => Ordering::Greater,
                (Some(_), None) => Ordering::Less,
                (Some(a), Some(b)) => {
                    // En semver los números van antes que los textos.
                    let key = |part: &Part| match part {
                        Part::Number(n) => (0, *n, String::new()),
                        Part::Text(t) => (1, 0, t.clone()),
                    };
                    a.iter().map(key).cmp(b.iter().map(key))
                }
            })
    }
}

impl PartialOrd for Semantic {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

fn semantic(text: &str, fold: bool) -> Option<Semantic> {
    // Los metadatos (`+incompatible`, `+build.1`) no ordenan.
    let text = text.split('+').next().unwrap_or_default();
    let (release, pre) = match text.split_once('-') {
        Some((release, pre)) => (release, Some(pre)),
        None => (text, None),
    };
    if release.is_empty() {
        return None;
    }
    let release = numbers(release)?;
    let pre = match pre {
        None => None,
        Some(pre) => Some(
            pre.split('.')
                .map(|part| {
                    let valid = !part.is_empty()
                        && part.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
                    valid.then(|| match part.parse() {
                        Ok(number) => Part::Number(number),
                        Err(_) if fold => Part::Text(part.to_ascii_lowercase()),
                        Err(_) => Part::Text(part.to_owned()),
                    })
                })
                .collect::<Option<Vec<_>>>()?,
        ),
    };
    Some(Semantic { release, pre })
}

/// Composer: `dev` < `alpha` < `beta` < `RC` < definitiva < `patch`.
fn composer(text: &str) -> Option<(Vec<u64>, u8, u64)> {
    let text = text.to_ascii_lowercase();
    let text = text.split('+').next().unwrap_or_default();
    let end = text
        .find(|c: char| !(c.is_ascii_digit() || c == '.'))
        .unwrap_or(text.len());
    if end == 0 {
        return None;
    }
    let release = numbers(text[..end].trim_end_matches('.'))?;
    let suffix = text[end..].trim_start_matches(['-', '_', '.']);
    if suffix.is_empty() {
        return Some((release, 4, 0));
    }
    let word = suffix
        .find(|c: char| !c.is_ascii_alphabetic())
        .unwrap_or(suffix.len());
    let rank = match &suffix[..word] {
        "dev" => 0,
        "a" | "alpha" => 1,
        "b" | "beta" => 2,
        "rc" => 3,
        "stable" => 4,
        "p" | "pl" | "patch" => 5,
        _ => return None,
    };
    let (number, rest) = leading(suffix[word..].trim_start_matches(['-', '_', '.']))?;
    rest.is_empty().then_some((release, rank, number))
}

/// `RubyGems`: tramos de números y de letras; con letras es preliminar.
fn gem(text: &str) -> Option<Vec<Part>> {
    let text = text.replace('-', ".pre.");
    let mut parts = Vec::new();
    for piece in text.split('.') {
        if piece.is_empty() {
            return None;
        }
        let mut rest = piece;
        while let Some(first) = rest.chars().next() {
            if !first.is_ascii_alphanumeric() {
                return None;
            }
            let digits = first.is_ascii_digit();
            let end = rest
                .find(|c: char| c.is_ascii_digit() != digits || !c.is_ascii_alphanumeric())
                .unwrap_or(rest.len());
            parts.push(if digits {
                Part::Number(rest[..end].parse().ok()?)
            } else {
                Part::Text(rest[..end].to_owned())
            });
            rest = &rest[end..];
        }
    }
    matches!(parts.first(), Some(Part::Number(_))).then_some(parts)
}

fn gem_order(a: &[Part], b: &[Part]) -> Ordering {
    let zero = Part::Number(0);
    (0..a.len().max(b.len()))
        .map(|at| a.get(at).unwrap_or(&zero).cmp(b.get(at).unwrap_or(&zero)))
        .find(|order| order.is_ne())
        .unwrap_or(Ordering::Equal)
}

/// `None` si alguna de las dos no se entiende.
#[must_use]
pub fn compare(ecosystem: PackageEcosystem, a: &str, b: &str) -> Option<Ordering> {
    use PackageEcosystem as E;
    let clean = |text: &str| {
        let text = text.trim();
        let text = text.strip_prefix(['v', 'V']).unwrap_or(text);
        (!text.is_empty() && text.len() <= MAX_VERSION).then(|| text.to_owned())
    };
    let (a, b) = (clean(a)?, clean(b)?);
    Some(match ecosystem {
        E::Pip => pep440(&a)?.cmp(&pep440(&b)?),
        E::Composer => composer(&a)?.cmp(&composer(&b)?),
        E::Rubygems => gem_order(&gem(&a)?, &gem(&b)?),
        E::Nuget => semantic(&a, true)?.cmp(&semantic(&b, true)?),
        E::Npm | E::Rust | E::Go | E::Pub => semantic(&a, false)?.cmp(&semantic(&b, false)?),
    })
}

/// Si `version` cumple todas las condiciones de `range` (`>= 1.0.0, < 1.2.3`).
#[must_use]
pub fn in_range(ecosystem: PackageEcosystem, version: &str, range: &str) -> Option<bool> {
    let mut inside = true;
    for condition in range.split(',') {
        let condition = condition.trim();
        let (operator, bound) = [">=", "<=", "==", ">", "<", "="]
            .into_iter()
            .find_map(|operator| Some((operator, condition.strip_prefix(operator)?)))?;
        let order = compare(ecosystem, version, bound)?;
        inside &= match operator {
            ">=" => order.is_ge(),
            "<=" => order.is_le(),
            ">" => order.is_gt(),
            "<" => order.is_lt(),
            _ => order.is_eq(),
        };
    }
    Some(inside)
}

/// El nombre como lo compara su registro: pip no distingue mayúsculas ni `-`, `_` y `.`.
#[must_use]
pub fn canonical(ecosystem: PackageEcosystem, name: &str) -> String {
    match ecosystem {
        PackageEcosystem::Pip => name
            .to_ascii_lowercase()
            .split(['-', '_', '.'])
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join("-"),
        PackageEcosystem::Composer | PackageEcosystem::Nuget => name.to_ascii_lowercase(),
        _ => name.to_owned(),
    }
}

/// Cruza lo declarado con los avisos. Las más graves primero; `false` si alguna versión o tramo no se ha entendido.
#[must_use]
pub fn vulnerabilities(
    declared: &BTreeMap<Package, BTreeSet<String>>,
    advisories: &[Advisory],
) -> (Vec<Vulnerability>, bool) {
    let mut by_name: BTreeMap<(PackageEcosystem, String), Vec<&Package>> = BTreeMap::new();
    for package in declared.keys() {
        by_name
            .entry((
                package.ecosystem,
                canonical(package.ecosystem, &package.name),
            ))
            .or_default()
            .push(package);
    }
    let mut complete = true;
    let mut found: BTreeMap<(&Package, &str), Vulnerability> = BTreeMap::new();
    for advisory in advisories {
        for affected in &advisory.affected {
            let name = canonical(affected.ecosystem, &affected.name);
            let Some(packages) = by_name.get(&(affected.ecosystem, name)) else {
                continue;
            };
            for package in packages {
                match in_range(affected.ecosystem, &package.version, &affected.range) {
                    Some(false) => {}
                    None => complete = false,
                    Some(true) => {
                        let entry = found
                            .entry((package, advisory.ghsa.as_str()))
                            .or_insert_with(|| Vulnerability {
                                package: (*package).clone(),
                                paths: declared[*package].iter().cloned().collect(),
                                ghsa: advisory.ghsa.clone(),
                                cve: advisory.cve.clone(),
                                severity: advisory.severity,
                                summary: advisory.summary.clone(),
                                url: advisory.url.clone(),
                                malware: advisory.malware,
                                fixed: affected.fixed.clone(),
                            });
                        entry.malware |= advisory.malware;
                    }
                }
            }
        }
    }
    let mut found: Vec<_> = found.into_values().collect();
    found.sort_by(|a, b| {
        b.malware
            .cmp(&a.malware)
            .then_with(|| b.severity.cmp(&a.severity))
            .then_with(|| a.package.cmp(&b.package))
            .then_with(|| a.ghsa.cmp(&b.ghsa))
    });
    (found, complete)
}

#[cfg(test)]
mod tests {
    use std::cmp::Ordering;

    use super::{compare, in_range};
    use crate::git::review::PackageEcosystem as E;

    /// Cada lista va de menor a mayor.
    #[test]
    fn versions_order_as_each_registry_does() {
        for (ecosystem, ordered) in [
            (
                E::Npm,
                &[
                    "1.0.0-alpha",
                    "1.0.0-alpha.1",
                    "1.0.0-alpha.beta",
                    "1.0.0-beta.2",
                    "1.0.0-beta.11",
                    "1.0.0-rc.1",
                    "1.0.0",
                    "1.0.1",
                    "1.10.0",
                    "2.0.0",
                ][..],
            ),
            (E::Rust, &["0.9.9", "0.10.0", "1.0.0-rc.1", "1.0.0"]),
            (
                E::Go,
                &[
                    "v0.0.0-20230101000000-abcdefabcdef",
                    "v0.0.0-20240101000000-abcdefabcdef",
                    "v0.1.0",
                    "v2.0.0+incompatible",
                    "v2.0.1",
                ],
            ),
            (
                E::Pip,
                &[
                    "1.0.dev0",
                    "1.0a1.dev1",
                    "1.0a1",
                    "1.0b2",
                    "1.0rc1",
                    "1.0",
                    "1.0.post1",
                    "1.1.dev1",
                    "6.0a1",
                    "6.0.8",
                    "1!0.1",
                ],
            ),
            (
                E::Rubygems,
                &[
                    "1.0.0.alpha",
                    "1.0.0.beta2",
                    "1.0.0.rc1",
                    "1.0.0",
                    "1.0.0.1",
                    "1.2",
                ],
            ),
            (
                E::Composer,
                &[
                    "1.0.0-dev",
                    "1.0.0-alpha1",
                    "1.0.0-beta1",
                    "1.0.0-RC1",
                    "1.0.0",
                    "1.0.0-patch1",
                    "v1.0.1",
                ],
            ),
            (E::Nuget, &["1.0.0-Alpha", "1.0.0-beta", "1.0.0", "1.0.0.1"]),
        ] {
            for pair in ordered.windows(2) {
                assert_eq!(
                    compare(ecosystem, pair[0], pair[1]),
                    Some(Ordering::Less),
                    "{ecosystem:?} {pair:?}"
                );
                assert_eq!(
                    compare(ecosystem, pair[1], pair[0]),
                    Some(Ordering::Greater),
                    "{ecosystem:?} {pair:?}"
                );
            }
        }
    }

    #[test]
    fn ranges_are_read_with_every_condition_and_what_is_not_understood_is_not_safe() {
        for (ecosystem, version, range, expected) in [
            (E::Npm, "1.2.2", ">= 1.0.0, < 1.2.3", Some(true)),
            (E::Npm, "1.2.3", ">= 1.0.0, < 1.2.3", Some(false)),
            (E::Npm, "0.9.0", ">= 1.0.0, < 1.2.3", Some(false)),
            (E::Npm, "8.0.0-alpha.1", ">= 8.0.0-alpha.0", Some(true)),
            (E::Npm, "1.0.0", "= 1.0.0", Some(true)),
            (E::Npm, "1.0.1", "<= 1.0.0", Some(false)),
            (E::Pip, "6.0rc1", ">= 6.0a1, < 6.0.8", Some(true)),
            (E::Pip, "6.0.8", ">= 6.0a1, < 6.0.8", Some(false)),
            (E::Pip, "1.0", "= 1.0.0", Some(true)),
            (E::Go, "v1.2.0+incompatible", "< 1.3.0", Some(true)),
            (E::Rubygems, "7.0.0.rc1", "< 7.0.0", Some(true)),
            (E::Npm, "latest", "< 1.0.0", None),
            (E::Npm, "1.0.0", "~> 1.0", None),
            (E::Npm, "1.0.0", "", None),
            (E::Npm, "1.0.0", "< 99999999999999999999999", None),
            (E::Pip, "1.0.zzz", "< 2", None),
            (E::Composer, "dev-main", "< 2.0.0", None),
        ] {
            assert_eq!(
                in_range(ecosystem, version, range),
                expected,
                "{ecosystem:?} {version} {range}"
            );
        }
    }
}
