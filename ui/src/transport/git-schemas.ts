/** Lo que responde el núcleo en «Git local», comprobado contra el contrato. */
import { z } from 'zod';
import type { Blame } from '../bindings/Blame';
import type { CloneOutcome } from '../bindings/CloneOutcome';
import type { ConflictFile } from '../bindings/ConflictFile';
import type { FoundRepos } from '../bindings/FoundRepos';
import type { GitCompare } from '../bindings/GitCompare';
import type { GitDependencyReport } from '../bindings/GitDependencyReport';
import type { GitOutcome } from '../bindings/GitOutcome';
import type { GitReview } from '../bindings/GitReview';
import type { LocalCommitDetail } from '../bindings/LocalCommitDetail';
import type { LocalFileDiff } from '../bindings/LocalFileDiff';
import type { LocalHistory } from '../bindings/LocalHistory';
import type { LocalRepo } from '../bindings/LocalRepo';
import type { LocalRepos } from '../bindings/LocalRepos';
import type { LostCommits } from '../bindings/LostCommits';
import type { MergePreview } from '../bindings/MergePreview';
import type { RebasePlan } from '../bindings/RebasePlan';
import { changedFile, contract } from './schemas';

const time = z.number().nullable();
const count = z.number();
const strings = z.array(z.string());

const localRepo = z.object({
  id: z.string(),
  name: z.string(),
  folder: z.string(),
  branch: z.string().nullable(),
  ahead: count,
  behind: count,
  changed: count,
  conflicts: count,
  github: z.string().nullable(),
  problem: z.enum(['missing', 'notARepo', 'notTrusted', 'unreadable']).nullable(),
});

export const localRepoSchema = contract<LocalRepo>()(localRepo);

export const localReposSchema = contract<LocalRepos>()(
  z.object({ gitVersion: z.string().nullable(), repos: z.array(localRepo) }),
);

export const foundReposSchema = contract<FoundRepos>()(
  z.object({
    folder: z.string().nullable(),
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
    z.object({ kind: z.literal('failed'), problem, output: z.string().nullable() }),
  ]),
);

const file = z.object({
  path: z.string(),
  previousPath: z.string().nullable(),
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

const undo = z
  .object({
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
  })
  .nullable();

const state = z.object({
  repo: localRepo,
  head: z.string().nullable(),
  upstream: z.string().nullable(),
  operation: z.enum(['merge', 'rebase', 'cherryPick', 'revert']).nullable(),
  staged: z.array(file),
  unstaged: z.array(file),
  conflicts: z.array(file),
  truncated: z.boolean(),
  branches: z.array(
    z.object({
      name: z.string(),
      sha: z.string(),
      current: z.boolean(),
      upstream: z.string().nullable(),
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
  author: z.string().nullable(),
  signs: z.boolean(),
  lastMessage: z.string().nullable(),
  lastPushed: z.boolean(),
  fetchedAt: time,
  undo,
  redo: undo,
  worktrees: z.array(
    z.object({
      id: z.string(),
      name: z.string(),
      folder: z.string(),
      branch: z.string().nullable(),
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
      output: z.string().nullable(),
      state: state.nullable(),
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
    url: z.string().nullable(),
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
        sha: z.string().nullable(),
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
    block: z.enum(['merges', 'tooMany', 'notBelow', 'nothing', 'busy']).nullable(),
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
          base: z.string().nullable(),
          incoming: z.string(),
        }),
      ]),
    ),
    currentLabel: z.string(),
    incomingLabel: z.string(),
    block: z.enum(['binary', 'tooBig', 'encoding', 'deleted', 'sensitive', 'special']).nullable(),
  }),
);

export const mergePreviewSchema = contract<MergePreview>()(
  z.object({ known: z.boolean(), incoming: count, own: count, conflicts: strings }),
);

export const gitCompareSchema = contract<GitCompare>()(
  z.object({ files: z.array(changedFile), moreFiles: z.boolean(), ahead: count, behind: count }),
);

export const lostCommitsSchema = contract<LostCommits>()(
  z.object({
    commits: z.array(
      z.object({ sha: z.string(), message: z.string(), author: z.string(), date: z.number() }),
    ),
    truncated: z.boolean(),
  }),
);

const severity = z.enum(['low', 'medium', 'high', 'critical']);
const ecosystem = z.enum(['npm', 'rust', 'pip', 'go', 'composer', 'rubygems', 'nuget']);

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
        ]),
        severity,
        path: z.string(),
        line: z.number().nullable(),
        commit: z.string().nullable(),
        onlyHistory: z.boolean(),
        detail: z.string().nullable(),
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
        cve: z.string().nullable(),
        severity: severity.nullable(),
        summary: z.string(),
        url: z.string(),
        malware: z.boolean(),
        fixed: z.string().nullable(),
      }),
    ),
    complete: z.boolean(),
  }),
);
