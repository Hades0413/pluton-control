/** El transporte de las pruebas. Rechaza las mismas entradas que el núcleo, con los mismos códigos. */
import type { AiModel } from '../bindings/AiModel';
import type { InterfacePreferences } from '../bindings/InterfacePreferences';
import type { SyncActivity } from '../bindings/SyncActivity';
import type { SyncRequest } from '../bindings/SyncRequest';
import type { UpdateInstall } from '../bindings/UpdateInstall';
import type { AiPreview } from '../bindings/AiPreview';
import type { AiUpdate } from '../bindings/AiUpdate';
import type { Assistant } from '../bindings/Assistant';
import type { DeviceCode } from '../bindings/DeviceCode';
import type { GitHubInstallation } from '../bindings/GitHubInstallation';
import type { NoteSettings } from '../bindings/NoteSettings';
import type { RepoSharing } from '../bindings/RepoSharing';
import type { WrittenNote } from '../bindings/WrittenNote';
import type { BranchGraph } from '../bindings/BranchGraph';
import type { CommitDetail } from '../bindings/CommitDetail';
import type { PullsReport } from '../bindings/PullsReport';
import type { RepoOverview } from '../bindings/RepoOverview';
import type { RunHistory } from '../bindings/RunHistory';
import type { WorkflowFile } from '../bindings/WorkflowFile';
import type { AccountsReport } from '../bindings/AccountsReport';
import type { AppInfo } from '../bindings/AppInfo';
import type { AppStatus } from '../bindings/AppStatus';
import type { CiReport } from '../bindings/CiReport';
import type { ConnectedAccount } from '../bindings/ConnectedAccount';
import type { DataStatus } from '../bindings/DataStatus';
import type { DependencyAlertDetail } from '../bindings/DependencyAlertDetail';
import type { Fonts } from '../bindings/Fonts';
import type { PreferenceChange } from '../bindings/PreferenceChange';
import type { PullRequestDetail } from '../bindings/PullRequestDetail';
import type { ReposReport } from '../bindings/ReposReport';
import type { RunUpdate } from '../bindings/RunUpdate';
import type { Scope } from '../bindings/Scope';
import type { SecretAlertDetail } from '../bindings/SecretAlertDetail';
import type { SecretCode } from '../bindings/SecretCode';
import type { Settings } from '../bindings/Settings';
import type { StepLog } from '../bindings/StepLog';
import type { TodayReport } from '../bindings/TodayReport';
import type { UpdateStatus } from '../bindings/UpdateStatus';
import { parseDestination } from './destination';
import { createFakeExtras, type ExtrasData } from './extras-fake';
import { createRemoteFake, type RemoteData } from './remote-fake';
import { sampleBranchGraph, sampleRunHistory, sampleWorkflowFile } from './insight-samples';
import { sampleCommitDetail, samplePulls, sampleRepoOverview } from './overview-samples';
import type { GitHubApp } from '../bindings/GitHubApp';
import { emptyPlanning, fakePlanning, type PlanningData } from './fake-planning';
import { createGitFake, type GitFakeData } from './git-fake';
import { TransportError, type Transport, type TransportErrorCode } from './transport';

export interface FakeData extends ExtrasData, GitFakeData, RemoteData {
  /** Sin dato, sin auditoría, caducidades ni propuestas. */
  planning?: PlanningData;
  appInfo: AppInfo;
  appStatus: AppStatus;
  today: TodayReport;
  repos: ReposReport;
  ci: CiReport;
  dataStatus: DataStatus;
  accounts: AccountsReport;
  connected: ConnectedAccount;
  stepLog: StepLog;
  runUpdates: RunUpdate[];
  settings: Settings;
  fonts: Fonts;
  /** Sin dato, el detalle «ya no existe». */
  dependencyAlert?: DependencyAlertDetail;
  secretAlert?: SecretAlertDetail;
  /** El mismo para cualquier ubicación y tramo. */
  secretCode?: SecretCode;
  pullRequest?: PullRequestDetail;
  /** Sin dato, el de ejemplo de `insight-samples`. */
  workflowFile?: WorkflowFile;
  runHistory?: RunHistory;
  branchGraph?: BranchGraph;
  /** Sin dato, los de ejemplo de `overview-samples`. */
  commitDetail?: CommitDetail;
  pullList?: PullsReport;
  repoOverview?: RepoOverview;
  updateStatus?: UpdateStatus;
  /** Sin dato, no hay sincronización en marcha. */
  syncActivity?: SyncActivity;
  /** Sin dato, «Actualizar ahora» se acepta. */
  syncRequest?: SyncRequest;
  /** Sin dato, instalación que no se puede actualizar desde la aplicación. */
  updateInstall?: UpdateInstall;
  /** Sin dato, apagado. */
  assistant?: Assistant;
  aiModels?: AiModel[];
  aiSharing?: RepoSharing[];
  aiPreview?: AiPreview;
  aiUpdates?: AiUpdate[];
  noteSettings?: NoteSettings;
  writtenNote?: WrittenNote;
  githubApp?: GitHubApp;
  deviceCode?: DeviceCode;
  githubInstallations?: GitHubInstallation[];
}

/** Como el núcleo recién instalado. */
function assistantOff(): Assistant {
  return {
    enabled: false,
    provider: 'anthropic',
    baseUrl: '',
    model: '',
    host: 'api.anthropic.com',
    origin: 'https://api.anthropic.com',
    local: false,
    hasKey: false,
    maxOutputTokens: 4096,
    dailyTokenLimit: 200_000,
    monthlyTokenLimit: 2_000_000,
    inputPrice: null,
    outputPrice: null,
    dayTokens: 0,
    monthTokens: 0,
  };
}

export interface FakeTransport extends Transport {
  data: FakeData;
  /** Operaciones que fallan, con su código. */
  failures: Partial<Record<keyof Transport, TransportErrorCode>>;
  /** Lo pedido, sin el token. */
  calls: string[];
  /** Ejecuciones que se están mirando. */
  watching: number;
  emitDataChanged(): void;
  emitSyncChanged(): void;
  /** Como al pulsar un aviso. */
  emitOpenToday(key: string | null): void;
  /** Como cuando la ventana lleva un rato oculta. */
  emitReleaseAsked(): void;
  /** Con qué estado se ha soltado la ventana. */
  released: string[];
}

/** Lo que recuerda una instalación sin tocar. */
export const defaultInterface = (): InterfacePreferences => ({
  selectedOwner: '',
  pageSize: 25,
  showHelp: true,
  reviewDependencies: false,
  actOnLabeled: false,
  startScreen: 'today',
  moduleOrder: [],
  hiddenModules: [],
  views: [],
});

export function createFakeTransport(data: FakeData): FakeTransport {
  const listeners = new Set<() => void>();
  const openers = new Set<(key: string | null) => void>();
  const askers = new Set<() => void>();
  const activityListeners = new Set<() => void>();
  /** De qué prioridad salió cada pospuesto. */
  const taken = new Map<string, number>();
  const labelRules = () => fake.data.settings.labelRules ?? reject('config');
  const sameScope = (a: Scope, b: Scope) =>
    a.owner.toLowerCase() === b.owner.toLowerCase() &&
    a.repo?.toLowerCase() === b.repo?.toLowerCase();
  /** El núcleo avisa tras cualquier cambio. */
  const changed = () => queueMicrotask(() => fake.emitDataChanged());

  const install = () =>
    fake.data.updateInstall ?? { supported: false, downloading: false, ready: null };
  const assistant = () => fake.data.assistant ?? assistantOff();
  /** Como el núcleo: el servidor sale de la dirección, y la clave es la de cada destino. */
  const moved = (next: Assistant): Assistant => {
    const found = parseDestination(
      next.provider === 'anthropic' ? 'https://api.anthropic.com' : next.baseUrl,
    );
    const changed = found?.host !== assistant().host;
    return {
      ...next,
      host: found?.host ?? null,
      origin: found?.origin ?? null,
      local: found?.local ?? false,
      hasKey: changed ? false : next.hasKey,
    };
  };
  const note = () =>
    fake.data.noteSettings ?? { automatic: false, folder: '', hidePrivateNames: true };
  const applyFeature = (change: PreferenceChange) => {
    switch (change.key) {
      case 'aiEnabled':
        fake.data.assistant = { ...assistant(), enabled: change.value };
        break;
      case 'aiProvider':
        fake.data.assistant = moved({ ...assistant(), provider: change.value });
        break;
      case 'aiBaseUrl':
        fake.data.assistant = moved({ ...assistant(), baseUrl: change.value });
        break;
      case 'aiModel':
        fake.data.assistant = { ...assistant(), model: change.value };
        break;
      case 'aiMaxOutputTokens':
        fake.data.assistant = { ...assistant(), maxOutputTokens: change.value };
        break;
      case 'aiDailyTokens':
        fake.data.assistant = { ...assistant(), dailyTokenLimit: change.value };
        break;
      case 'aiMonthlyTokens':
        fake.data.assistant = { ...assistant(), monthlyTokenLimit: change.value };
        break;
      case 'aiInputPrice':
        fake.data.assistant = { ...assistant(), inputPrice: change.value };
        break;
      case 'aiOutputPrice':
        fake.data.assistant = { ...assistant(), outputPrice: change.value };
        break;
      case 'noteAutomatic':
        fake.data.noteSettings = { ...note(), automatic: change.value };
        break;
      case 'noteFolder':
        fake.data.noteSettings = { ...note(), folder: change.value };
        break;
      case 'noteHidePrivate':
        fake.data.noteSettings = { ...note(), hidePrivateNames: change.value };
        break;
      default:
        break;
    }
  };

  const answer = <T>(operation: keyof Transport, value: () => T): Promise<T> => {
    fake.calls.push(operation);
    const failure = fake.failures[operation];
    try {
      if (failure) {
        throw new TransportError(failure);
      }
      // Una copia, como la que llega por IPC.
      return Promise.resolve(structuredClone(value()));
    } catch (error) {
      return Promise.reject(error instanceof Error ? error : new TransportError('unknown'));
    }
  };
  const reject = (code: TransportErrorCode): never => {
    throw new TransportError(code);
  };

  /** Como el núcleo: solo de un repositorio conocido. */
  const detail = <T>(repoId: string, value: T | undefined): T =>
    value !== undefined && fake.data.repos.repos.some(({ repo }) => repo.id === repoId)
      ? value
      : reject('notFound');

  /** Como el núcleo: solo de un repositorio conocido. */
  const known = (repoId: string) => {
    const found = fake.data.repos.repos.find(({ repo }) => repo.id === repoId);
    const { id, owner, name } = (found ?? reject('notFound')).repo;
    return { id, owner, name };
  };

  const fake: FakeTransport = {
    data,
    failures: {},
    calls: [],
    watching: 0,
    emitDataChanged: () => listeners.forEach((listener) => listener()),
    emitSyncChanged: () => activityListeners.forEach((listener) => listener()),
    emitOpenToday: (key) => openers.forEach((listener) => listener(key)),
    released: [],
    emitReleaseAsked: () => askers.forEach((listener) => listener()),
    onReleaseAsked: (listener) => {
      askers.add(listener);
      return () => {
        askers.delete(listener);
      };
    },
    releaseWindow: (state) => {
      fake.released.push(state);
      return Promise.resolve(true);
    },
    onOpenToday: (listener) => {
      openers.add(listener);
      return () => {
        openers.delete(listener);
      };
    },
    postpone: (keys, how) =>
      answer('postpone', () => {
        const report = fake.data.today;
        const days = { day: 1, week: 7, month: 30, untilChange: null }[how];
        if (days === null && keys.some((key) => key.startsWith('secret:'))) {
          reject('secretNeedsDate');
        }
        let done = 0;
        for (const key of keys) {
          const at = report.items.findIndex((item) => item.key === key);
          if (at < 0) {
            continue;
          }
          let end = 0;
          const section = report.priorities.findIndex(({ count }) => at < (end += count));
          report.priorities[section]!.count -= 1;
          taken.set(key, section);
          const [item] = report.items.splice(at, 1);
          const until = days === null ? null : report.data.generatedAt + days * 86_400;
          report.postponed.push({ item: item!, until });
          done += 1;
        }
        report.postponedCount = report.postponed.length;
        report.allGood &&= report.postponedCount === 0;
        changed();
        return done;
      }),
    restore: (keys) =>
      answer('restore', () => {
        const report = fake.data.today;
        for (const key of keys) {
          const at = report.postponed.findIndex(({ item }) => item.key === key);
          const section = taken.get(key);
          if (at < 0 || section === undefined) {
            continue;
          }
          const [gone] = report.postponed.splice(at, 1);
          const end = report.priorities
            .slice(0, section + 1)
            .reduce((sum, { count }) => sum + count, 0);
          report.items.splice(end, 0, gone!.item);
          report.priorities[section]!.count += 1;
        }
        report.postponedCount = report.postponed.length;
        changed();
        return undefined;
      }),
    setExclusion: (target, excluded) =>
      answer('setExclusion', () => {
        if (!/^[\w-]{1,39}$/.test(target.owner) || !/^[\w.-]{1,100}$/.test(target.repo ?? 'all')) {
          reject('invalidOwner');
        }
        const rules = labelRules();
        const whole = { owner: target.owner, repo: null };
        if (
          !excluded &&
          target.repo !== null &&
          rules.excluded.some((each) => sameScope(each, whole))
        ) {
          reject('coveredByOwner');
        }
        rules.excluded = rules.excluded.filter((each) => !sameScope(each, target));
        if (excluded) {
          rules.excluded.push(target);
        }
        changed();
        return fake.data.settings;
      }),
    setLabels: (target, labels) =>
      answer('setLabels', () => {
        const rules = labelRules();
        rules.labels = [
          ...rules.labels.filter((each) => !sameScope(each.scope, target)),
          ...labels.map((label) => ({ scope: target, label })),
        ];
        changed();
        return fake.data.settings;
      }),
    ...fakePlanning({
      answer,
      reject,
      changed,
      data: () => (fake.data.planning ??= emptyPlanning()),
    }),
    appInfo: () => answer('appInfo', () => fake.data.appInfo),
    appStatus: () => answer('appStatus', () => fake.data.appStatus),
    today: () => answer('today', () => fake.data.today),
    repos: () => answer('repos', () => fake.data.repos),
    ci: () => answer('ci', () => fake.data.ci),
    dataStatus: () => answer('dataStatus', () => fake.data.dataStatus),
    accounts: () => answer('accounts', () => fake.data.accounts),
    connectAccount: (owner) =>
      answer('connectAccount', () =>
        /^[\w-]{1,39}$/.test(owner) ? fake.data.connected : reject('invalidOwner'),
      ),
    disconnectAccount: (accountId) =>
      answer('disconnectAccount', () => {
        const all = [...fake.data.accounts.accounts, fake.data.connected.account];
        const found = all.find((account) => account.id === accountId) ?? reject('notFound');
        return { owner: found.owner };
      }),
    stepLog: (step) =>
      answer('stepLog', () =>
        fake.data.repos.repos.some(({ repo }) => repo.id === step.repoId)
          ? fake.data.stepLog
          : reject('notFound'),
      ),
    watchRun: (_run, onUpdate) => {
      fake.calls.push('watchRun');
      fake.watching += 1;
      let watching = true;
      queueMicrotask(() => {
        for (const update of fake.data.runUpdates) {
          if (watching) {
            onUpdate(update);
          }
        }
      });
      return () => {
        fake.watching -= watching ? 1 : 0;
        watching = false;
      };
    },
    dependencyAlert: (repoId) =>
      answer('dependencyAlert', () => detail(repoId, fake.data.dependencyAlert)),
    secretAlert: (repoId) => answer('secretAlert', () => detail(repoId, fake.data.secretAlert)),
    secretCode: (repoId, _number, location, expand) => {
      fake.calls.push(`secretCode@${location}+${expand}`);
      return answer('secretCode', () => detail(repoId, fake.data.secretCode));
    },
    pullRequest: (repoId) => answer('pullRequest', () => detail(repoId, fake.data.pullRequest)),
    workflowFile: ({ repoId }, path) =>
      answer('workflowFile', () => {
        const file = detail(repoId, fake.data.workflowFile ?? sampleWorkflowFile(path));
        return path === undefined || file.paths.includes(path) ? file : reject('notFound');
      }),
    runHistory: ({ repoId }) =>
      answer('runHistory', () => detail(repoId, fake.data.runHistory ?? sampleRunHistory())),
    branchGraph: (repoId) =>
      answer('branchGraph', () => {
        const found =
          fake.data.repos.repos.find(({ repo }) => repo.id === repoId) ?? reject('notFound');
        const { id, owner, name } = found.repo;
        return fake.data.branchGraph ?? sampleBranchGraph({ id, owner, name });
      }),
    commit: (repoId, sha) =>
      answer('commit', () => {
        const repo = known(repoId);
        if (!/^([0-9a-f]{40}|[0-9a-f]{64})$/i.test(sha)) {
          reject('invalidId');
        }
        return fake.data.commitDetail ?? sampleCommitDetail(repo, sha);
      }),
    pulls: () =>
      answer(
        'pulls',
        () =>
          fake.data.pullList ??
          samplePulls(
            fake.data.repos.repos.map(({ repo: { id, owner, name } }) => ({ id, owner, name })),
            fake.data.dataStatus,
          ),
      ),
    repoOverview: (repoId) =>
      answer('repoOverview', () => {
        const repo = known(repoId);
        return fake.data.repoOverview ?? sampleRepoOverview(repo);
      }),
    checkUpdate: () =>
      answer('checkUpdate', () => {
        const none: UpdateStatus = {
          currentVersion: fake.data.appInfo.version,
          automatic: fake.data.settings.preferences.checkUpdates,
          checkedAt: null,
          result: { state: 'notChecked' },
        };
        return fake.data.updateStatus ?? none;
      }),
    syncNow: () =>
      answer('syncNow', () => fake.data.syncRequest ?? { accepted: true, retryAfterSecs: 0 }),
    syncActivity: () =>
      answer(
        'syncActivity',
        () => fake.data.syncActivity ?? { syncing: false, refreshing: false, done: 0, total: 0 },
      ),
    onSyncChanged: (listener) => {
      activityListeners.add(listener);
      return () => {
        activityListeners.delete(listener);
      };
    },
    updateInstall: () => answer('updateInstall', install),
    downloadUpdate: (onProgress) =>
      answer('downloadUpdate', () => {
        const status = fake.data.updateStatus?.result;
        if (status?.state !== 'available') {
          return reject('updateUnavailable');
        }
        onProgress({ received: 1, total: 2 });
        const { version } = status;
        const path = `~/.cache/pluton-control/updates/pluton-control_${version}_amd64.deb`;
        fake.data.updateInstall = {
          ...install(),
          ready: { version, path, sha256: 'a'.repeat(64) },
        };
        return fake.data.updateInstall;
      }),
    cancelUpdateDownload: () => answer('cancelUpdateDownload', () => undefined),
    openUpdate: () =>
      answer('openUpdate', () => (install().ready ? undefined : reject('updateUnavailable'))),
    openLink: (url) =>
      answer('openLink', () => {
        if (!url.startsWith('https://github.com/')) {
          reject('invalidLink');
        }
      }),
    settings: () => answer('settings', () => fake.data.settings),
    setPreference: (change) =>
      answer('setPreference', () => {
        if (change.key === 'fontSize' && (change.value < 12 || change.value > 20)) {
          reject('configNotSaved');
        }
        const { preferences } = fake.data.settings;
        const { notices } = preferences;
        switch (change.key) {
          case 'aiEnabled':
          case 'aiProvider':
          case 'aiBaseUrl':
          case 'aiModel':
          case 'aiMaxOutputTokens':
          case 'aiDailyTokens':
          case 'aiMonthlyTokens':
          case 'aiInputPrice':
          case 'aiOutputPrice':
          case 'noteAutomatic':
          case 'noteFolder':
          case 'noteHidePrivate':
            // Se leen con `assistant()` y `noteSettings()`, no con las preferencias.
            applyFeature(change);
            break;
          case 'selectedOwner':
          case 'pageSize':
          case 'showHelp':
          case 'reviewDependencies':
          case 'actOnLabeled':
          case 'startScreen':
          case 'moduleOrder':
          case 'hiddenModules':
            preferences.interface = { ...preferences.interface, [change.key]: change.value };
            break;
          case 'savedViews':
            preferences.interface = { ...preferences.interface, views: change.value };
            break;
          case 'notices':
            preferences.notices = { ...notices, enabled: change.value };
            break;
          case 'mutedNotices':
            preferences.notices = { ...notices, muted: change.value };
            break;
          case 'noticeRepoNames':
            preferences.notices = { ...notices, repoNames: change.value };
            break;
          case 'quietHours':
            preferences.notices = { ...notices, quiet: change.value };
            break;
          default:
            fake.data.settings.preferences = { ...preferences, [change.key]: change.value };
        }
        if (change.key === 'hiddenOwners') {
          const hidden = change.value.map((owner) => owner.toLowerCase());
          fake.data.accounts.accounts = fake.data.accounts.accounts.map((account) => ({
            ...account,
            hidden: hidden.includes(account.owner.toLowerCase()),
          }));
        }
        // El núcleo avisa tras cualquier cambio de preferencias.
        queueMicrotask(() => fake.emitDataChanged());
        return fake.data.settings;
      }),
    resetPreferences: () =>
      answer('resetPreferences', () => {
        fake.data.settings.preferences = {
          theme: 'hades',
          language: 'es',
          density: 'comfortable',
          fontSize: 14,
          fontUi: null,
          fontMono: null,
          // Restaurar no vuelve a enseñar lo oculto ni cambia la comprobación de versiones.
          hiddenOwners: fake.data.settings.preferences.hiddenOwners,
          customTheme: null,
          myPc: fake.data.settings.preferences.myPc,
          checkUpdates: fake.data.settings.preferences.checkUpdates,
          notices: fake.data.settings.preferences.notices,
          // El propietario elegido y las vistas no son apariencia.
          interface: {
            ...defaultInterface(),
            selectedOwner: fake.data.settings.preferences.interface.selectedOwner,
            views: fake.data.settings.preferences.interface.views,
          },
        };
        return fake.data.settings;
      }),
    setAutostart: (enabled, hidden) =>
      answer('setAutostart', () => {
        const mode = hidden ? 'hidden' : 'window';
        fake.data.settings.autostart = {
          available: true,
          mode: enabled ? mode : 'off',
          otherExecutable: false,
        };
        return fake.data.settings;
      }),
    fonts: () => answer('fonts', () => fake.data.fonts),
    onDataChanged: (listener) => {
      listeners.add(listener);
      return () => {
        listeners.delete(listener);
      };
    },
    assistant: () => answer('assistant', assistant),
    setAiKey: (key, origin) =>
      answer('setAiKey', () => {
        if (origin !== assistant().origin) {
          reject('aiStale');
        }
        if (!key.trim()) {
          reject('aiInvalid');
        }
        fake.data.assistant = { ...assistant(), hasKey: true };
      }),
    deleteAiKey: () =>
      answer('deleteAiKey', () => {
        fake.data.assistant = { ...assistant(), hasKey: false };
      }),
    aiModels: () => answer('aiModels', () => fake.data.aiModels ?? []),
    aiSharing: () => answer('aiSharing', () => fake.data.aiSharing ?? []),
    setAiIncluded: (repoId, included) =>
      answer('setAiIncluded', () => {
        const found = fake.data.aiSharing?.find((repo) => repo.repoId === repoId);
        (found ?? reject('notFound')).included = included;
      }),
    prepareAi: () =>
      answer('prepareAi', () => {
        if (!assistant().enabled) {
          reject('aiDisabled');
        }
        return fake.data.aiPreview ?? reject('aiNotConfigured');
      }),
    sendAi: (id, accepted, onUpdate) =>
      answer('sendAi', () => {
        const preview = fake.data.aiPreview;
        if (preview?.id !== id) {
          reject('aiStale');
        }
        if (preview?.firstTime && !accepted) {
          reject('aiPreviewRequired');
        }
        for (const update of fake.data.aiUpdates ?? []) {
          onUpdate(update);
        }
      }),
    stopAi: () => answer('stopAi', () => undefined),
    resetAi: () => answer('resetAi', () => undefined),
    noteSettings: () => answer('noteSettings', note),
    writeNote: () =>
      answer('writeNote', () =>
        note().folder
          ? (fake.data.writtenNote ?? reject('noteFolder'))
          : reject('noteNotConfigured'),
      ),
    githubApp: () =>
      answer(
        'githubApp',
        () =>
          fake.data.githubApp ?? { configured: false, session: 'none' as const, installUrl: null },
      ),
    startGithubLogin: () =>
      answer('startGithubLogin', () => fake.data.deviceCode ?? reject('githubAppNotConfigured')),
    waitGithubLogin: () =>
      answer('waitGithubLogin', () => {
        const app = fake.data.githubApp ?? reject('githubAppNotConfigured');
        app.session = 'active';
      }),
    cancelGithubLogin: () => answer('cancelGithubLogin', () => undefined),
    githubInstallations: () =>
      answer('githubInstallations', () => fake.data.githubInstallations ?? []),
    connectWithGithub: (owner) =>
      answer('connectWithGithub', () =>
        /^[\w-]{1,39}$/.test(owner) ? fake.data.connected : reject('invalidOwner'),
      ),
    ...createFakeExtras(() => fake.data, answer),
    ...createGitFake(() => fake.data, answer),
    ...createRemoteFake(() => fake.data, answer),
    signOutGithub: () =>
      answer('signOutGithub', () => {
        const app = fake.data.githubApp ?? reject('githubAppNotConfigured');
        app.session = 'none';
      }),
  };
  return fake;
}
