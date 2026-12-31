//! La base pública de avisos de GitHub (`GET /advisories`), **siempre sin token**: solo viajan nombres y versiones de
//! paquetes públicos. Sin token son 60 peticiones por hora, compartidas con el aviso de versión nueva.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use pluton_application::ports::{Advisories, AdvisorySource, FetchError};
use pluton_domain::alert::Severity;
use pluton_domain::git::review::{Advisory, AffectedRange, Package, PackageEcosystem};
use pluton_domain::git::versions::canonical;
use pluton_domain::link::GitHubUrl;
use pluton_domain::text::plain;
use reqwest::Url;
use serde::Deserialize;
use tokio::time::Instant;

use super::GitHubClient;
use super::dto::Retained;
use super::transport::{PER_PAGE, Session, Target};

/// Peticiones como mucho en una revisión.
const BUDGET: u32 = 40;
/// Largo máximo de la dirección, ya codificada.
const MAX_URL: usize = 6000;
const MAX_CHUNK: usize = 250;
/// Cuánto vale lo ya preguntado.
const FRESH: Duration = Duration::from_hours(1);
/// Paquetes recordados como mucho.
const REMEMBERED: usize = 40_000;
const MAX_SUMMARY: usize = 200;

#[derive(Deserialize)]
struct AdvisoryDto {
    ghsa_id: String,
    cve_id: Option<String>,
    html_url: Option<String>,
    summary: Option<String>,
    severity: Option<String>,
    #[serde(rename = "type")]
    kind: Option<String>,
    withdrawn_at: Option<String>,
    #[serde(default)]
    vulnerabilities: Vec<AffectedDto>,
}

#[derive(Deserialize)]
struct AffectedDto {
    package: Option<PackageDto>,
    vulnerable_version_range: Option<String>,
    first_patched_version: Option<Fixed>,
}

#[derive(Deserialize)]
struct PackageDto {
    ecosystem: Option<String>,
    name: Option<String>,
}

/// Unas respuestas la dan como texto y otras como objeto.
#[derive(Deserialize)]
#[serde(untagged)]
enum Fixed {
    Version(String),
    Named { identifier: String },
}

impl Retained for Fixed {
    fn heap(&self) -> usize {
        match self {
            Self::Version(text) | Self::Named { identifier: text } => text.capacity(),
        }
    }
}

impl Retained for PackageDto {
    fn heap(&self) -> usize {
        let Self { ecosystem, name } = self;
        ecosystem.heap() + name.heap()
    }
}

impl Retained for AffectedDto {
    fn heap(&self) -> usize {
        let Self {
            package,
            vulnerable_version_range,
            first_patched_version,
        } = self;
        package.heap() + vulnerable_version_range.heap() + first_patched_version.heap()
    }
}

impl Retained for AdvisoryDto {
    fn heap(&self) -> usize {
        let Self {
            ghsa_id,
            cve_id,
            html_url,
            summary,
            severity,
            kind,
            withdrawn_at,
            vulnerabilities,
        } = self;
        ghsa_id.heap()
            + cve_id.heap()
            + html_url.heap()
            + summary.heap()
            + severity.heap()
            + kind.heap()
            + withdrawn_at.heap()
            + vulnerabilities.heap()
    }
}

const fn ecosystem_name(ecosystem: PackageEcosystem) -> &'static str {
    match ecosystem {
        PackageEcosystem::Npm => "npm",
        PackageEcosystem::Rust => "rust",
        PackageEcosystem::Pip => "pip",
        PackageEcosystem::Go => "go",
        PackageEcosystem::Composer => "composer",
        PackageEcosystem::Rubygems => "rubygems",
        PackageEcosystem::Nuget => "nuget",
        PackageEcosystem::Pub => "pub",
    }
}

/// Un identificador que acaba en una dirección.
fn identifier(text: &str) -> bool {
    text.len() <= 40 && text.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

/// El aviso con solo los tramos de los paquetes preguntados (la respuesta trae también los de otros).
fn advisory(
    dto: &AdvisoryDto,
    ecosystem: PackageEcosystem,
    asked: &BTreeSet<String>,
) -> Option<Advisory> {
    if dto.withdrawn_at.is_some() || !identifier(&dto.ghsa_id) {
        return None;
    }
    let affected: Vec<AffectedRange> = dto
        .vulnerabilities
        .iter()
        .filter_map(|affected| {
            let package = affected.package.as_ref()?;
            let name = package.name.as_deref()?;
            let ours = package.ecosystem.as_deref()? == ecosystem_name(ecosystem)
                && asked.contains(&canonical(ecosystem, name));
            ours.then(|| AffectedRange {
                ecosystem,
                name: name.to_owned(),
                range: affected
                    .vulnerable_version_range
                    .as_deref()
                    .map_or_default(|range| plain(range, MAX_SUMMARY).0),
                fixed: affected.first_patched_version.as_ref().map(|fixed| {
                    let (Fixed::Version(text) | Fixed::Named { identifier: text }) = fixed;
                    plain(text, 64).0
                }),
            })
        })
        .collect();
    if affected.is_empty() {
        return None;
    }
    let url = dto
        .html_url
        .as_deref()
        .and_then(|url| GitHubUrl::parse(url).ok())
        .map_or_else(
            || format!("https://github.com/advisories/{}", dto.ghsa_id),
            |url| url.as_str().to_owned(),
        );
    Some(Advisory {
        ghsa: dto.ghsa_id.clone(),
        cve: dto.cve_id.clone().filter(|cve| identifier(cve)),
        severity: match dto.severity.as_deref() {
            Some("critical") => Some(Severity::Critical),
            Some("high") => Some(Severity::High),
            Some("medium" | "moderate") => Some(Severity::Medium),
            Some("low") => Some(Severity::Low),
            _ => None,
        },
        summary: dto
            .summary
            .as_deref()
            .map_or_default(|summary| plain(summary, MAX_SUMMARY).0),
        url,
        malware: dto.kind.as_deref() == Some("malware"),
        affected,
    })
}

/// Lo ya preguntado, por paquete y por pasada (`true`, la de programas dañinos).
type Remembered = HashMap<(Package, bool), (Instant, Vec<Arc<Advisory>>)>;

#[derive(Default)]
pub(super) struct AdvisoryCache(Mutex<Remembered>);

impl AdvisoryCache {
    fn get(&self, key: &(Package, bool)) -> Option<Vec<Arc<Advisory>>> {
        let cache = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        cache
            .get(key)
            .filter(|(at, _)| at.elapsed() < FRESH)
            .map(|(_, found)| found.clone())
    }

    fn put(&self, entries: impl Iterator<Item = ((Package, bool), Vec<Arc<Advisory>>)>) {
        let mut cache = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if cache.len() >= REMEMBERED {
            cache.retain(|_, (at, _)| at.elapsed() < FRESH);
            if cache.len() >= REMEMBERED {
                cache.clear();
            }
        }
        let now = Instant::now();
        cache.extend(entries.map(|(key, found)| (key, (now, found))));
    }
}

/// Paquetes de Python que la base escribe con mayúsculas que no se adivinan.
const PIP_NAMES: [&str; 40] = [
    "APScheduler",
    "CairoSVG",
    "CherryPy",
    "Flask-AppBuilder",
    "Flask-Caching",
    "Flask-Cors",
    "Flask-RESTful",
    "Flask-Security",
    "Flask-SQLAlchemy",
    "Flask-User",
    "GitPython",
    "Glances",
    "JinjaSql",
    "Js2Py",
    "MarkupSafe",
    "MechanicalSoup",
    "MoinMoin",
    "MySQL-python",
    "OWSLib",
    "PasteScript",
    "Plone",
    "Products.CMFPlone",
    "PyJWT",
    "PyKMIP",
    "PyMySQL",
    "PyNaCl",
    "PyPDF2",
    "PySAML2",
    "PyYAML",
    "Pygments",
    "RestrictedPython",
    "SQLAlchemy",
    "SQLAlchemy-Utils",
    "WebOb",
    "WeasyPrint",
    "WSGIDAV",
    "Zope",
    "Zope2",
    "lxml-html-clean",
    "pyOpenSSL",
];

/// La base distingue mayúsculas y separadores, y guarda un mismo paquete de Python o de .NET con varias grafías, cada
/// una con sus avisos: se pregunta por las probables. No las cubre todas, y la interfaz lo dice.
fn spellings(package: &Package) -> BTreeSet<String> {
    let name = &package.name;
    let mut all = BTreeSet::from([name.clone()]);
    if !matches!(
        package.ecosystem,
        PackageEcosystem::Pip | PackageEcosystem::Nuget
    ) {
        return all;
    }
    let capitalised = |text: &str| {
        let mut start = true;
        text.chars()
            .map(|c| {
                let shown = if start { c.to_ascii_uppercase() } else { c };
                start = matches!(c, '-' | '_' | '.');
                shown
            })
            .collect::<String>()
    };
    let lower = name.to_ascii_lowercase();
    if package.ecosystem == PackageEcosystem::Nuget {
        all.extend([capitalised(&lower), lower]);
        return all;
    }
    let plain = canonical(PackageEcosystem::Pip, name);
    let known = PIP_NAMES
        .iter()
        .filter(|known| canonical(PackageEcosystem::Pip, known) == plain);
    all.extend(known.map(|&known| known.to_owned()));
    let first = |text: &str| {
        let mut text = text.to_owned();
        if let Some(letter) = text.get_mut(..1) {
            letter.make_ascii_uppercase();
        }
        text
    };
    all.extend([first(&plain), capitalised(&plain), lower]);
    if plain.contains('-') {
        all.insert(plain.replace('-', "_"));
        all.insert(plain.replace('-', "."));
    }
    all.insert(plain);
    all
}

/// Como lo pide `affects`.
fn affects(chunk: &[&Package]) -> String {
    chunk
        .iter()
        .flat_map(|package| {
            spellings(package)
                .into_iter()
                .map(|name| format!("{name}@{}", package.version))
        })
        .collect::<Vec<_>>()
        .join(",")
}

/// Lo que va juntando una revisión.
struct Search<'a> {
    client: &'a GitHubClient,
    session: Session<'a>,
    budget: u32,
    /// Sin repetir, por identificador y ecosistema.
    found: BTreeMap<(PackageEcosystem, String, bool), Advisory>,
}

impl Search<'_> {
    fn keep(&mut self, ecosystem: PackageEcosystem, advisory: &Advisory) {
        let key = (ecosystem, advisory.ghsa.clone(), advisory.malware);
        let known = self.found.entry(key).or_insert_with(|| Advisory {
            affected: Vec::new(),
            ..advisory.clone()
        });
        for range in &advisory.affected {
            if !known.affected.contains(range) {
                known.affected.push(range.clone());
            }
        }
    }

    fn url(
        &self,
        ecosystem: PackageEcosystem,
        chunk: &[&Package],
        malware: bool,
    ) -> Result<Url, FetchError> {
        let affects = affects(chunk);
        let per_page = PER_PAGE.to_string();
        let mut query = vec![
            ("ecosystem", ecosystem_name(ecosystem)),
            ("affects", affects.as_str()),
            ("per_page", per_page.as_str()),
        ];
        if malware {
            query.push(("type", "malware"));
        }
        self.client.transport.url(&["advisories"], &query)
    }

    /// Todas las páginas de un trozo. `false` si se acaba el presupuesto a medias.
    async fn ask(
        &mut self,
        ecosystem: PackageEcosystem,
        chunk: &[&Package],
        malware: bool,
    ) -> Result<bool, FetchError> {
        let asked: BTreeSet<String> = chunk
            .iter()
            .map(|package| canonical(ecosystem, &package.name))
            .collect();
        let mut got: Vec<Arc<Advisory>> = Vec::new();
        let mut next = Some(self.url(ecosystem, chunk, malware)?);
        while let Some(url) = next {
            if self.budget == 0 {
                return Ok(false);
            }
            self.budget -= 1;
            let page = self
                .session
                .fetch::<Vec<AdvisoryDto>>(url, Target::Query)
                .await?;
            for dto in page.data.iter() {
                if let Some(advisory) = advisory(dto, ecosystem, &asked) {
                    self.keep(ecosystem, &advisory);
                    got.push(Arc::new(advisory));
                }
            }
            next = page.next;
        }
        self.client.advisories.put(chunk.iter().map(|&package| {
            let name = canonical(ecosystem, &package.name);
            let own = got
                .iter()
                .filter(|advisory| {
                    advisory
                        .affected
                        .iter()
                        .any(|range| canonical(ecosystem, &range.name) == name)
                })
                .map(Arc::clone)
                .collect();
            ((package.clone(), malware), own)
        }));
        Ok(true)
    }
}

/// Las pasadas de un ecosistema: npm publica aparte los paquetes dañinos.
fn passes(ecosystem: PackageEcosystem) -> &'static [bool] {
    if ecosystem == PackageEcosystem::Npm {
        &[false, true]
    } else {
        &[false]
    }
}

impl AdvisorySource for GitHubClient {
    async fn advisories(&self, packages: &[Package]) -> Result<Advisories, FetchError> {
        let mut search = Search {
            client: self,
            session: self.transport.anonymous(),
            budget: BUDGET,
            found: BTreeMap::new(),
        };
        let mut groups: BTreeMap<PackageEcosystem, Vec<&Package>> = BTreeMap::new();
        let mut asked = 0_u32;
        let mut answered = false;
        for package in packages {
            let mut known = true;
            for &malware in passes(package.ecosystem) {
                match self.advisories.get(&(package.clone(), malware)) {
                    Some(remembered) => {
                        answered = true;
                        for advisory in remembered {
                            search.keep(package.ecosystem, &advisory);
                        }
                    }
                    None => known = false,
                }
            }
            if known {
                asked += 1;
            } else {
                groups.entry(package.ecosystem).or_default().push(package);
            }
        }
        let mut complete = true;
        'ecosystems: for (ecosystem, pending) in groups {
            let mut rest = pending.as_slice();
            while !rest.is_empty() {
                // El mayor trozo que cabe en una dirección (la pasada larga, por si acaso).
                let mut size = rest.len().min(MAX_CHUNK);
                while size > 1
                    && search.url(ecosystem, &rest[..size], true)?.as_str().len() > MAX_URL
                {
                    size -= 1;
                }
                let (chunk, others) = rest.split_at(size);
                rest = others;
                for &malware in passes(ecosystem) {
                    match search.ask(ecosystem, chunk, malware).await {
                        Ok(true) => answered = true,
                        Ok(false) => {
                            complete = false;
                            break 'ecosystems;
                        }
                        // Con algo ya en la mano, se da y se dice que falta.
                        Err(_) if answered => {
                            complete = false;
                            break 'ecosystems;
                        }
                        Err(error) => return Err(error),
                    }
                }
                asked = asked.saturating_add(u32::try_from(chunk.len()).unwrap_or(u32::MAX));
            }
        }
        Ok(Advisories {
            list: search.found.into_values().collect(),
            asked,
            complete,
        })
    }
}
