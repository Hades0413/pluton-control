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
}

export function createFakeTransport(data: FakeData): FakeTransport {
  const listeners = new Set<() => void>();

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
        fake.data.settings.preferences = {
          ...fake.data.settings.preferences,
          [change.key]: change.value,
        };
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
