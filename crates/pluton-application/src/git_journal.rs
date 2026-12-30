//! El diario para deshacer y rehacer, en memoria y por repositorio. Solo se ofrece algo si el repositorio está
//! **exactamente** como lo dejó la acción; con cualquier duda no se apunta o no se ofrece.

use std::collections::{BTreeMap, HashMap};

use pluton_domain::git::{
    GitAction, LocalBranch, RepoState, ResetMode, Rewind, RewindMode, StepKind, UndoStep,
};

/// Lo que se recuerda de cada repositorio.
const MAX_ENTRIES: usize = 20;

/// Una rama que importa: cómo estaba (`None` si no existía).
type Ref = (String, Option<(String, Option<String>)>);

/// Cómo estaba el repositorio en un momento.
#[derive(Debug, Clone)]
struct Point {
    head: Option<String>,
    branch: Option<String>,
    refs: Vec<Ref>,
    /// Commits por delante de su remoto entonces.
    ahead: u32,
    message: Option<String>,
}

fn find<'a>(branches: &'a [LocalBranch], name: &str) -> Option<&'a LocalBranch> {
    branches.iter().find(|branch| branch.name == name)
}

impl Point {
    fn of(state: &RepoState, names: &[String]) -> Self {
        Self {
            head: state.head.clone(),
            branch: state.summary.branch.clone(),
            refs: names
                .iter()
                .map(|name| {
                    let found = find(&state.branches, name)
                        .map(|branch| (branch.sha.clone(), branch.upstream.clone()));
                    (name.clone(), found)
                })
                .collect(),
            ahead: state.summary.ahead,
            message: state.last_message.clone(),
        }
    }

    fn matches(&self, state: &RepoState) -> bool {
        state.operation.is_none()
            && state.head == self.head
            && state.summary.branch == self.branch
            && self.refs.iter().all(|(name, then)| {
                find(&state.branches, name).map(|branch| &branch.sha)
                    == then.as_ref().map(|(sha, _)| sha)
            })
    }

    fn sha(&self, name: &str) -> Option<&(String, Option<String>)> {
        self.refs
            .iter()
            .find(|(each, _)| each == name)
            .and_then(|(_, found)| found.as_ref())
    }
}

/// Qué acción fue.
#[derive(Debug, Clone)]
struct What {
    step: StepKind,
    subject: String,
    mode: RewindMode,
    /// Las ramas que la acción puede cambiar.
    names: Vec<String>,
}

#[derive(Debug, Clone)]
struct Entry {
    id: u64,
    what: What,
    before: Point,
    after: Point,
}

/// Una mezcla o recolocación parada: se cierra al terminar y se olvida si se deja.
#[derive(Debug)]
struct Pending {
    what: What,
    before: Point,
    /// Dónde se paró: si al seguir ya no es así, algo pasó por fuera.
    head: Option<String>,
}

#[derive(Debug, Default)]
struct Repo {
    done: Vec<Entry>,
    undone: Vec<Entry>,
    pending: Option<Pending>,
}

#[derive(Debug, Default)]
pub(crate) struct Journal {
    next: u64,
    repos: HashMap<String, Repo>,
}

fn short(sha: &str) -> String {
    sha.chars().take(7).collect()
}

/// Lo que dice la acción; `None` si no es de las que se deshacen.
fn what(action: &GitAction, before: &RepoState) -> Option<What> {
    let current = before.summary.branch.clone();
    let history = |step, subject: String| What {
        step,
        subject,
        mode: RewindMode::Keep,
        names: current.clone().into_iter().collect(),
    };
    let here = current.clone().unwrap_or_default();
    Some(match action {
        GitAction::Commit { amend, .. } => What {
            mode: RewindMode::Soft,
            ..history(
                if *amend {
                    StepKind::Amend
                } else {
                    StepKind::Commit
                },
                String::new(),
            )
        },
        GitAction::UndoCommit => What {
            mode: RewindMode::Soft,
            ..history(StepKind::UndoCommit, String::new())
        },
        GitAction::SwitchBranch { name } => What {
            names: current.clone().into_iter().chain([name.clone()]).collect(),
            ..history(StepKind::SwitchBranch, name.clone())
        },
        GitAction::CreateBranch { name, switch, .. } => What {
            names: current
                .clone()
                .filter(|_| *switch)
                .into_iter()
                .chain([name.clone()])
                .collect(),
            ..history(StepKind::CreateBranch, name.clone())
        },
        GitAction::RenameBranch { name, new_name } => What {
            names: vec![name.clone(), new_name.clone()],
            ..history(StepKind::RenameBranch, new_name.clone())
        },
        GitAction::DeleteBranch { name, .. } => What {
            names: vec![name.clone()],
            ..history(StepKind::DeleteBranch, name.clone())
        },
        GitAction::Merge { branch } => history(StepKind::Merge, branch.clone()),
        GitAction::Rebase { .. } | GitAction::RebaseInteractive { .. } => {
            history(StepKind::Rebase, here)
        }
        GitAction::CherryPick { sha } => history(StepKind::CherryPick, short(sha)),
        GitAction::CherryPickMany { shas } => history(
            StepKind::CherryPick,
            shas.last().map_or_else(String::new, |sha| short(sha)),
        ),
        GitAction::Revert { sha } => history(StepKind::Revert, short(sha)),
        GitAction::ResetTo { sha, mode } => What {
            mode: match mode {
                ResetMode::Soft => RewindMode::Soft,
                ResetMode::Mixed => RewindMode::Mixed,
            },
            ..history(StepKind::Reset, short(sha))
        },
        GitAction::Pull { .. } => history(StepKind::Pull, here),
        _ => return None,
    })
}

/// Las ramas que no son de la acción siguen igual (p. ej. `rebase.updateRefs` las movería sin que se supiera).
fn others_untouched(before: &RepoState, after: &RepoState, names: &[String]) -> bool {
    let others = |state: &RepoState| -> BTreeMap<String, String> {
        state
            .branches
            .iter()
            .filter(|branch| !names.contains(&branch.name))
            .map(|branch| (branch.name.clone(), branch.sha.clone()))
            .collect()
    };
    others(before) == others(after)
}

/// El título del commit de que se trata o, si no se puede enseñar, su sha.
fn title(point: &Point) -> String {
    point
        .message
        .as_deref()
        .and_then(|message| message.lines().next())
        .map(str::to_owned)
        .or_else(|| point.head.as_deref().map(short))
        .unwrap_or_default()
}

impl Journal {
    /// Si hay que mirar cómo está el repositorio antes de la acción.
    pub(crate) fn watches(&self, repo: &str, action: &GitAction) -> bool {
        matches!(action, GitAction::Undo { .. } | GitAction::Redo { .. })
            || what(action, &RepoState::default()).is_some()
            || self
                .repos
                .get(repo)
                .is_some_and(|repo| repo.pending.is_some())
    }

    fn push(&mut self, repo: &str, what: What, before: Point, after: &RepoState) {
        let point = Point::of(after, &what.names);
        let unchanged = before.head == point.head
            && before.branch == point.branch
            && before
                .refs
                .iter()
                .map(|(name, found)| (name, found.as_ref().map(|f| &f.0)))
                .eq(point
                    .refs
                    .iter()
                    .map(|(name, found)| (name, found.as_ref().map(|f| &f.0))));
        if unchanged {
            return;
        }
        let mut what = what;
        match what.step {
            StepKind::Commit | StepKind::Amend => what.subject = title(&point),
            StepKind::UndoCommit => what.subject = title(&before),
            _ => {}
        }
        self.next += 1;
        let entry = Entry {
            id: self.next,
            what,
            before,
            after: point,
        };
        let repo = self.repos.entry(repo.to_owned()).or_default();
        repo.undone.clear();
        repo.done.push(entry);
        if repo.done.len() > MAX_ENTRIES {
            repo.done.remove(0);
        }
    }

    /// Apunta lo que ha hecho una acción, haya salido bien o no.
    pub(crate) fn record(
        &mut self,
        repo: &str,
        action: &GitAction,
        before: &RepoState,
        after: &RepoState,
        succeeded: bool,
    ) {
        if matches!(action, GitAction::Undo { .. } | GitAction::Redo { .. }) {
            return;
        }
        let kept = self
            .repos
            .entry(repo.to_owned())
            .or_default()
            .pending
            .take()
            .filter(|pending| before.operation.is_some() && pending.head == before.head);
        if let Some(mut pending) = kept {
            let proceeding = matches!(
                action,
                GitAction::ContinueOperation | GitAction::Commit { .. }
            );
            if after.operation.is_some() {
                if proceeding {
                    pending.head.clone_from(&after.head);
                }
                self.repos.entry(repo.to_owned()).or_default().pending = Some(pending);
            } else if proceeding && others_untouched(before, after, &pending.what.names) {
                self.push(repo, pending.what, pending.before, after);
            }
            return;
        }
        // Con algo a medias que no empezó aquí, no se apunta nada.
        if before.operation.is_some() {
            return;
        }
        let Some(what) = what(action, before) else {
            return;
        };
        let start = Point::of(before, &what.names);
        if after.operation.is_some() {
            self.repos.entry(repo.to_owned()).or_default().pending = Some(Pending {
                what,
                before: start,
                head: after.head.clone(),
            });
        } else if (succeeded || before.head != after.head)
            && others_untouched(before, after, &what.names)
        {
            self.push(repo, what, start, after);
        }
    }

    fn top(&self, repo: &str, forward: bool) -> Option<&Entry> {
        let repo = self.repos.get(repo)?;
        if forward {
            repo.undone.last()
        } else {
            repo.done.last()
        }
    }

    /// Lo que se puede deshacer y rehacer con el repositorio como está.
    pub(crate) fn offer(
        &self,
        repo: &str,
        state: &RepoState,
    ) -> (Option<UndoStep>, Option<UndoStep>) {
        let step = |forward: bool| {
            let entry = self.top(repo, forward)?;
            let (from, to) = if forward {
                (&entry.before, &entry.after)
            } else {
                (&entry.after, &entry.before)
            };
            if !from.matches(state) {
                return None;
            }
            // Solo lo que mueve commits puede tocar algo ya subido.
            let moves = from.head != to.head && from.branch == to.branch;
            let pushed = moves
                && state.upstream.is_some()
                && (state.last_pushed || state.summary.ahead < from.ahead);
            Some(UndoStep {
                token: format!("{:x}", entry.id),
                step: entry.what.step,
                subject: entry.what.subject.clone(),
                pushed,
            })
        };
        (step(false), step(true))
    }

    /// Lo que hay que pedirle a git; `None` si ya no es lo último o el repositorio ha cambiado.
    pub(crate) fn plan(
        &self,
        repo: &str,
        token: &str,
        forward: bool,
        state: &RepoState,
    ) -> Option<Rewind> {
        let entry = self.top(repo, forward)?;
        let (from, to) = if forward {
            (&entry.before, &entry.after)
        } else {
            (&entry.after, &entry.before)
        };
        if format!("{:x}", entry.id) != token || !from.matches(state) {
            return None;
        }
        let names = &entry.what.names;
        let target = || Some((to.branch.clone(), to.head.clone()?));
        Some(match entry.what.step {
            StepKind::SwitchBranch => {
                let (branch, sha) = target()?;
                Rewind::Switch { branch, sha }
            }
            StepKind::CreateBranch | StepKind::DeleteBranch => {
                let name = names.last()?.clone();
                let moved = from.branch != to.branch;
                match (from.sha(&name), to.sha(&name)) {
                    (Some((sha, _)), None) => Rewind::DeleteBranch {
                        sha: sha.clone(),
                        name,
                        switch_to: if moved { Some(target()?) } else { None },
                    },
                    (None, Some((sha, upstream))) => Rewind::CreateBranch {
                        sha: sha.clone(),
                        upstream: upstream.clone(),
                        name,
                        switch: moved,
                    },
                    _ => return None,
                }
            }
            StepKind::RenameBranch => {
                let (old, new) = (names.first()?, names.last()?);
                let (current, wanted) = if from.sha(old).is_some() {
                    (old, new)
                } else {
                    (new, old)
                };
                Rewind::RenameBranch {
                    sha: from.sha(current)?.0.clone(),
                    from: current.clone(),
                    to: wanted.clone(),
                }
            }
            _ => Rewind::Reset {
                mode: entry.what.mode,
                from: from.head.clone(),
                to: to.head.clone(),
            },
        })
    }

    /// Ya se ha deshecho (o rehecho): pasa al otro montón, con otra marca.
    pub(crate) fn moved(&mut self, repo: &str, forward: bool) {
        self.next += 1;
        let id = self.next;
        let Some(repo) = self.repos.get_mut(repo) else {
            return;
        };
        let (from, to) = if forward {
            (&mut repo.undone, &mut repo.done)
        } else {
            (&mut repo.done, &mut repo.undone)
        };
        if let Some(entry) = from.pop() {
            to.push(Entry { id, ..entry });
        }
    }
}
