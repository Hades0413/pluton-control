/** Las órdenes de «Git local». Las validaciones van en su propio trozo. */
import type { InvokeArgs } from '@tauri-apps/api/core';
import { z } from 'zod/mini';
import type { GitTransport } from './git';

type Call = <T>(command: string, schema: z.ZodMiniType<T>, args?: InvokeArgs) => Promise<T>;

export function gitTransport(call: Call): GitTransport {
  const run = async (command: string, args?: InvokeArgs) => {
    await call(command, z.null(), args);
  };
  const schemas = () => import('./git-schemas');
  return {
    localRepos: async () => call('list_local_repos', (await schemas()).localReposSchema),
    findLocalRepos: async () => call('find_local_repos', (await schemas()).foundReposSchema),
    addLocalRepos: async (ids) =>
      call('add_local_repos', (await schemas()).localReposSchema, { ids }),
    removeLocalRepo: async (id) =>
      call('remove_local_repo', (await schemas()).localReposSchema, { id }),
    cloneRepo: async (repoId, ssh) =>
      call('clone_repo', (await schemas()).cloneOutcomeSchema, { repoId, ssh }),
    gitState: async (id) => call('get_git_state', (await schemas()).gitOutcomeSchema, { id }),
    localHistory: async (id, limit, path) =>
      call('get_local_history', (await schemas()).localHistorySchema, { id, limit, path }),
    localCommit: async (id, sha) =>
      call('get_local_commit', (await schemas()).localCommitSchema, { id, sha }),
    localDiff: async (id, area, path) =>
      call('get_local_diff', (await schemas()).localDiffSchema, { id, area, path }),
    blame: async (id, path) => call('get_blame', (await schemas()).blameSchema, { id, path }),
    rebasePlan: async (id, base) =>
      call('get_rebase_plan', (await schemas()).rebasePlanSchema, { id, base }),
    conflictFile: async (id, path) =>
      call('get_conflict', (await schemas()).conflictFileSchema, { id, path }),
    mergePreview: async (id, branch) =>
      call('preview_merge', (await schemas()).mergePreviewSchema, { id, branch }),
    compareCommits: async (id, from, to) =>
      call('compare_commits', (await schemas()).gitCompareSchema, { id, from, to }),
    lostCommits: async (id) =>
      call('get_lost_commits', (await schemas()).lostCommitsSchema, { id }),
    addWorktree: async (id, branch) =>
      call('add_worktree', (await schemas()).gitOutcomeSchema, { id, branch }),
    openWorktree: async (id, worktree) =>
      call('open_worktree', (await schemas()).localRepoSchema, { id, worktree }),
    reviewRepo: async (id, scope) =>
      call('review_repo', (await schemas()).gitReviewSchema, { id, scope }),
    checkDependencies: async (id) =>
      call('check_dependencies', (await schemas()).gitDependencyReportSchema, { id }),
    gitAct: async (id, action) =>
      call('git_act', (await schemas()).gitOutcomeSchema, { id, action }),
    cancelGit: (id) => run('cancel_git', { id }),
    openLocalFolder: (id) => run('open_local_folder', { id }),
  };
}
