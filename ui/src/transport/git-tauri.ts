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
    groupLocalRepos: async (ids, group) =>
      call('group_local_repos', (await schemas()).localReposSchema, { ids, group }),
    cloneRepo: async (repoId, ssh) =>
      call('clone_repo', (await schemas()).cloneOutcomeSchema, { repoId, ssh }),
    gitState: async (id) => call('get_git_state', (await schemas()).gitOutcomeSchema, { id }),
    localHistory: async (id, limit, path, focused = false) =>
      call('get_local_history', (await schemas()).localHistorySchema, {
        id,
        limit,
        path,
        focused,
      }),
    localCommit: async (id, sha) =>
      call('get_local_commit', (await schemas()).localCommitSchema, { id, sha }),
    localDiff: async (id, area, path, spaces = true) =>
      call('get_local_diff', (await schemas()).localDiffSchema, { id, area, path, spaces }),
    blame: async (id, path) => call('get_blame', (await schemas()).blameSchema, { id, path }),
    rebasePlan: async (id, base) =>
      call('get_rebase_plan', (await schemas()).rebasePlanSchema, { id, base }),
    conflictFile: async (id, path) =>
      call('get_conflict', (await schemas()).conflictFileSchema, { id, path }),
    mergePreview: async (id, branch) =>
      call('preview_merge', (await schemas()).mergePreviewSchema, { id, branch }),
    compareCommits: async (id, from, to, spaces = true) =>
      call('compare_commits', (await schemas()).gitCompareSchema, { id, from, to, spaces }),
    lostCommits: async (id) =>
      call('get_lost_commits', (await schemas()).lostCommitsSchema, { id }),
    searchLocalCode: async (id, text) =>
      call('search_local_code', (await schemas()).codeSearchSchema, { id, text }),
    savePatch: async (id, sha) =>
      call('save_patch', (await schemas()).patchNameSchema, { id, sha }),
    applyPatch: async (id) => call('apply_patch', (await schemas()).gitOutcomeSchema, { id }),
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
    localApps: async () => call('list_local_apps', (await schemas()).localAppsSchema),
    openLocalIn: (id, app, path) => run('open_local_in', { id, app, path }),
    createLocalRepo: async (name) =>
      call('create_local_repo', (await schemas()).cloneOutcomeSchema, { name }),
    commitHelp: async (id) => call('get_commit_help', (await schemas()).commitHelpSchema, { id }),
    pullPreview: async (id, base) =>
      call('get_pull_preview', (await schemas()).pullPreviewSchema, { id, base }),
    localImages: async (id, source, path, previous) =>
      call('get_local_images', (await schemas()).gitImagesSchema, { id, source, path, previous }),
  };
}
