/** Lo que responde el núcleo en «Git local», comprobado contra el contrato. */
import { z } from 'zod/mini';
import type { Blame } from '../bindings/Blame';
import type { CloneOutcome } from '../bindings/CloneOutcome';
import type { CodeSearch } from '../bindings/CodeSearch';
import type { CommitHelp } from '../bindings/CommitHelp';
import type { ConflictFile } from '../bindings/ConflictFile';
import type { FoundRepos } from '../bindings/FoundRepos';
import type { GitCompare } from '../bindings/GitCompare';
import type { GitDependencyReport } from '../bindings/GitDependencyReport';
import type { GitImages } from '../bindings/GitImages';
import type { GitOutcome } from '../bindings/GitOutcome';
import type { GitReview } from '../bindings/GitReview';
import type { LocalApp } from '../bindings/LocalApp';
import type { LocalCommitDetail } from '../bindings/LocalCommitDetail';
import type { LocalFileDiff } from '../bindings/LocalFileDiff';
import type { LocalHistory } from '../bindings/LocalHistory';
import type { LocalRepo } from '../bindings/LocalRepo';
import type { LocalRepos } from '../bindings/LocalRepos';
import type { LostCommits } from '../bindings/LostCommits';
import type { MergePreview } from '../bindings/MergePreview';
import type { PullPreview } from '../bindings/PullPreview';
import type { RebasePlan } from '../bindings/RebasePlan';
import { changedFile, contract } from './schemas';

const time = z.nullable(z.number());
const count = z.number();
const strings = z.array(z.string());

const localRepo = z.object({
  id: z.string(),
  name: z.string(),
  folder: z.string(),
  branch: z.nullable(z.string()),
  ahead: count,
  behind: count,
  changed: count,
  conflicts: count,
  github: z.nullable(z.string()),
  group: z.nullable(z.string()),
  problem: z.nullable(z.enum(['missing', 'notARepo', 'notTrusted', 'unreadable'])),
});

export const localRepoSchema = contract<LocalRepo>()(localRepo);

export const localReposSchema = contract<LocalRepos>()(
  z.object({ gitVersion: z.nullable(z.string()), repos: z.array(localRepo) }),
);

export const foundReposSchema = contract<FoundRepos>()(
  z.object({
    folder: z.nullable(z.string()),
    repos: z.array(
      z.object({ id: z.string(), name: z.string(), folder: z.string(), added: z.boolean() }),
    ),
    truncated: z.boolean(),
  }),
);

const problem = z.enum([
  'gitMissing',
  'repoUnavailable',
  'invalid',
  'changed',
  'nothingToCommit',
  'noAuthor',
  'secrets',
  'signingFailed',
  'hookFailed',
  'conflicts',
  'dirtyTree',
  'ignoredFiles',
  'notPossible',
  'patchRejected',
  'branchExists',
  'branchNotMerged',
  'remoteAhead',
  'diverged',
  'noRemote',
  'agentEmpty',
  'authFailed',
  'network',
  'rejected',
  'timedOut',
  'cancelled',
  'locked',
  'failed',
]);

export const cloneOutcomeSchema = contract<CloneOutcome>()(
  z.discriminatedUnion('kind', [
    z.object({ kind: z.literal('done'), repo: localRepo }),
    z.object({ kind: z.literal('noFolder') }),
    z.object({ kind: z.literal('failed'), problem, output: z.nullable(z.string()) }),
  ]),
);

const file = z.object({
  path: z.string(),
  previousPath: z.nullable(z.string()),
  status: z.enum([
    'added',
    'modified',
    'deleted',
    'renamed',
    'untracked',
    'typeChanged',
    'conflicted',
  ]),
  sensitive: z.boolean(),
});

const undo = z.nullable(
  z.object({
    token: z.string(),
    step: z.enum([
      'commit',
      'amend',
      'undoCommit',
      'switchBranch',
      'createBranch',
      'renameBranch',
      'deleteBranch',
      'merge',
      'rebase',
      'cherryPick',
      'revert',
      'reset',
      'pull',
    ]),
    subject: z.string(),
    pushed: z.boolean(),
  }),
);

const state = z.object({
  repo: localRepo,
  head: z.nullable(z.string()),
  upstream: z.nullable(z.string()),
  operation: z.nullable(z.enum(['merge', 'rebase', 'cherryPick', 'revert'])),
  staged: z.array(file),
  unstaged: z.array(file),
  conflicts: z.array(file),
  truncated: z.boolean(),
  branches: z.array(
    z.object({
      name: z.string(),
      sha: z.string(),
      current: z.boolean(),
      upstream: z.nullable(z.string()),
      upstreamGone: z.boolean(),
      ahead: count,
      behind: count,
      merged: z.boolean(),
      updatedAt: time,
    }),
  ),
  remoteBranches: z.array(z.object({ name: z.string(), sha: z.string() })),
  remotes: strings,
  tags: z.array(z.object({ name: z.string(), sha: z.string() })),
  stashes: z.array(
    z.object({ sha: z.string(), message: z.string(), createdAt: z.number(), backup: z.boolean() }),
  ),
  author: z.nullable(z.string()),
  signs: z.boolean(),
  lastMessage: z.nullable(z.string()),
  lastPushed: z.boolean(),
  fetchedAt: time,
  undo,
  redo: undo,
  worktrees: z.array(
    z.object({
      id: z.string(),
      name: z.string(),
      folder: z.string(),
      branch: z.nullable(z.string()),
      current: z.boolean(),
      main: z.boolean(),
      locked: z.boolean(),
      missing: z.boolean(),
    }),
  ),
});

export const gitOutcomeSchema = contract<GitOutcome>()(
  z.discriminatedUnion('kind', [
    z.object({ kind: z.literal('done'), state }),
    z.object({
      kind: z.literal('failed'),
      problem,
      output: z.nullable(z.string()),
      state: z.nullable(state),
    }),
  ]),
);

export const localHistorySchema = contract<LocalHistory>()(
  z.object({
    commits: z.array(
      z.object({
        sha: z.string(),
        parents: strings,
        message: z.string(),
        author: z.string(),
        date: z.number(),
        branches: strings,
        remoteBranches: strings,
        tags: strings,
      }),
    ),
    truncated: z.boolean(),
  }),
);

export const localCommitSchema = contract<LocalCommitDetail>()(
  z.object({
    sha: z.string(),
    parents: strings,
    title: z.string(),
    body: z.string(),
    author: z.string(),
    date: z.number(),
    files: z.array(changedFile),
    moreFiles: z.boolean(),
    url: z.nullable(z.string()),
  }),
);

export const localDiffSchema = contract<LocalFileDiff>()(
  z.object({ file: changedFile, hunks: strings }),
);

export const blameSchema = contract<Blame>()(
  z.object({
    lines: z.array(
      z.object({
        line: z.number(),
        sha: z.nullable(z.string()),
        author: z.string(),
        date: time,
        message: z.string(),
        text: z.string(),
      }),
    ),
    withheld: z.boolean(),
    truncated: z.boolean(),
  }),
);

export const rebasePlanSchema = contract<RebasePlan>()(
  z.object({
    commits: z.array(
      z.object({
        sha: z.string(),
        message: z.string(),
        author: z.string(),
        date: z.number(),
        pushed: z.boolean(),
      }),
    ),
    block: z.nullable(z.enum(['merges', 'tooMany', 'notBelow', 'nothing', 'busy'])),
  }),
);

export const conflictFileSchema = contract<ConflictFile>()(
  z.object({
    path: z.string(),
    version: z.string(),
    pieces: z.array(
      z.discriminatedUnion('kind', [
        z.object({ kind: z.literal('same'), text: z.string() }),
        z.object({
          kind: z.literal('conflict'),
          current: z.string(),
          base: z.nullable(z.string()),
          incoming: z.string(),
        }),
      ]),
    ),
    currentLabel: z.string(),
    incomingLabel: z.string(),
    block: z.nullable(z.enum(['binary', 'tooBig', 'encoding', 'deleted', 'sensitive', 'special'])),
  }),
);

const mergePreview = z.object({
  known: z.boolean(),
  incoming: count,
  own: count,
  conflicts: strings,
});

export const mergePreviewSchema = contract<MergePreview>()(mergePreview);

export const pullPreviewSchema = contract<PullPreview>()(
  z.object({
    start: z.string(),
    head: z.string(),
    commits: z.array(z.object({ sha: z.string(), title: z.string() })),
    moreCommits: z.boolean(),
    merge: mergePreview,
    target: z.nullable(
      z.object({ branch: z.string(), base: z.string(), inSync: z.boolean(), url: z.string() }),
    ),
  }),
);

export const commitHelpSchema = contract<CommitHelp>()(
  z.object({
    template: z.nullable(z.string()),
    people: z.array(z.object({ id: z.string(), name: z.string() })),
  }),
);

export const localAppsSchema = contract<LocalApp[]>()(
  z.array(z.object({ id: z.string(), name: z.string(), kind: z.enum(['editor', 'terminal']) })),
);

const imageSide = z.discriminatedUnion('kind', [
  z.object({ kind: z.literal('missing') }),
  z.object({ kind: z.literal('other') }),
  z.object({ kind: z.literal('tooBig') }),
  z.object({ kind: z.literal('image'), mime: z.string(), data: z.string() }),
]);

export const gitImagesSchema = contract<GitImages>()(
  z.object({ before: imageSide, after: imageSide }),
);

export const gitCompareSchema = contract<GitCompare>()(
  z.object({ files: z.array(changedFile), moreFiles: z.boolean(), ahead: count, behind: count }),
);

export const codeSearchSchema = contract<CodeSearch>()(
  z.object({ shas: strings, searched: count, complete: z.boolean() }),
);

export const patchNameSchema = z.nullable(z.string());

export const lostCommitsSchema = contract<LostCommits>()(
  z.object({
    commits: z.array(
      z.object({ sha: z.string(), message: z.string(), author: z.string(), date: z.number() }),
    ),
    truncated: z.boolean(),
  }),
);

const severity = z.enum(['low', 'medium', 'high', 'critical']);
const ecosystem = z.enum(['npm', 'rust', 'pip', 'go', 'composer', 'rubygems', 'nuget', 'pub']);

export const gitReviewSchema = contract<GitReview>()(
  z.object({
    commits: z.number(),
    findings: z.array(
      z.object({
        kind: z.enum([
          'secret',
          'sensitiveFile',
          'untrustedCode',
          'broadPermissions',
          'unpinnedAction',
          'leakedSecret',
          'leakedFile',
          'scriptInjection',
          'hardcodedPassword',
          'insecureTls',
          'codeInjection',
          'unsafeHtml',
          'openSettings',
          'weakCrypto',
          'unsafeContainer',
          'unpinnedImage',
        ]),
        severity,
        path: z.string(),
        line: z.nullable(z.number()),
        commit: z.nullable(z.string()),
        onlyHistory: z.boolean(),
        detail: z.nullable(z.string()),
      }),
    ),
    more: z.number(),
    complete: z.boolean(),
    lockfiles: z.array(z.object({ path: z.string(), ecosystem, packages: z.number() })),
    unread: z.array(z.string()),
  }),
);

export const gitDependencyReportSchema = contract<GitDependencyReport>()(
  z.object({
    packages: z.number(),
    skipped: z.number(),
    vulnerabilities: z.array(
      z.object({
        ecosystem,
        package: z.string(),
        version: z.string(),
        paths: z.array(z.string()),
        ghsa: z.string(),
        cve: z.nullable(z.string()),
        severity: z.nullable(severity),
        summary: z.string(),
        url: z.string(),
        malware: z.boolean(),
        fixed: z.nullable(z.string()),
      }),
    ),
    complete: z.boolean(),
  }),
);
