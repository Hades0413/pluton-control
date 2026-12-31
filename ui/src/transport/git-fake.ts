/** «Git local» de pega, con estado: lo que se hace cambia de verdad los datos inventados. */
import type { GitAction } from '../bindings/GitAction';
import type { GitFile } from '../bindings/GitFile';
import type { GitOutcome } from '../bindings/GitOutcome';
import type { GitProblem } from '../bindings/GitProblem';
import type { GitState } from '../bindings/GitState';
import type { GitUndo } from '../bindings/GitUndo';
import type { GitWorktree } from '../bindings/GitWorktree';
import type { LocalCommit } from '../bindings/LocalCommit';
import type { LocalRepo } from '../bindings/LocalRepo';
import type { LocalRepos } from '../bindings/LocalRepos';
import type { GitTransport } from './git';
import { fakeDependencies, fakeReview } from './git-fake-review';
import { fakeCompare, fakeConflict, fakeLost, fakePlan, fakePreview } from './git-fake-tools';
import { fakeFile, fakeSha, gitSample, type FakeFile, type FakeRepo } from './git-samples';
import type { GitSample } from './git-samples';
import type { Transport } from './transport';
import { TransportError } from './transport';

/** Un punto: basta para probar que se pinta. */
const SAMPLE_PIXEL =
  'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==';

export interface GitFakeData {
  /** Sin dato, los repositorios de ejemplo. */
  git?: GitSample;
}

type Answer = <T>(operation: keyof Transport, value: () => T) => Promise<T>;

interface Failure {
  problem: GitProblem;
  output: string | null;
}

const fail = (problem: GitProblem, output: string | null = null): Failure => ({ problem, output });

const notFound = (): never => {
  throw new TransportError('notFound');
};

export function createGitFake(data: () => GitFakeData, answer: Answer): GitTransport {
  const sample = () => (data().git ??= gitSample());
  const find = (id: string) => sample().repos.find((each) => each.repo.id === id) ?? notFound();
  let made = 5000;

  const summary = (entry: FakeRepo): LocalRepo => {
    const current = entry.state.branches.find((each) => each.current);
    if (entry.repo.problem) {
      return { ...entry.repo };
    }
    return {
      ...entry.repo,
      branch: current?.name ?? null,
      ahead: current?.ahead ?? 0,
      behind: current?.behind ?? 0,
      changed: entry.files.length,
      conflicts: entry.files.filter((file) => file.conflicted).length,
    };
  };
  const list = (): LocalRepos => ({
    gitVersion: sample().gitVersion,
    repos: sample().repos.map(summary),
  });

  const file = ({ path, previousPath, status, sensitive }: FakeFile): GitFile => ({
    path,
    previousPath,
    status,
    sensitive,
  });
  const current = (entry: FakeRepo) => entry.state.branches.find((each) => each.current);
  const snapshot = (entry: FakeRepo): GitState => ({
    ...entry.state,
    repo: summary(entry),
    head: current(entry)?.sha ?? null,
    upstream: current(entry)?.upstream ?? null,
    lastMessage: entry.history.find((each) => each.sha === current(entry)?.sha)?.message ?? null,
    conflicts: entry.files.filter((each) => each.conflicted).map(file),
    staged: entry.files.filter((each) => !each.conflicted && each.staged.length > 0).map(file),
    unstaged: entry.files.filter((each) => !each.conflicted && each.unstaged.length > 0).map(file),
  });

  /** Pone la punta de la rama actual y sus etiquetas en la historia. */
  const retip = (entry: FakeRepo) => {
    for (const commit of entry.history) {
      commit.branches = entry.state.branches
        .filter((each) => each.sha === commit.sha)
        .map((each) => each.name);
      commit.tags = entry.state.tags
        .filter((each) => each.sha === commit.sha)
        .map((each) => each.name);
    }
  };

  const addCommit = (entry: FakeRepo, message: string) => {
    const branch = current(entry)!;
    const commit: LocalCommit = {
      sha: fakeSha(made++),
      parents: [branch.sha],
      message: message.split('\n')[0]!,
      author: 'Ada Ejemplo',
      date: 1_790_000_100 + made,
      branches: [],
      remoteBranches: [],
      tags: [],
    };
    entry.history.unshift(commit);
    branch.sha = commit.sha;
    branch.ahead += 1;
    entry.state.lastPushed = false;
    retip(entry);
  };

  const prune = (entry: FakeRepo) => {
    entry.files = entry.files.filter(
      (each) => each.conflicted || each.staged.length + each.unstaged.length > 0,
    );
  };

  const stash = (entry: FakeRepo, message: string, files: FakeFile[], backup: boolean) => {
    const sha = fakeSha(made++);
    entry.state.stashes.unshift({ sha, message, createdAt: 1_790_000_200, backup });
    saved.set(sha, files);
  };
  const saved = new Map<string, FakeFile[]>();

  /** Deshacer y rehacer de pega: una foto de antes y otra de después de lo último apuntado. */
  const journal = new Map<FakeRepo, { before: Photo; after: Photo }>();
  type Photo = Pick<FakeRepo, 'files' | 'history' | 'state'>;
  const photo = ({ files, history, state }: FakeRepo): Photo =>
    structuredClone({ files, history, state });
  const STEPS: Partial<Record<GitAction['kind'], GitUndo['step']>> = {
    commit: 'commit',
    undoCommit: 'undoCommit',
    switchBranch: 'switchBranch',
    createBranch: 'createBranch',
    renameBranch: 'renameBranch',
    deleteBranch: 'deleteBranch',
    merge: 'merge',
    rebase: 'rebase',
    cherryPick: 'cherryPick',
    cherryPickMany: 'cherryPick',
    revert: 'revert',
    resetTo: 'reset',
    pull: 'pull',
  };
  const subjectOf = (entry: FakeRepo, action: GitAction): string => {
    switch (action.kind) {
      case 'merge':
      case 'switchBranch':
      case 'createBranch':
      case 'deleteBranch':
        return action.kind === 'merge' ? action.branch : action.name;
      case 'renameBranch':
        return action.newName;
      case 'rebase':
        return action.onto;
      case 'cherryPick':
      case 'revert':
      case 'resetTo':
        return action.sha.slice(0, 7);
      default:
        return current(entry)?.name ?? '';
    }
  };
  const perform = (entry: FakeRepo, action: GitAction): Failure | null => {
    if (action.kind === 'undo' || action.kind === 'redo') {
      const saved = journal.get(entry);
      const step = entry.state[action.kind];
      if (!saved || step?.token !== action.token) {
        return fail('changed');
      }
      const other = action.kind === 'undo' ? 'redo' : 'undo';
      Object.assign(entry, structuredClone(action.kind === 'undo' ? saved.before : saved.after));
      entry.state.undo = null;
      entry.state.redo = null;
      entry.state[other] = { ...step, token: `${other}-${made++}` };
      return null;
    }
    const step = action.kind === 'commit' && action.amend ? 'amend' : STEPS[action.kind];
    const before = step ? photo(entry) : null;
    const subject = step ? subjectOf(entry, action) : '';
    const failure = run(entry, action);
    if (!failure && step && before) {
      entry.state.undo = { token: `undo-${made++}`, step, subject, pushed: false };
      entry.state.redo = null;
      journal.set(entry, { before, after: photo(entry) });
    }
    if (!failure && action.kind === 'push' && entry.state.undo) {
      entry.state.undo = { ...entry.state.undo, pushed: true };
    }
    return failure;
  };

  const run = (entry: FakeRepo, action: GitAction): Failure | null => {
    const { state } = entry;
    const branch = current(entry);
    const named = (name: string) => state.branches.find((each) => each.name === name);
    const each = (paths: readonly string[] | null, change: (file: FakeFile) => void) => {
      for (const one of entry.files) {
        if (!one.conflicted && (paths === null || paths.includes(one.path))) {
          change(one);
        }
      }
    };
    const switchTo = (name: string) => {
      for (const one of state.branches) {
        one.current = one.name === name;
      }
    };
    switch (action.kind) {
      case 'stage':
      case 'stageAll':
        each(action.kind === 'stage' ? action.paths : null, (one) => {
          one.staged.push(...one.unstaged);
          one.unstaged = [];
        });
        return null;
      case 'unstage':
      case 'unstageAll':
        each(action.kind === 'unstage' ? action.paths : null, (one) => {
          one.unstaged.push(...one.staged);
          one.staged = [];
        });
        return null;
      case 'stageHunk':
      case 'unstageHunk': {
        const target = entry.files.find((one) => one.path === action.path);
        const [from, to] =
          action.kind === 'stageHunk'
            ? (['unstaged', 'staged'] as const)
            : (['staged', 'unstaged'] as const);
        const at = target?.[from].findIndex((one) => one.id === action.hunk) ?? -1;
        if (!target || at < 0) {
          return fail('changed');
        }
        target[to].push(...target[from].splice(at, 1));
        return null;
      }
      case 'discard': {
        const gone = entry.files.filter((one) => action.paths.includes(one.path));
        // Como el núcleo: una copia de lo cambiado y otra de lo nuevo.
        const fresh = (one: FakeFile) => one.status === 'untracked';
        for (const part of [gone.filter((one) => !fresh(one)), gone.filter(fresh)]) {
          if (part.length > 0) {
            const paths = part.map(({ path }) => path).join(', ');
            stash(entry, `Antes de descartar ${paths}`, structuredClone(part), true);
          }
        }
        each(action.paths, (one) => {
          one.unstaged = [];
        });
        prune(entry);
        return null;
      }
      case 'commit': {
        const staged = entry.files.filter((one) => one.staged.length > 0);
        if (!action.message.trim() && !action.amend) {
          return fail('invalid');
        }
        if (!state.author) {
          return fail('noAuthor');
        }
        if (staged.length === 0 && !action.amend) {
          return fail('nothingToCommit');
        }
        const secrets = staged.filter((one) => one.sensitive);
        if (secrets.length > 0 && !action.allowSecrets) {
          return fail('secrets', secrets.map((one) => one.path).join('\n'));
        }
        if (action.amend) {
          const tip = entry.history.find((one) => one.sha === branch?.sha);
          if (tip && action.message.trim()) {
            tip.message = action.message.split('\n')[0]!;
          }
        } else {
          addCommit(entry, action.message);
        }
        each(null, (one) => {
          one.staged = [];
          one.status = one.status === 'untracked' ? 'modified' : one.status;
        });
        prune(entry);
        return null;
      }
      case 'undoCommit': {
        const tip = entry.history.find((one) => one.sha === branch?.sha);
        if (!tip?.parents[0] || !branch) {
          return fail('nothingToCommit');
        }
        branch.sha = tip.parents[0];
        branch.ahead = Math.max(0, branch.ahead - 1);
        entry.history = entry.history.filter((one) => one !== tip);
        entry.files.push(fakeFile('src/carrito/deshecho.ts', 'modified', 'staged'));
        retip(entry);
        return null;
      }
      case 'createBranch':
      case 'trackBranch': {
        const remote = action.kind === 'trackBranch' ? action.remoteBranch : null;
        const name = remote ? remote.replace(/^[^/]+\//, '') : (action as { name: string }).name;
        if (named(name)) {
          return fail('branchExists');
        }
        if (!/^(?![-/.])[^\s~^:?*[\\]+$/.test(name)) {
          return fail('invalid');
        }
        const from = action.kind === 'createBranch' ? action.from : remote;
        const sha =
          state.remoteBranches.find((one) => one.name === from)?.sha ??
          named(from ?? '')?.sha ??
          from ??
          branch!.sha;
        state.branches.push({
          name,
          sha,
          current: false,
          upstream: remote,
          upstreamGone: false,
          ahead: 0,
          behind: 0,
          merged: true,
          updatedAt: 1_790_000_000,
        });
        state.remoteBranches = state.remoteBranches.filter((one) => one.name !== remote);
        if (action.kind === 'trackBranch' || action.switch) {
          switchTo(name);
        }
        retip(entry);
        return null;
      }
      case 'switchBranch':
        if (!named(action.name)) {
          return fail('changed');
        }
        if (action.name.startsWith('arreglo/') && entry.files.length > 0) {
          return fail('dirtyTree', 'error: Your local changes would be overwritten by checkout');
        }
        switchTo(action.name);
        return null;
      case 'renameBranch': {
        const target = named(action.name);
        if (!target || named(action.newName)) {
          return fail(target ? 'branchExists' : 'changed');
        }
        target.name = action.newName;
        retip(entry);
        return null;
      }
      case 'deleteBranch': {
        const target = named(action.name);
        if (!target || target.current) {
          return fail('invalid');
        }
        if (!target.merged && !action.force) {
          return fail('branchNotMerged');
        }
        state.branches = state.branches.filter((one) => one !== target);
        retip(entry);
        return null;
      }
      case 'merge':
        addCommit(entry, `Fusiona ${action.branch} en ${branch!.name}`);
        return null;
      case 'rebase':
        return null;
      case 'cherryPick':
      case 'revert': {
        const source = entry.history.find((one) => one.sha === action.sha);
        addCommit(
          entry,
          action.kind === 'revert' ? `Revierte «${source?.message}»` : (source?.message ?? ''),
        );
        return null;
      }
      case 'resetTo':
        branch!.sha = action.sha;
        entry.history = entry.history.slice(
          Math.max(
            0,
            entry.history.findIndex((one) => one.sha === action.sha),
          ),
        );
        retip(entry);
        return null;
      case 'resolveConflict': {
        const target = entry.files.find((one) => one.path === action.path);
        if (!target) {
          return fail('changed');
        }
        target.conflicted = false;
        target.status = 'modified';
        target.staged = fakeFile(target.path, 'modified', 'staged').staged;
        target.unstaged = [];
        return null;
      }
      case 'continueOperation':
        if (entry.files.some((one) => one.conflicted)) {
          return fail('conflicts');
        }
        state.operation = null;
        entry.files = entry.files.filter((one) => one.staged.length === 0);
        addCommit(entry, 'Fusiona los cambios resueltos');
        return null;
      case 'abortOperation':
        state.operation = null;
        entry.files = [];
        return null;
      case 'fetch':
      case 'pull':
      case 'push':
      case 'pushTag': {
        if (state.remotes.length === 0) {
          return fail('noRemote');
        }
        if (sample().agentEmpty && !action.anyKey) {
          return fail('agentEmpty', 'The agent has no identities.');
        }
        state.fetchedAt = Math.floor(Date.now() / 1000);
        if (!branch || action.kind === 'fetch' || action.kind === 'pushTag') {
          return null;
        }
        if (action.kind === 'push') {
          if (branch.behind > 0 && !action.replace) {
            return fail('remoteAhead', '! [rejected] main -> main (fetch first)');
          }
          branch.ahead = 0;
          branch.behind = 0;
          branch.upstream = `origin/${branch.name}`;
          state.lastPushed = true;
          return null;
        }
        if (action.mode === 'fastForward' && branch.ahead > 0 && branch.behind > 0) {
          return fail('diverged', 'fatal: Not possible to fast-forward, aborting.');
        }
        branch.behind = 0;
        return null;
      }
      case 'stashSave': {
        const taken = entry.files.filter(
          (one) => !one.conflicted && (action.untracked || one.status !== 'untracked'),
        );
        if (taken.length === 0) {
          return fail('nothingToCommit');
        }
        stash(entry, action.message || `Trabajo a medias en ${branch?.name}`, taken, false);
        entry.files = entry.files.filter((one) => !taken.includes(one));
        return null;
      }
      case 'stashApply': {
        if (!state.stashes.some((one) => one.sha === action.sha)) {
          return fail('changed');
        }
        for (const one of saved.get(action.sha) ?? [fakeFile('src/filtro.ts', 'modified')]) {
          entry.files = [...entry.files.filter((other) => other.path !== one.path), one];
        }
        if (action.remove) {
          state.stashes = state.stashes.filter((one) => one.sha !== action.sha);
        }
        return null;
      }
      case 'stashDrop':
        state.stashes = state.stashes.filter((one) => one.sha !== action.sha);
        return null;
      case 'createTag':
        state.tags.unshift({ name: action.name, sha: action.sha });
        retip(entry);
        return null;
      case 'deleteTag':
        state.tags = state.tags.filter((one) => one.name !== action.name);
        retip(entry);
        return null;
      case 'squashMerge':
        if (entry.files.some((one) => one.staged.length > 0)) {
          return fail('dirtyTree');
        }
        entry.files.push(fakeFile('src/carrito/unido.ts', 'added', 'staged'));
        return null;
      case 'cherryPickMany':
        for (const sha of action.shas) {
          addCommit(entry, entry.history.find((one) => one.sha === sha)?.message ?? '');
        }
        return null;
      case 'restoreFile':
        entry.files = [
          ...entry.files.filter((one) => one.path !== action.path),
          fakeFile(action.path, 'modified'),
        ];
        return null;
      case 'deleteRemoteBranch':
        if (sample().agentEmpty && !action.anyKey) {
          return fail('agentEmpty', 'The agent has no identities.');
        }
        state.remoteBranches = state.remoteBranches.filter((one) => one.name !== action.name);
        for (const one of state.branches) {
          if (one.upstream === action.name) {
            one.upstreamGone = true;
          }
        }
        for (const commit of entry.history) {
          commit.remoteBranches = commit.remoteBranches.filter((name) => name !== action.name);
        }
        return null;
      case 'removeWorktree':
        state.worktrees = state.worktrees.filter((one) => one.id !== action.worktree);
        if (state.worktrees.length === 1) {
          state.worktrees = [];
        }
        return null;
      case 'stageLines':
      case 'unstageLines': {
        const target = entry.files.find((one) => one.path === action.path);
        const [from, to] =
          action.kind === 'stageLines'
            ? (['unstaged', 'staged'] as const)
            : (['staged', 'unstaged'] as const);
        const at = target?.[from].findIndex((one) => one.id === action.hunk) ?? -1;
        if (!target || at < 0) {
          return fail('changed');
        }
        const { id, hunk } = target[from][at]!;
        const moved = hunk.lines.filter(
          (line, index) => line.kind === 'context' || action.lines.includes(index),
        );
        const left = hunk.lines.filter((_, index) => !action.lines.includes(index));
        target[to].push({ id: `${id}+${made++}`, hunk: { ...hunk, lines: moved } });
        const rest = left.some((line) => line.kind !== 'context')
          ? [{ id, hunk: { ...hunk, lines: left } }]
          : [];
        target[from].splice(at, 1, ...rest);
        return null;
      }
      case 'discardHunk': {
        const target = entry.files.find((one) => one.path === action.path);
        const at = target?.unstaged.findIndex((one) => one.id === action.hunk) ?? -1;
        if (!target || at < 0) {
          return fail('changed');
        }
        stash(entry, `Antes de descartar ${target.path}`, [structuredClone(target)], true);
        target.unstaged.splice(at, 1);
        prune(entry);
        return null;
      }
      case 'saveConflict': {
        const target = entry.files.find((one) => one.path === action.path);
        if (!target || action.version !== fakeConflict(action.path).version) {
          return fail('changed');
        }
        target.conflicted = false;
        target.status = 'modified';
        target.staged = fakeFile(target.path, 'modified', 'staged').staged;
        target.unstaged = [];
        return null;
      }
      case 'rebaseInteractive': {
        const below = entry.history.findIndex((one) => one.sha === action.base);
        if (below < 0 || !branch) {
          return fail('changed');
        }
        let parent = action.base;
        const redone: LocalCommit[] = [];
        for (const step of action.steps) {
          const source = entry.history.find((one) => one.sha === step.sha);
          if (!source) {
            return fail('changed');
          }
          if (step.choice === 'pick' || step.choice === 'reword') {
            const commit = {
              ...source,
              sha: fakeSha(made++),
              parents: [parent],
              message: step.message?.split('\n')[0] ?? source.message,
            };
            redone.unshift(commit);
            parent = commit.sha;
          }
        }
        entry.history = [...redone, ...entry.history.slice(below)];
        branch.sha = parent;
        retip(entry);
        return null;
      }
      case 'ignore': {
        const folder = action.path.slice(0, action.path.lastIndexOf('/') + 1);
        const extension = action.path.slice(action.path.lastIndexOf('.'));
        const matches = (path: string) =>
          action.scope === 'file'
            ? path === action.path
            : action.scope === 'folder'
              ? path.startsWith(folder)
              : path.endsWith(extension);
        entry.files = entry.files.filter(
          (one) => !matches(one.path) || (one.status !== 'untracked' && !action.untrack),
        );
        entry.files.push(fakeFile('.gitignore', 'modified'));
        return null;
      }
      default:
        return fail('notPossible');
    }
  };

  const changedOf = (entry: FakeRepo, path: string, hunks: FakeFile['staged']) => {
    const known = entry.files.find((one) => one.path === path);
    const lines = hunks.flatMap((one) => one.hunk.lines);
    return {
      path,
      previousPath: known?.previousPath ?? null,
      status:
        known?.status === 'untracked' || known?.status === 'added'
          ? ('added' as const)
          : known?.status === 'deleted'
            ? ('removed' as const)
            : ('modified' as const),
      additions: lines.filter((line) => line.kind === 'added').length,
      deletions: lines.filter((line) => line.kind === 'removed').length,
      diff: known?.sensitive
        ? { kind: 'withheld' as const, reason: 'secretsFile' as const }
        : { kind: 'lines' as const, hunks: hunks.map((one) => one.hunk), truncated: false },
    };
  };

  return {
    localRepos: () => answer('localRepos', list),
    findLocalRepos: () =>
      answer('findLocalRepos', () => ({
        folder: '~/proyectos',
        truncated: false,
        repos: ['tienda-web', 'api-pagos', 'panel-interno'].map((name, index) => ({
          id: `found-${index}`,
          name,
          folder: `~/proyectos/${name}`,
          added: sample().repos.some((each) => each.repo.name === name),
        })),
      })),
    addLocalRepos: (ids) =>
      answer('addLocalRepos', () => {
        const names = ['tienda-web', 'api-pagos', 'panel-interno'];
        const source = gitSample();
        for (const id of ids) {
          const name = names[Number(id.replace('found-', ''))]!;
          if (!sample().repos.some((each) => each.repo.name === name)) {
            const known = source.repos.find((each) => each.repo.name === name) ?? source.repos[2]!;
            sample().repos.push({
              ...known,
              repo: { ...known.repo, id: `local-${made++}`, name, folder: `~/proyectos/${name}` },
            });
          }
        }
        return list();
      }),
    removeLocalRepo: (id) =>
      answer('removeLocalRepo', () => {
        sample().repos = sample().repos.filter((each) => each.repo.id !== id);
        return list();
      }),
    groupLocalRepos: (ids, group) =>
      answer('groupLocalRepos', () => {
        for (const each of sample().repos) {
          if (ids.includes(each.repo.id)) {
            each.repo.group = group;
          }
        }
        return list();
      }),
    cloneRepo: (repoId) =>
      answer('cloneRepo', () => {
        const known = gitSample().repos[2]!;
        const name = repoId.split(/[/:]/).pop() || 'clonado';
        const entry = {
          ...known,
          repo: { ...known.repo, id: `local-${made++}`, name, folder: `~/proyectos/${name}` },
        };
        sample().repos.push(entry);
        return { kind: 'done' as const, repo: summary(entry) };
      }),
    gitState: (id) =>
      answer('gitState', (): GitOutcome => {
        const entry = find(id);
        return entry.repo.problem
          ? { kind: 'failed', problem: 'repoUnavailable', output: null, state: null }
          : { kind: 'done', state: snapshot(entry) };
      }),
    localHistory: (id, limit, path, focused = false) =>
      answer('localHistory', () => {
        const whole = find(id).history;
        const all = focused ? whole.filter((commit) => commit.parents.length < 2) : whole;
        const commits = path === null ? all : all.filter((_, index) => index % 7 === 0);
        return { commits: commits.slice(0, limit), truncated: commits.length > limit };
      }),
    localCommit: (id, sha) =>
      answer('localCommit', () => {
        const entry = find(id);
        const commit = entry.history.find((each) => each.sha === sha) ?? notFound();
        const paths = ['src/carrito/total.ts', 'src/carrito/total.test.ts', 'docs/arranque.md'];
        return {
          sha,
          parents: commit.parents,
          title: commit.message.split('\n')[0]!,
          body: 'El redondeo se hacía en cada línea y el total podía desviarse un céntimo.',
          author: commit.author,
          date: commit.date,
          files: paths.map((path, index) =>
            changedOf(entry, path, fakeFile(path, 'modified', 'staged', index + 1).staged),
          ),
          moreFiles: false,
          url: entry.repo.github ? `https://github.com/${entry.repo.github}/commit/${sha}` : null,
        };
      }),
    localDiff: (id, area, path, spaces = true) =>
      answer('localDiff', () => {
        const entry = find(id);
        const known = entry.files.find((each) => each.path === path) ?? notFound();
        const hunks = known[area];
        return {
          file: changedOf(entry, path, hunks),
          hunks:
            !spaces || known.sensitive || known.status === 'untracked'
              ? []
              : hunks.map((one) => one.id),
        };
      }),
    blame: (id, path) =>
      answer('blame', () => {
        const entry = find(id);
        const sensitive = entry.files.some((each) => each.path === path && each.sensitive);
        return {
          withheld: sensitive,
          truncated: false,
          lines: sensitive
            ? []
            : Array.from({ length: 120 }, (_, index) => {
                const commit = entry.history[Math.floor(index / 8) % entry.history.length]!;
                const unsaved = index === 3;
                return {
                  line: index + 1,
                  sha: unsaved ? null : commit.sha,
                  author: unsaved ? '' : commit.author,
                  date: unsaved ? null : commit.date,
                  message: unsaved ? '' : commit.message,
                  text: index % 8 === 0 ? 'export function total(lines) {' : '  return sum(lines);',
                };
              }),
        };
      }),
    rebasePlan: (id, base) => answer('rebasePlan', () => fakePlan(find(id), base)),
    conflictFile: (_, path) => answer('conflictFile', () => fakeConflict(path)),
    mergePreview: (_, branch) => answer('mergePreview', () => fakePreview(branch)),
    compareCommits: (id) =>
      answer('compareCommits', () => {
        const entry = find(id);
        const path = 'src/carrito/total.ts';
        return fakeCompare([
          changedOf(entry, path, fakeFile(path, 'modified', 'staged', 1).staged),
        ]);
      }),
    reviewRepo: (_, scope) => answer('reviewRepo', () => fakeReview(scope)),
    checkDependencies: () => answer('checkDependencies', fakeDependencies),
    lostCommits: () => answer('lostCommits', () => fakeLost(Math.floor(Date.now() / 1000))),
    searchLocalCode: (id, text) =>
      answer('searchLocalCode', () => {
        const commits = find(id).history;
        return {
          shas: commits.filter((_, at) => at % 3 === text.length % 3).map(({ sha }) => sha),
          searched: commits.length,
          complete: true,
        };
      }),
    savePatch: () => answer('savePatch', () => 'suma-el-iva-al-total.patch'),
    applyPatch: (id) =>
      answer('applyPatch', (): GitOutcome => ({ kind: 'done', state: snapshot(find(id)) })),
    addWorktree: (id, branch) =>
      answer('addWorktree', (): GitOutcome => {
        const entry = find(id);
        const { repo, state } = entry;
        const tree = (name: string, on: string | null, main: boolean): GitWorktree => ({
          id: `tree-${made++}`,
          name,
          folder: `~/proyectos/${name}`,
          branch: on,
          current: main,
          main,
          locked: false,
          missing: false,
        });
        if (state.worktrees.length === 0) {
          state.worktrees = [tree(repo.name, current(entry)?.name ?? null, true)];
        }
        state.worktrees.push(tree(`${repo.name}-${branch.replaceAll('/', '-')}`, branch, false));
        return { kind: 'done', state: snapshot(entry) };
      }),
    openWorktree: (id, worktree) =>
      answer('openWorktree', () => {
        const entry = find(id);
        const tree = entry.state.worktrees.find((one) => one.id === worktree) ?? notFound();
        const known = sample().repos.find((each) => each.repo.name === tree.name);
        if (known) {
          return summary(known);
        }
        const copy = structuredClone(entry);
        copy.repo = { ...copy.repo, id: `local-${made++}`, name: tree.name, folder: tree.folder };
        sample().repos.push(copy);
        return summary(copy);
      }),
    gitAct: (id, action) =>
      answer('gitAct', (): GitOutcome => {
        const entry = find(id);
        const failure = perform(entry, action);
        return failure
          ? { kind: 'failed', ...failure, state: snapshot(entry) }
          : { kind: 'done', state: snapshot(entry) };
      }),
    cancelGit: () => answer('cancelGit', () => undefined),
    openLocalFolder: () => answer('openLocalFolder', () => undefined),
    localApps: () =>
      answer('localApps', () => [
        { id: 'code', name: 'Visual Studio Code', kind: 'editor' as const },
        { id: 'zed', name: 'Zed', kind: 'editor' as const },
        { id: 'gnome-terminal', name: 'Terminal de GNOME', kind: 'terminal' as const },
      ]),
    openLocalIn: () => answer('openLocalIn', () => undefined),
    createLocalRepo: (name) =>
      answer('createLocalRepo', () => {
        const known = gitSample().repos[2]!;
        const entry = {
          ...known,
          history: [],
          files: [],
          repo: { ...known.repo, id: `local-${made++}`, name, folder: `~/proyectos/${name}` },
        };
        sample().repos.push(entry);
        return { kind: 'done' as const, repo: summary(entry) };
      }),
    commitHelp: () =>
      answer('commitHelp', () => ({
        template: null,
        people: [
          { id: 'p1', name: 'Bruno Ejemplo' },
          { id: 'p2', name: 'Carla Ejemplo' },
        ],
      })),
    pullPreview: (id, base) =>
      answer('pullPreview', () => {
        const entry = find(id);
        const commits = entry.history.slice(0, 3);
        const branch = current(entry)?.name ?? 'main';
        return {
          start: entry.history[3]?.sha ?? commits[0]!.sha,
          head: commits[0]!.sha,
          commits: commits.map((commit) => ({
            sha: commit.sha,
            title: commit.message.split('\n')[0]!,
          })),
          moreCommits: false,
          merge: { ...fakePreview(base), own: commits.length },
          target: entry.repo.github
            ? {
                branch,
                base: base.replace('origin/', ''),
                inSync: true,
                url: `https://github.com/${entry.repo.github}/compare/${base.replace('origin/', '')}...${branch}?expand=1`,
              }
            : null,
        };
      }),
    localImages: () =>
      answer('localImages', () => ({
        before: { kind: 'image' as const, mime: 'image/png', data: SAMPLE_PIXEL },
        after: { kind: 'image' as const, mime: 'image/png', data: SAMPLE_PIXEL },
      })),
  };
}
