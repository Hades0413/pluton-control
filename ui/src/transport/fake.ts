/** El transporte de las pruebas. Rechaza las mismas entradas que el núcleo, con los mismos códigos. */
import type { AccountsReport } from '../bindings/AccountsReport';
import type { AppInfo } from '../bindings/AppInfo';
import type { AppStatus } from '../bindings/AppStatus';
import type { CiReport } from '../bindings/CiReport';
import type { ConnectedAccount } from '../bindings/ConnectedAccount';
import type { DataStatus } from '../bindings/DataStatus';
import type { DependencyAlertDetail } from '../bindings/DependencyAlertDetail';
import type { Fonts } from '../bindings/Fonts';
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
import { TransportError, type Transport, type TransportErrorCode } from './transport';

export interface FakeData {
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
  updateStatus?: UpdateStatus;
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
  /** Como al pulsar un aviso. */
  emitOpenToday(key: string | null): void;
}

export function createFakeTransport(data: FakeData): FakeTransport {
  const listeners = new Set<() => void>();
  const openers = new Set<(key: string | null) => void>();
  /** De qué prioridad salió cada pospuesto. */
  const taken = new Map<string, number>();
  const labelRules = () => fake.data.settings.labelRules ?? reject('config');
  const sameScope = (a: Scope, b: Scope) =>
    a.owner.toLowerCase() === b.owner.toLowerCase() &&
    a.repo?.toLowerCase() === b.repo?.toLowerCase();
  /** El núcleo avisa tras cualquier cambio. */
  const changed = () => queueMicrotask(() => fake.emitDataChanged());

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

  const fake: FakeTransport = {
    data,
    failures: {},
    calls: [],
    watching: 0,
    emitDataChanged: () => listeners.forEach((listener) => listener()),
    emitOpenToday: (key) => openers.forEach((listener) => listener(key)),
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
    syncNow: () => answer('syncNow', () => undefined),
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
          checkUpdates: fake.data.settings.preferences.checkUpdates,
          notices: fake.data.settings.preferences.notices,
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
  };
  return fake;
}
