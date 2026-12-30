//! El grafo de ramas: qué ramas se enseñan, en qué orden van los commits y cuánto se separa cada rama de la principal.
//! Los carriles los calcula la interfaz.

use std::collections::{BinaryHeap, HashMap, HashSet};

use crate::ci::{Run, RunStatus};
use crate::id::{RepoId, RunId};
use crate::mask;
use crate::pull_request::{CommitCi, PullRequest, commit_ci};
use crate::time::Timestamp;

/// Ramas además de la principal.
pub const MAX_BRANCHES: usize = 8;
/// Commits que se piden de cada rama.
pub const BRANCH_COMMITS: usize = 60;
/// Commits que se entregan como mucho.
pub const MAX_COMMITS: usize = 300;

/// Una rama tal como la da GitHub. El nombre va sin tapar: sirve para emparejarlo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BranchHead {
    pub name: String,
    pub sha: String,
    /// `None` si GitHub no lo dice.
    pub protected: Option<bool>,
}

/// La primera página de ramas y si hay más.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BranchList {
    pub branches: Vec<BranchHead>,
    pub more: bool,
}

/// Un commit, con sus textos ya tapados.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Commit {
    pub sha: String,
    pub parents: Vec<String>,
    /// Primera línea del mensaje.
    pub message: String,
    pub author: Option<String>,
    pub date: Option<Timestamp>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GraphBranch {
    /// Ya tapado.
    pub name: String,
    pub sha: String,
    pub is_default: bool,
    pub protected: Option<bool>,
    pub pull_request: Option<u32>,
    /// `None` si no se deduce de lo leído.
    pub ahead: Option<u32>,
    pub behind: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GraphCommit {
    pub commit: Commit,
    /// Ramas que apuntan a él, ya tapadas.
    pub branches: Vec<String>,
    /// Etiquetas que apuntan a él, ya tapadas.
    pub tags: Vec<String>,
    pub pull_request: Option<u32>,
    /// Según las ejecuciones en caché, con la que mejor lo explica.
    pub ci: Option<(CommitCi, RunId)>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BranchGraph {
    pub branches: Vec<GraphBranch>,
    /// Los hijos antes que sus padres.
    pub commits: Vec<GraphCommit>,
    /// Hay historial que no está aquí.
    pub truncated: bool,
    /// Hay ramas que no se enseñan.
    pub more_branches: bool,
}

impl BranchGraph {
    /// Cuelga de cada commit sus etiquetas, tal como las da GitHub: `(nombre, commit)`.
    pub fn tag(&mut self, tags: &[(String, String)]) {
        let mut by_commit: HashMap<&str, Vec<String>> = HashMap::new();
        for (name, sha) in tags {
            by_commit.entry(sha).or_default().push(mask::path(name));
        }
        for found in &mut self.commits {
            if let Some(names) = by_commit.get(found.commit.sha.as_str()) {
                found.tags.clone_from(names);
            }
        }
    }
}

/// Lo que ya se sabe en caché de un repositorio.
#[derive(Debug, Clone, Copy)]
pub struct Cached<'a> {
    pub repo: RepoId,
    pub runs: &'a [Run],
    pub pull_requests: &'a [PullRequest],
}

impl Cached<'_> {
    fn pull_request(&self, branch: &str) -> Option<&PullRequest> {
        self.pull_requests
            .iter()
            .filter(|pull| pull.repo_id == self.repo && pull.branch == branch)
            .max_by_key(|pull| pull.number)
    }

    fn last_run(&self, branch: &str) -> Option<Timestamp> {
        self.runs
            .iter()
            .filter(|run| run.repo_id == self.repo && run.branch == branch)
            .filter_map(|run| run.started_at)
            .max()
    }

    fn ci(&self, sha: &str) -> Option<(CommitCi, RunId)> {
        let ci = commit_ci(self.repo, sha, self.runs);
        let explains = |run: &&Run| match run.status {
            RunStatus::Completed(conclusion) => ci == CommitCi::Failing && conclusion.is_broken(),
            _ => ci == CommitCi::Running,
        };
        let run = self
            .runs
            .iter()
            .filter(|run| run.repo_id == self.repo && run.sha == sha)
            .max_by_key(|run| (explains(run), run.started_at, run.id))?;
        Some((ci, run.id))
    }
}

/// La principal primero y hasta [`MAX_BRANCHES`] más: con PR abierto, con ejecuciones recientes y luego el resto en el
/// orden de GitHub.
#[must_use]
pub fn select_branches<'a>(
    all: &'a [BranchHead],
    default: &str,
    cached: Cached<'_>,
) -> Vec<&'a BranchHead> {
    let mut others: Vec<&BranchHead> = all.iter().filter(|branch| branch.name != default).collect();
    others.sort_by_cached_key(|branch| {
        std::cmp::Reverse((
            cached.pull_request(&branch.name).is_some(),
            cached.last_run(&branch.name),
        ))
    });
    others.truncate(MAX_BRANCHES);
    let mut chosen: Vec<&BranchHead> = all.iter().filter(|b| b.name == default).take(1).collect();
    chosen.extend(others);
    chosen
}

/// El número de PR que dice el mensaje: el de una fusión o el `(#N)` del final.
#[must_use]
pub fn pull_request_number(message: &str) -> Option<u32> {
    let merged = message
        .strip_prefix("Merge pull request #")
        .and_then(|rest| rest.split(' ').next());
    let squashed = message
        .trim_end()
        .strip_suffix(')')
        .and_then(|rest| rest.rsplit_once("(#"))
        .map(|(_, number)| number);
    merged
        .or(squashed)?
        .parse()
        .ok()
        .filter(|&number| number > 0)
}

type Parents<'a> = HashMap<&'a str, &'a [String]>;

fn reachable<'a>(known: &Parents<'a>, head: &str) -> HashSet<&'a str> {
    let mut seen = HashSet::new();
    let mut left: Vec<&str> = vec![head];
    while let Some(sha) = left.pop() {
        if let Some((&sha, parents)) = known.get_key_value(sha)
            && seen.insert(sha)
        {
            left.extend(parents.iter().map(String::as_str));
        }
    }
    seen
}

/// Lo que se ha leído de una rama.
struct Reach<'a> {
    shas: HashSet<&'a str>,
    /// Ningún camino acaba en un commit sin leer.
    complete: bool,
    /// Hasta qué fecha se ha leído su lista: lo más antiguo puede ser suyo sin que se sepa.
    since: Option<Timestamp>,
}

/// Cuántos commits de `from` no están en `other`. Solo si es seguro: cada camino tiene que acabar en `other`; si llega
/// a un commit sin leer, o a uno que `other` podría tener más atrás de lo leído, no se sabe.
fn exclusive(
    known: &Parents<'_>,
    dates: &HashMap<&str, Option<Timestamp>>,
    from: &str,
    other: &Reach<'_>,
) -> Option<u32> {
    let mut seen = HashSet::new();
    let mut left = vec![from];
    while let Some(sha) = left.pop() {
        if other.shas.contains(sha) || !seen.insert(sha) {
            continue;
        }
        let parents = known.get(sha)?;
        if !other.complete {
            let date = dates.get(sha).copied().flatten()?;
            if parents.is_empty() || date <= other.since? {
                return None;
            }
        }
        left.extend(parents.iter().map(String::as_str));
    }
    u32::try_from(seen.len()).ok()
}

/// Hijos antes que padres; entre los que pueden ir, el más reciente primero.
fn topological(commits: Vec<Commit>) -> Vec<Commit> {
    let index: HashMap<&str, usize> = commits
        .iter()
        .enumerate()
        .map(|(at, commit)| (commit.sha.as_str(), at))
        .collect();
    let parents: Vec<Vec<usize>> = commits
        .iter()
        .map(|commit| {
            let known = commit.parents.iter();
            known
                .filter_map(|sha| index.get(sha.as_str()).copied())
                .collect()
        })
        .collect();
    let mut children = vec![0_usize; commits.len()];
    for &parent in parents.iter().flatten() {
        children[parent] += 1;
    }
    let rank = |at: usize| {
        (
            commits[at].date,
            std::cmp::Reverse(commits[at].sha.clone()),
            at,
        )
    };
    let mut ready: BinaryHeap<_> = (0..commits.len())
        .filter(|&at| children[at] == 0)
        .map(rank)
        .collect();
    let mut order = Vec::with_capacity(commits.len());
    while let Some((.., at)) = ready.pop() {
        order.push(at);
        for &parent in &parents[at] {
            children[parent] -= 1;
            if children[parent] == 0 {
                ready.push(rank(parent));
            }
        }
    }
    let mut slots: Vec<Option<Commit>> = commits.into_iter().map(Some).collect();
    order
        .into_iter()
        .filter_map(|at| slots[at].take())
        .collect()
}

/// Los commits sin repetir y hasta el tope, por turnos entre ramas para que ninguna se quede sin su punta.
fn interleave(lists: Vec<Vec<Commit>>) -> (Vec<Commit>, bool) {
    let mut lists: Vec<_> = lists.into_iter().map(Vec::into_iter).collect();
    let mut seen = HashSet::new();
    let mut commits = Vec::new();
    let mut any = true;
    while any {
        any = false;
        for list in &mut lists {
            let Some(commit) = list.next() else {
                continue;
            };
            any = true;
            if !seen.contains(&commit.sha) {
                if commits.len() == MAX_COMMITS {
                    return (commits, true);
                }
                seen.insert(commit.sha.clone());
                commits.push(commit);
            }
        }
    }
    (commits, false)
}

fn branches(
    heads: &[BranchHead],
    default: &str,
    commits: &[Commit],
    since: &[Option<Timestamp>],
    cached: Cached<'_>,
) -> Vec<GraphBranch> {
    let known: Parents<'_> = commits
        .iter()
        .map(|commit| (commit.sha.as_str(), commit.parents.as_slice()))
        .collect();
    let dates: HashMap<&str, Option<Timestamp>> = commits
        .iter()
        .map(|commit| (commit.sha.as_str(), commit.date))
        .collect();
    let reach = |at: usize| {
        let shas = reachable(&known, &heads[at].sha);
        let complete = shas.iter().all(|sha| {
            known[sha]
                .iter()
                .all(|parent| known.contains_key(parent.as_str()))
        });
        Reach {
            shas,
            complete,
            since: since.get(at).copied().flatten(),
        }
    };
    let main = heads
        .iter()
        .position(|head| head.name == default)
        .map(|at| (&heads[at], reach(at)));
    heads
        .iter()
        .enumerate()
        .map(|(at, head)| {
            let distance = main.as_ref().map(|(main_head, main)| {
                (
                    exclusive(&known, &dates, &head.sha, main),
                    exclusive(&known, &dates, &main_head.sha, &reach(at)),
                )
            });
            let is_default = head.name == default;
            GraphBranch {
                name: mask::path(&head.name),
                sha: head.sha.clone(),
                is_default,
                protected: head.protected,
                pull_request: cached
                    .pull_request(&head.name)
                    .filter(|_| !is_default)
                    .map(|pull| pull.number),
                ahead: distance.and_then(|(ahead, _)| ahead),
                behind: distance.and_then(|(_, behind)| behind),
            }
        })
        .collect()
}

/// `heads` son las ramas elegidas y `lists`, los commits leídos de cada una en el mismo orden.
#[must_use]
pub fn build(
    heads: &[BranchHead],
    default: &str,
    lists: Vec<Vec<Commit>>,
    cached: Cached<'_>,
    more_branches: bool,
) -> BranchGraph {
    let read: Vec<Vec<(String, Option<Timestamp>)>> = lists
        .iter()
        .map(|list| list.iter().map(|c| (c.sha.clone(), c.date)).collect())
        .collect();
    let (commits, capped) = interleave(lists);
    let kept: HashSet<&str> = commits.iter().map(|commit| commit.sha.as_str()).collect();
    // Lo que el tope haya dejado fuera de una lista cuenta como sin leer.
    let since: Vec<Option<Timestamp>> = read
        .iter()
        .map(|list| {
            list.iter()
                .take_while(|(sha, _)| kept.contains(sha.as_str()))
                .filter_map(|&(_, date)| date)
                .max_by_key(|date| std::cmp::Reverse(*date))
        })
        .collect();
    let branches = branches(heads, default, &commits, &since, cached);
    let shas: HashSet<&str> = commits.iter().map(|commit| commit.sha.as_str()).collect();
    let truncated = capped
        || commits
            .iter()
            .flat_map(|commit| &commit.parents)
            .any(|parent| !shas.contains(parent.as_str()));
    let commits = topological(commits)
        .into_iter()
        .map(|commit| GraphCommit {
            branches: branches
                .iter()
                .filter(|branch| branch.sha == commit.sha)
                .map(|branch| branch.name.clone())
                .collect(),
            tags: Vec::new(),
            pull_request: pull_request_number(&commit.message),
            ci: cached.ci(&commit.sha),
            commit,
        })
        .collect();
    BranchGraph {
        branches,
        commits,
        truncated,
        more_branches,
    }
}

#[cfg(test)]
mod tests {
    use super::{
        BranchHead, Cached, Commit, MAX_COMMITS, build, pull_request_number, select_branches,
    };
    use crate::ci::{Conclusion, Run, RunStatus};
    use crate::id::{PullRequestId, RepoId, RunId};
    use crate::link::GitHubUrl;
    use crate::pull_request::{CommitCi, PullRequest};
    use crate::time::Timestamp;

    fn head(name: &str, sha: &str) -> BranchHead {
        BranchHead {
            name: name.to_owned(),
            sha: sha.to_owned(),
            protected: None,
        }
    }

    fn commit(sha: &str, parents: &[&str], date: i64) -> Commit {
        Commit {
            sha: sha.to_owned(),
            parents: parents.iter().map(|p| (*p).to_owned()).collect(),
            message: String::new(),
            author: None,
            date: Some(Timestamp(date)),
        }
    }

    const NOTHING: Cached<'static> = Cached {
        repo: RepoId(1),
        runs: &[],
        pull_requests: &[],
    };

    #[test]
    fn a_distance_is_not_given_when_the_other_branch_may_have_the_commit_further_back() {
        // La principal solo se ha leído hasta `m`, una fusión cuyo segundo padre (`x`) no está en lo leído.
        let main = vec![commit("n", &["m"], 50), commit("m", &["b", "x"], 40)];
        let branch = vec![
            commit("y", &["x"], 45),
            commit("x", &["b"], 30),
            commit("b", &["a"], 20),
        ];
        let heads = [head("main", "n"), head("fix", "y")];

        let graph = build(&heads, "main", vec![main, branch], NOTHING, false);

        // `x` sí se sabe que es de la principal: es padre de `m`.
        assert_eq!(graph.branches[1].ahead, Some(1));

        // Sin ver la fusión, `x` podría ser suyo: no se afirma nada.
        let main = vec![commit("n", &["m"], 50), commit("m", &["b", "z"], 40)];
        let branch = vec![
            commit("y", &["x"], 45),
            commit("x", &["b"], 30),
            commit("b", &["a"], 20),
        ];
        let graph = build(&heads, "main", vec![main, branch], NOTHING, false);
        assert_eq!(graph.branches[1].ahead, None);
    }

    #[test]
    fn children_come_first_and_distances_count_what_the_other_lacks() {
        // main: a - b - m(fusión de x, y, z); rama: a - b - c - d
        let main = vec![
            commit("m", &["b", "x", "y"], 40),
            commit("x", &["b"], 90),
            commit("y", &["b"], 30),
            commit("b", &["a"], 20),
            commit("a", &[], 10),
        ];
        let side = vec![
            commit("d", &["c"], 60),
            commit("c", &["b"], 50),
            commit("b", &["a"], 20),
            commit("a", &[], 10),
        ];
        let heads = [head("main", "m"), head("fix/a/b", "d")];

        let graph = build(&heads, "main", vec![main, side], NOTHING, false);

        let order: Vec<&str> = graph
            .commits
            .iter()
            .map(|c| c.commit.sha.as_str())
            .collect();
        assert_eq!(order, ["d", "c", "m", "x", "y", "b", "a"]);
        let side = &graph.branches[1];
        assert_eq!(
            (side.name.as_str(), side.ahead, side.behind),
            ("fix/a/b", Some(2), Some(3))
        );
        assert_eq!(
            (graph.branches[0].ahead, graph.branches[0].behind),
            (Some(0), Some(0))
        );
        assert!(!graph.truncated);
        assert_eq!(graph.commits[0].branches, ["fix/a/b"]);
    }

    #[test]
    fn what_was_not_read_is_not_guessed() {
        let main = vec![commit("m", &["l"], 40), commit("l", &["k"], 30)];
        let side = vec![commit("d", &["old"], 60), commit("old", &[], 1)];
        let heads = [head("main", "m"), head("side", "d")];

        let graph = build(&heads, "main", vec![main, side], NOTHING, false);

        assert_eq!(
            (graph.branches[1].ahead, graph.branches[1].behind),
            (None, None)
        );
        assert!(graph.truncated);
    }

    #[test]
    fn the_cap_keeps_every_branch_tip() {
        let chain = |prefix: &str| -> Vec<Commit> {
            (0..200_i64)
                .map(|n| commit(&format!("{prefix}{n}"), &[], n))
                .collect()
        };
        let heads = [head("main", "a0"), head("other", "b0")];

        let graph = build(&heads, "main", vec![chain("a"), chain("b")], NOTHING, true);

        assert_eq!(graph.commits.len(), MAX_COMMITS);
        assert!(graph.truncated && graph.more_branches);
        assert!(graph.commits.iter().any(|c| c.commit.sha == "b0"));
    }

    #[test]
    fn branches_with_a_pull_request_or_recent_runs_come_first() {
        let all: Vec<BranchHead> = (0..12)
            .map(|n| head(&format!("b{n}"), "s"))
            .chain([head("main", "s")])
            .collect();
        let run = Run {
            id: RunId(1),
            repo_id: RepoId(1),
            workflow: "ci".to_owned(),
            title: String::new(),
            branch: "b11".to_owned(),
            sha: "s".to_owned(),
            event: "push".to_owned(),
            actor: "someone".to_owned(),
            status: RunStatus::Completed(Conclusion::Failure),
            started_at: Some(Timestamp(5)),
            ended_at: None,
            url: GitHubUrl::token_settings(),
        };
        let pull = PullRequest {
            id: PullRequestId(1),
            repo_id: RepoId(1),
            number: 3,
            title: String::new(),
            author: String::new(),
            draft: false,
            branch: "b10".to_owned(),
            sha: "s".to_owned(),
            url: GitHubUrl::token_settings(),
            created_at: None,
        };
        let cached = Cached {
            repo: RepoId(1),
            runs: std::slice::from_ref(&run),
            pull_requests: std::slice::from_ref(&pull),
        };

        let chosen = select_branches(&all, "main", cached);

        let names: Vec<&str> = chosen.iter().map(|b| b.name.as_str()).collect();
        assert_eq!(
            names,
            ["main", "b10", "b11", "b0", "b1", "b2", "b3", "b4", "b5"]
        );
        assert_eq!(cached.ci("s"), Some((CommitCi::Failing, RunId(1))));
    }

    #[test]
    fn reads_the_pull_request_number_of_a_message() {
        assert_eq!(
            pull_request_number("Merge pull request #12 from a/b"),
            Some(12)
        );
        assert_eq!(pull_request_number("feat: x (#7)"), Some(7));
        for none in ["fix #3", "(#0)", "x (#a)", "see (#3) later"] {
            assert_eq!(pull_request_number(none), None, "{none}");
        }
    }
}
