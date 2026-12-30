/** Lo que responde el núcleo en «Git local», comprobado contra el contrato. */
import { z } from 'zod';
import type { Blame } from '../bindings/Blame';
import type { CloneOutcome } from '../bindings/CloneOutcome';
import type { FoundRepos } from '../bindings/FoundRepos';
import type { GitOutcome } from '../bindings/GitOutcome';
import type { LocalCommitDetail } from '../bindings/LocalCommitDetail';
import type { LocalFileDiff } from '../bindings/LocalFileDiff';
import type { LocalHistory } from '../bindings/LocalHistory';
import type { LocalRepos } from '../bindings/LocalRepos';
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
