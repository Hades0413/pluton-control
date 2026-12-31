import type { SyncRequest } from '../bindings/SyncRequest';
// @vitest-environment jsdom
/**
 * Los mismos casos en los dos lados: Rust comprueba que sus órdenes reciben estos argumentos y responden esto, y aquí se
 * comprueba que cada transporte envía esos argumentos y entrega esas respuestas.
 */
import { emit } from '@tauri-apps/api/event';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { DependencyAlertDetail } from '../bindings/DependencyAlertDetail';
import type { Label } from '../bindings/Label';
import type { Postpone } from '../bindings/Postpone';
import type { PreferenceChange } from '../bindings/PreferenceChange';
import type { PullRequestDetail } from '../bindings/PullRequestDetail';
import type { Scope } from '../bindings/Scope';
import type { SecretAlertDetail } from '../bindings/SecretAlertDetail';
import type { SecretCode } from '../bindings/SecretCode';
import type { ThemeCatalog } from '../bindings/ThemeCatalog';
import type { ThemeColors } from '../bindings/ThemeColors';
import type { ThemeSaved } from '../bindings/ThemeSaved';
import type { Trends } from '../bindings/Trends';
import type { UpdateStatus } from '../bindings/UpdateStatus';
import type { BranchGraph } from '../bindings/BranchGraph';
import type { CommitDetail } from '../bindings/CommitDetail';
import type { PullsReport } from '../bindings/PullsReport';
import type { RemoteAction } from '../bindings/RemoteAction';
import type { RemoteEntry } from '../bindings/RemoteEntry';
import type { RepoOverview } from '../bindings/RepoOverview';
import type { RunHistory } from '../bindings/RunHistory';
import type { WorkflowFile } from '../bindings/WorkflowFile';
import type { AuditReport } from '../bindings/AuditReport';
import type { AuditRule } from '../bindings/AuditRule';
import type { Calendar } from '../bindings/Calendar';
import type { ExpirationDraft } from '../bindings/ExpirationDraft';
import type { Inventory } from '../bindings/Inventory';
import type { RuleLevel } from '../bindings/RuleLevel';
import { calls, fakeData, runUpdates } from '../test/fixtures';
import { createFakeTransport } from './fake';
import { commandErrorSchema } from './schemas';
import { tauriTransport } from './tauri';
import type { Transport } from './transport';

type Args = Record<string, string & number>;

const operations: Record<string, (transport: Transport, args: Args) => Promise<unknown>> = {
  app_info: (t) => t.appInfo(),
  get_app_status: (t) => t.appStatus(),
  get_today: (t) => t.today(),
  list_repos: (t) => t.repos(),
  get_ci: (t) => t.ci(),
  get_data_status: (t) => t.dataStatus(),
  list_accounts: (t) => t.accounts(),
  read_step_log: (t, a) =>
    t.stepLog({ repoId: a['repoId']!, runId: a['runId']!, jobId: a['jobId']!, step: a['step']! }),
  connect_account: (t, a) => t.connectAccount(a['owner']!, a['token']!),
  disconnect_account: (t, a) => t.disconnectAccount(a['accountId']!),
  sync_now: (t) => t.syncNow(),
  open_link: (t, a) => t.openLink(a['url']!),
  get_settings: (t) => t.settings(),
  set_preference: (t, a) => t.setPreference((a as unknown as { change: PreferenceChange }).change),
  reset_preferences: (t) => t.resetPreferences(),
  set_autostart: (t, a) => t.setAutostart(Boolean(a['enabled']), Boolean(a['hidden'])),
  list_fonts: (t) => t.fonts(),
  get_trends: (t) => t.trends(),
  get_themes: (t) => t.themes(),
  import_theme: (t, a) => t.importTheme(a['fileName']!, a['text']!),
  export_theme: (t, a) => t.exportTheme((a as unknown as { theme: ThemeColors }).theme),
  get_pc: (t) => t.pc(),
  get_dependency_alert: (t, a) => t.dependencyAlert(a['repoId']!, a['number']!),
  get_secret_alert: (t, a) => t.secretAlert(a['repoId']!, a['number']!),
  get_secret_code: (t, a) =>
    t.secretCode(a['repoId']!, a['number']!, Number(a['location']), Number(a['expand'])),
  get_pull_request: (t, a) => t.pullRequest(a['repoId']!, a['number']!),
  get_workflow_file: (t, a) =>
    t.workflowFile(
      { repoId: a['repoId']!, runId: a['runId']! },
      (a as unknown as { path?: string }).path,
    ),
  get_run_history: (t, a) => t.runHistory({ repoId: a['repoId']!, runId: a['runId']! }),
  get_branch_graph: (t, a) => t.branchGraph(a['repoId']!),
  get_commit: (t, a) => t.commit(a['repoId']!, a['sha']!),
  list_pull_requests: (t) => t.pulls(),
  get_repo_overview: (t, a) => t.repoOverview(a['repoId']!),
  get_remote_powers: (t, a) => t.remotePowers(a['repoId']!),
  act_on_github: (t, a) =>
    t.actOnGithub(a['repoId']!, (a as unknown as { action: RemoteAction }).action),
  get_remote_history: (t) => t.remoteHistory(),
  check_update: (t, a) => t.checkUpdate(Boolean(a['force'])),
  postpone_items: (t, a) => {
    const { keys, how } = a as unknown as { keys: string[]; how: Postpone };
    return t.postpone(keys, how);
  },
  restore_items: (t, a) => t.restore((a as unknown as { keys: string[] }).keys),
  set_exclusion: (t, a) => {
    const { target, excluded } = a as unknown as { target: Scope; excluded: boolean };
    return t.setExclusion(target, excluded);
  },
  set_labels: (t, a) => {
    const { target, labels } = a as unknown as { target: Scope; labels: Label[] };
    return t.setLabels(target, labels);
  },
  get_audit: (t) => t.audit(),
  run_audit: (t) => t.runAudit(),
  set_audit_rule: (t, a) => {
    const { rule, level } = a as unknown as { rule: AuditRule; level: RuleLevel };
    return t.setAuditRule(rule, level);
  },
  get_calendar: (t) => t.calendar(),
  save_expiration: (t, a) => t.saveExpiration((a as unknown as { entry: ExpirationDraft }).entry),
  delete_expiration: (t, a) => t.deleteExpiration(Number(a['id'])),
  export_calendar: (t, a) => t.exportCalendar(a['path']!),
  get_inventory: (t) => t.inventory(),
  set_repo_kept: (t, a) => t.setRepoKept(a['repo']!, Boolean(a['kept'])),
  set_inventory_months: (t, a) => t.setInventoryMonths(Number(a['months'])),
};

afterEach(() => clearMocks());

const cases = calls.map((call) => ({
  ...call,
  name: `${call.command} ${'error' in call ? 'rejects' : 'answers'}`,
}));

async function check(
  transport: Transport,
  { command, args, response, error }: (typeof cases)[number],
) {
  const operation = operations[command];
  if (!operation) {
    throw new Error(`untested command ${command}`);
  }
  const result = operation(transport, args as Args);
  if (error !== undefined) {
    const { code } = commandErrorSchema.parse(error);
    await expect(result).rejects.toMatchObject({ name: 'TransportError', code });
  } else {
    // Una orden sin respuesta llega como `null` por IPC.
    await expect(result).resolves.toEqual(response ?? undefined);
  }
}

/** La respuesta de Rust a la orden, para dársela al falso. */
function answered<T>(command: string): T {
  return calls.find((call) => call.command === command && !('error' in call))!.response as T;
}

describe('fake transport', () => {
  const transport = createFakeTransport({
    ...fakeData(),
    dependencyAlert: answered<DependencyAlertDetail>('get_dependency_alert'),
    secretAlert: answered<SecretAlertDetail>('get_secret_alert'),
    secretCode: answered<SecretCode>('get_secret_code'),
    pullRequest: answered<PullRequestDetail>('get_pull_request'),
    workflowFile: answered<WorkflowFile>('get_workflow_file'),
    runHistory: answered<RunHistory>('get_run_history'),
    branchGraph: answered<BranchGraph>('get_branch_graph'),
    commitDetail: answered<CommitDetail>('get_commit'),
    pullList: answered<PullsReport>('list_pull_requests'),
    repoOverview: answered<RepoOverview>('get_repo_overview'),
    remoteHistory: answered<RemoteEntry[]>('get_remote_history'),
    updateStatus: answered<UpdateStatus>('check_update'),
    syncRequest: answered<SyncRequest>('sync_now'),
    trends: answered<Trends>('get_trends'),
    themes: answered<ThemeCatalog>('get_themes'),
    themeSaved: answered<ThemeSaved>('import_theme'),
    planning: {
      audit: answered<AuditReport>('get_audit'),
      calendar: answered<Calendar>('get_calendar'),
      inventory: answered<Inventory>('get_inventory'),
    },
  });

  it.each(cases)('$name', async (call) => {
    await check(transport, call);
  });
});

describe('tauri transport', () => {
  it.each(cases)('$name', async (call) => {
    const sent: unknown[] = [];
    mockIPC((command, args) => {
      sent.push([command, args]);
      if (call.error !== undefined) {
        // Un comando de Tauri rechaza con el valor serializado, no con un `Error`.
        // eslint-disable-next-line @typescript-eslint/only-throw-error
        throw call.error;
      }
      return call.response;
    });

    await check(tauriTransport, call);

    expect(sent).toEqual([[call.command, call.args]]);
  });

  it('rejects a response that breaks the contract', async () => {
    mockIPC(() => ({ name: 'name' }));

    await expect(tauriTransport.appInfo()).rejects.toMatchObject({ code: 'contract' });
  });

  it('keeps nothing of a rejection without a code', async () => {
    mockIPC(() => {
      throw new Error('invalid args: secret-value');
    });

    await expect(tauriTransport.syncNow()).rejects.toMatchObject({
      code: 'unknown',
      message: 'unknown',
    });
  });

  it('reports data changes until it is unsubscribed', async () => {
    mockIPC(() => null, { shouldMockEvents: true });
    const listener = vi.fn();

    const unsubscribe = tauriTransport.onDataChanged(listener);
    // Una vez al quedar suscrito.
    await vi.waitFor(() => expect(listener).toHaveBeenCalledTimes(1));
    await emit('data-changed');
    expect(listener).toHaveBeenCalledTimes(2);

    unsubscribe();
    await new Promise((resolve) => setTimeout(resolve));
    await emit('data-changed');
    expect(listener).toHaveBeenCalledTimes(2);
  });

  it('is asked to release the window only when the core asks', async () => {
    mockIPC(() => null, { shouldMockEvents: true });
    const listener = vi.fn();

    tauriTransport.onReleaseAsked(listener);
    await new Promise((resolve) => setTimeout(resolve));
    expect(listener).not.toHaveBeenCalled();
    await emit('release-asked');
    expect(listener).toHaveBeenCalledTimes(1);
  });
});

interface ChannelLike {
  id: number;
}

function deliver(channel: ChannelLike, message: unknown, index: number) {
  const internals = (
    window as unknown as {
      __TAURI_INTERNALS__: { runCallback(id: number, data: unknown): void };
    }
  ).__TAURI_INTERNALS__;
  internals.runCallback(channel.id, { message, index });
}

describe.each(['fake', 'tauri'])('watching a run (%s)', (kind) => {
  it('receives the same updates and lets go', async () => {
    const fake = createFakeTransport(fakeData());
    let channel: ChannelLike | undefined;
    const sent: unknown[] = [];
    mockIPC((command, args) => {
      const payload = args as Record<string, unknown>;
      if (command === 'watch_run') {
        channel = payload['onUpdate'] as ChannelLike;
        sent.push([command, payload['repoId'], payload['runId']]);
        return 7;
      }
      sent.push([command, payload['watchId']]);
      return null;
    });
    const transport = kind === 'fake' ? fake : tauriTransport;
    const received = vi.fn();
    const failed = vi.fn();

    const stop = transport.watchRun({ repoId: '10', runId: '2' }, received, failed);
    if (kind === 'tauri') {
      await vi.waitFor(() => expect(channel).toBeDefined());
      runUpdates.forEach((update, index) => deliver(channel!, update, index));
    }
    await vi.waitFor(() => expect(received).toHaveBeenCalledTimes(runUpdates.length));
    stop();

    expect(received.mock.calls.map(([update]) => update as unknown)).toEqual(runUpdates);
    expect(failed).not.toHaveBeenCalled();
    if (kind === 'tauri') {
      await vi.waitFor(() =>
        expect(sent).toEqual([
          ['watch_run', '10', '2'],
          ['unwatch_run', 7],
        ]),
      );
      // Lo que llegue tarde no cuenta.
      deliver(channel!, runUpdates[0], runUpdates.length);
      expect(received).toHaveBeenCalledTimes(runUpdates.length);
    } else {
      expect(fake.watching).toBe(0);
    }
  });
});
