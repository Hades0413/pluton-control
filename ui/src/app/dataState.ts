/**
 * En qué estado están los datos, dicho una sola vez. Solo sale de lo que el núcleo cuenta: fallos por fuente,
 * repositorios sin consultar, la antigüedad del dato más viejo y si está atendiendo una actualización pedida.
 */
import type { DataStatus } from '../bindings/DataStatus';
import type { SyncError } from '../bindings/SyncError';

/** La cadencia más lenta y un margen, como `STALE_SECS` del núcleo. */
export const STALE_SECS = 75 * 60;

export interface SourceFailure {
  error: SyncError;
  accountIds: string[];
  resources: DataStatus['sources'][number]['resource'][];
}

/** Los fallos vigentes, uno por motivo: cien fuentes sin red son un solo aviso. */
export function currentFailures(sources: DataStatus['sources']): SourceFailure[] {
  const found = new Map<SyncError, SourceFailure>();
  for (const { accountId, resource, lastOk, lastError } of sources) {
    if (!lastError || (lastOk !== null && lastError.at < lastOk)) {
      continue;
    }
    const failure = found.get(lastError.error) ?? {
      error: lastError.error,
      accountIds: [],
      resources: [],
    };
    if (!failure.accountIds.includes(accountId)) {
      failure.accountIds.push(accountId);
    }
    if (!failure.resources.includes(resource)) {
      failure.resources.push(resource);
    }
    found.set(lastError.error, failure);
  }
  return [...found.values()];
}

/** Los que no se quitan solos: la persona tiene que hacer algo. */
export const ACTIONABLE: readonly SyncError[] = ['unauthorized', 'forbidden', 'keyring'];

const markOf = ({ accountId, resource, lastError }: DataStatus['sources'][number]) =>
  `${accountId} ${resource} ${lastError?.at}`;

/** Los fallos que ya había, para no presentarlos como actuales mientras se atiende una actualización. */
export const failureMarks = (sources: DataStatus['sources']): ReadonlySet<string> =>
  new Set(sources.filter((source) => source.lastError).map(markOf));

export const withoutFailures = (
  sources: DataStatus['sources'],
  marks: ReadonlySet<string>,
): DataStatus['sources'] =>
  sources.map((source) => (marks.has(markOf(source)) ? { ...source, lastError: null } : source));

/** Sin conexión: falla la red y no se ha leído bien ninguna fuente después del último de esos fallos. */
function isOffline(sources: DataStatus['sources']): boolean {
  const failed = sources.flatMap(({ lastOk, lastError }) =>
    lastError?.error === 'network' && (lastOk === null || lastError.at >= lastOk)
      ? [lastError.at]
      : [],
  );
  const last = Math.max(...failed);
  return failed.length > 0 && !sources.some(({ lastOk }) => lastOk !== null && lastOk > last);
}

/** En rojo: hace falta que la persona actúe. */
export const isUrgent = (sources: DataStatus['sources']): boolean =>
  currentFailures(sources).some(({ error }) => ACTIONABLE.includes(error));

/** Desde aquí un fallo pasajero deja de serlo. */
export const OVERDUE_SECS = 60 * 60;

/** Algo lleva más de una hora sin conseguirse. */
export const isOverdue = (sources: DataStatus['sources'], now: number): boolean =>
  sources.some(
    (source) =>
      source.lastOk !== null &&
      now - source.lastOk > OVERDUE_SECS &&
      currentFailures([source]).length > 0,
  );

/** Lo que no falla está leído y reciente: se puede decir sin engañar. */
export function restUpToDate(data: DataStatus, now: number): boolean {
  const rest = data.sources.filter((source) => currentFailures([source]).length === 0);
  return (
    data.pendingRepos === 0 &&
    !data.gaps.some(({ reason }) => reason === 'notSynced') &&
    rest.length > 0 &&
    rest.every(({ lastOk }) => lastOk !== null && now - lastOk <= STALE_SECS)
  );
}

export interface MissingData {
  error: SyncError;
  accountIds: string[];
  resources: DataStatus['sources'][number]['resource'][];
  /** La lectura buena más antigua de lo que falla; `null` si algo no se ha leído nunca. */
  lastOk: number | null;
}

/** Qué falta exactamente: una línea por motivo y datos afectados, con los propietarios que comparten ambos. */
export function missingData(sources: DataStatus['sources']): MissingData[] {
  const lines = new Map<string, MissingData>();
  for (const accountId of new Set(sources.map((source) => source.accountId))) {
    const own = sources.filter((source) => source.accountId === accountId);
    for (const { error, resources } of currentFailures(own)) {
      const times = own
        .filter((source) => resources.includes(source.resource))
        .map(({ lastOk }) => lastOk);
      const lastOk = times.includes(null) ? null : Math.min(...(times as number[]));
      const key = `${error} ${[...resources].sort().join()}`;
      const line = lines.get(key);
      if (line) {
        line.accountIds.push(accountId);
        line.lastOk =
          line.lastOk === null || lastOk === null ? null : Math.min(line.lastOk, lastOk);
      } else {
        lines.set(key, { error, accountIds: [accountId], resources, lastOk });
      }
    }
  }
  return [...lines.values()].sort(
    (a, b) => Number(ACTIONABLE.includes(b.error)) - Number(ACTIONABLE.includes(a.error)),
  );
}

export type DataState =
  'requested' | 'offline' | 'problem' | 'updating' | 'never' | 'stale' | 'partial' | 'ok';

/** `refreshing`: el núcleo está atendiendo un «Actualizar ahora». `catching`: se está poniendo al día por su cuenta. */
export function dataState(
  data: DataStatus,
  now: number,
  refreshing: boolean,
  catching = false,
): DataState {
  if (refreshing) {
    return 'requested';
  }
  if (isOffline(data.sources)) {
    return 'offline';
  }
  if (currentFailures(data.sources).length > 0) {
    return 'problem';
  }
  if (data.pendingRepos > 0) {
    return 'updating';
  }
  // Tras horas cerrada los datos son viejos, pero ya se están leyendo: eso es lo que hay que decir.
  if (catching) {
    return 'requested';
  }
  if (data.updatedAt === null) {
    return 'never';
  }
  if (now - data.updatedAt > STALE_SECS) {
    return 'stale';
  }
  // Nunca «Al día» si falta algo.
  return data.complete ? 'ok' : 'partial';
}

/** La fuente con la lectura correcta más antigua: es la que hace que los datos parezcan viejos. */
export function oldestSource(sources: DataStatus['sources']) {
  return sources.reduce<DataStatus['sources'][number] | null>(
    (oldest, source) =>
      source.lastOk !== null && (oldest?.lastOk == null || source.lastOk < oldest.lastOk)
        ? source
        : oldest,
    null,
  );
}
