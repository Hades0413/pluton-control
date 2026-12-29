import { Channel, invoke, type InvokeArgs } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { z } from 'zod';
import {
  accountsReportSchema,
  appInfoSchema,
  appStatusSchema,
  ciReportSchema,
  commandErrorSchema,
  connectedAccountSchema,
  dataStatusSchema,
  dependencyAlertSchema,
  fontsSchema,
  pullRequestSchema,
  removedAccountSchema,
  reposReportSchema,
  runUpdateSchema,
  secretAlertSchema,
  secretCodeSchema,
  settingsSchema,
  stepLogSchema,
  todayReportSchema,
  updateStatusSchema,
} from './schemas';
import { TransportError, type Transport } from './transport';

const DATA_CHANGED = 'data-changed';
const OPEN_TODAY = 'open-today';
const nothing = z.null();

async function call<T>(command: string, schema: z.ZodType<T>, args?: InvokeArgs): Promise<T> {
  let response: unknown;
  try {
    response = await invoke(command, args);
  } catch (error) {
    // Un rechazo de Tauri sin código (argumentos, permisos) no se conserva: su texto podría repetir la entrada.
    const known = commandErrorSchema.safeParse(error);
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

export const tauriTransport: Transport = {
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
  checkUpdate: (force) => call('check_update', updateStatusSchema, { force }),
  syncNow: () => run('sync_now'),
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
  onOpenToday: (listener) => {
    const subscription = listen(OPEN_TODAY, ({ payload }) => {
      const key = z.string().nullable().safeParse(payload);
      listener(key.success ? key.data : null);
    });
    return () => {
      void subscription.then(
        (unlisten) => unlisten(),
        () => undefined,
      );
    };
  },
  onDataChanged: (listener) => {
    const subscription = listen(DATA_CHANGED, () => listener());
    // Lo que cambiara antes de estar suscrito se recoge ahora.
    void subscription.then(listener, () => undefined);
    return () => {
      void subscription.then(
        (unlisten) => unlisten(),
        () => undefined,
      );
    };
  },
};
