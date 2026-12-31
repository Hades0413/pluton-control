import { Channel, invoke, type InvokeArgs } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { z } from 'zod/mini';
import {
  accountsReportSchema,
  appInfoSchema,
  appStatusSchema,
  ciReportSchema,
  connectedAccountSchema,
  dataStatusSchema,
  dependencyAlertSchema,
  downloadProgressSchema,
  fontsSchema,
  pullRequestSchema,
  workflowFileSchema,
  runHistorySchema,
  branchGraphSchema,
  commitDetailSchema,
  pullsReportSchema,
  repoOverviewSchema,
  removedAccountSchema,
  reposReportSchema,
  runUpdateSchema,
  secretAlertSchema,
  secretCodeSchema,
  settingsSchema,
  stepLogSchema,
  syncActivitySchema,
  syncRequestSchema,
  todayReportSchema,
  updateInstallSchema,
  updateStatusSchema,
} from './schemas';
import {
  aiModelsSchema,
  aiPreviewSchema,
  aiUpdateSchema,
  assistantSchema,
  deviceCodeSchema,
  featureErrorSchema,
  githubAppSchema,
  githubInstallationsSchema,
  noteSettingsSchema,
  repoSharingSchema,
  writtenNoteSchema,
} from './feature-schemas';
import {
  pcReportSchema,
  themeCatalogSchema,
  themeSavedSchema,
  trendsSchema,
} from './extras-schemas';
import { gitTransport } from './git-tauri';
import { planningTransport } from './planning';
import { remoteTransport } from './remote';
import { TransportError, type Transport } from './transport';

const DATA_CHANGED = 'data-changed';
const OPEN_TODAY = 'open-today';
const SYNC_CHANGED = 'sync-changed';
const RELEASE_ASKED = 'release-asked';
const nothing = z.null();

async function call<T>(command: string, schema: z.ZodMiniType<T>, args?: InvokeArgs): Promise<T> {
  let response: unknown;
  try {
    response = await invoke(command, args);
  } catch (error) {
    // Un rechazo de Tauri sin código (argumentos, permisos) no se conserva: su texto podría repetir la entrada.
    // Incluye los códigos comunes y los de las funciones.
    const known = featureErrorSchema.safeParse(error);
    throw new TransportError(known.success ? known.data.code : 'unknown');
  }
  const parsed = schema.safeParse(response);
  if (!parsed.success) {
    throw new TransportError('contract');
  }
  return parsed.data;
}

async function run(command: string, args?: InvokeArgs): Promise<void> {
  await call(command, nothing, args);
}

/** Un aviso sin carga del núcleo. `now`: además se llama al suscribirse, por lo que cambiara antes. */
function subscribe(event: string, listener: () => void, now = true): () => void {
  const subscription = listen(event, () => listener());
  if (now) {
    void subscription.then(listener, () => undefined);
  }
  return () => {
    void subscription.then(
      (unlisten) => unlisten(),
      () => undefined,
    );
  };
}

export const tauriTransport: Transport = {
  ...planningTransport(call),
  ...gitTransport(call),
  ...remoteTransport(call),
  appInfo: () => call('app_info', appInfoSchema),
  appStatus: () => call('get_app_status', appStatusSchema),
  today: () => call('get_today', todayReportSchema),
  repos: () => call('list_repos', reposReportSchema),
  ci: () => call('get_ci', ciReportSchema),
  dataStatus: () => call('get_data_status', dataStatusSchema),
  accounts: () => call('list_accounts', accountsReportSchema),
  connectAccount: (owner, token) =>
    call('connect_account', connectedAccountSchema, { owner, token }),
  disconnectAccount: (accountId) => call('disconnect_account', removedAccountSchema, { accountId }),
  stepLog: (step) => call('read_step_log', stepLogSchema, { ...step }),
  watchRun: (ref, onUpdate, onError) => {
    let watching = true;
    const channel = new Channel<unknown>((message) => {
      if (!watching) {
        return;
      }
      const update = runUpdateSchema.safeParse(message);
      if (update.success) {
        onUpdate(update.data);
      } else {
        onError(new TransportError('contract'));
      }
    });
    const started = call('watch_run', z.number(), { ...ref, onUpdate: channel }).catch(
      (error: TransportError) => {
        if (watching) {
          onError(error);
        }
        return null;
      },
    );
    return () => {
      watching = false;
      // Si aún está empezando, se suelta en cuanto haya con qué.
      void started.then((watchId) =>
        watchId === null ? undefined : run('unwatch_run', { watchId }).catch(() => undefined),
      );
    };
  },
  dependencyAlert: (repoId, number) =>
    call('get_dependency_alert', dependencyAlertSchema, { repoId, number }),
  secretAlert: (repoId, number) => call('get_secret_alert', secretAlertSchema, { repoId, number }),
  secretCode: (repoId, number, location, expand) =>
    call('get_secret_code', secretCodeSchema, { repoId, number, location, expand }),
  pullRequest: (repoId, number) => call('get_pull_request', pullRequestSchema, { repoId, number }),
  workflowFile: ({ repoId, runId }, path) =>
    call('get_workflow_file', workflowFileSchema, { repoId, runId, path }),
  runHistory: ({ repoId, runId }) => call('get_run_history', runHistorySchema, { repoId, runId }),
  branchGraph: (repoId) => call('get_branch_graph', branchGraphSchema, { repoId }),
  commit: (repoId, sha) => call('get_commit', commitDetailSchema, { repoId, sha }),
  pulls: () => call('list_pull_requests', pullsReportSchema),
  repoOverview: (repoId) => call('get_repo_overview', repoOverviewSchema, { repoId }),
  checkUpdate: (force) => call('check_update', updateStatusSchema, { force }),
  syncNow: () => call('sync_now', syncRequestSchema),
  syncActivity: () => call('get_sync_activity', syncActivitySchema),
  onSyncChanged: (listener) => subscribe(SYNC_CHANGED, listener),
  updateInstall: () => call('get_update_install', updateInstallSchema),
  downloadUpdate: (onProgress) => {
    const channel = new Channel<unknown>((message) => {
      // Un avance ilegible no estropea la descarga: la respuesta final sí se valida.
      const progress = downloadProgressSchema.safeParse(message);
      if (progress.success) {
        onProgress(progress.data);
      }
    });
    return call('download_update', updateInstallSchema, { onProgress: channel });
  },
  cancelUpdateDownload: () => run('cancel_update_download'),
  openUpdate: () => run('open_update'),
  openLink: (url) => run('open_link', { url }),
  settings: () => call('get_settings', settingsSchema),
  setPreference: (change) => call('set_preference', settingsSchema, { change }),
  resetPreferences: () => call('reset_preferences', settingsSchema),
  setAutostart: (enabled, hidden) => call('set_autostart', settingsSchema, { enabled, hidden }),
  fonts: () => call('list_fonts', fontsSchema),
  postpone: (keys, how) => call('postpone_items', z.number(), { keys, how }),
  restore: (keys) => run('restore_items', { keys }),
  setExclusion: (target, excluded) => call('set_exclusion', settingsSchema, { target, excluded }),
  setLabels: (target, labels) => call('set_labels', settingsSchema, { target, labels }),
  onReleaseAsked: (listener) => subscribe(RELEASE_ASKED, listener, false),
  releaseWindow: (state) => call('release_window', z.boolean(), { state }),
  onOpenToday: (listener) => {
    const subscription = listen(OPEN_TODAY, ({ payload }) => {
      const key = z.nullable(z.string()).safeParse(payload);
      listener(key.success ? key.data : null);
    });
    return () => {
      void subscription.then(
        (unlisten) => unlisten(),
        () => undefined,
      );
    };
  },
  onDataChanged: (listener) => subscribe(DATA_CHANGED, listener),
  assistant: () => call('get_assistant', assistantSchema),
  setAiKey: (key, origin) => run('set_ai_key', { key, origin }),
  deleteAiKey: () => run('delete_ai_key'),
  aiModels: () => call('list_ai_models', aiModelsSchema),
  aiSharing: () => call('get_ai_sharing', repoSharingSchema),
  setAiIncluded: (repoId, included) => run('set_ai_included', { repoId, included }),
  prepareAi: (subject, question, followUp) =>
    call('prepare_ai', aiPreviewSchema, { subject, question, followUp }),
  sendAi: (id, accepted, onUpdate) => {
    let broken = false;
    const channel = new Channel<unknown>((message) => {
      const update = aiUpdateSchema.safeParse(message);
      if (update.success) {
        onUpdate(update.data);
      } else {
        broken = true;
      }
    });
    return run('send_ai', { id, accepted, onUpdate: channel }).then(() => {
      if (broken) {
        throw new TransportError('contract');
      }
    });
  },
  stopAi: () => run('stop_ai'),
  resetAi: () => run('reset_ai'),
  noteSettings: () => call('get_note_settings', noteSettingsSchema),
  writeNote: () => call('write_note', writtenNoteSchema),
  githubApp: () => call('get_github_app', githubAppSchema),
  startGithubLogin: () => call('start_github_login', deviceCodeSchema),
  waitGithubLogin: () => run('wait_github_login'),
  cancelGithubLogin: () => run('cancel_github_login'),
  githubInstallations: () => call('list_github_installations', githubInstallationsSchema),
  connectWithGithub: (owner) => call('connect_with_github', connectedAccountSchema, { owner }),
  signOutGithub: () => run('sign_out_github'),
  trends: () => call('get_trends', trendsSchema),
  themes: () => call('get_themes', themeCatalogSchema),
  importTheme: (fileName, text) => call('import_theme', themeSavedSchema, { fileName, text }),
  exportTheme: (theme) => call('export_theme', themeSavedSchema, { theme }),
  pc: () => call('get_pc', pcReportSchema),
};
