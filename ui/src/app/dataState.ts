/**
 * En qué estado están los datos, dicho una sola vez. Solo sale de lo que el núcleo cuenta: fallos por fuente,
 * repositorios sin consultar, la antigüedad del dato más viejo y si está atendiendo una actualización pedida.
 */
import type { DataStatus } from '../bindings/DataStatus';
import type { SyncError } from '../bindings/SyncError';

/** La cadencia más lenta y un margen, como `STALE_SECS` del núcleo. */
export const STALE_SECS = 65 * 60;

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

/** En rojo: no se puede leer nada o hace falta que la persona actúe. */
export function isUrgent(sources: DataStatus['sources']): boolean {
  const failures = currentFailures(sources);
  return (
    failures.some(({ error }) => ACTIONABLE.includes(error)) ||
    (failures.length > 0 && sources.every((source) => currentFailures([source]).length > 0))
  );
}

export type DataState =
  'requested' | 'offline' | 'problem' | 'updating' | 'never' | 'stale' | 'partial' | 'ok';

/** `refreshing`: el núcleo está atendiendo un «Actualizar ahora». */
export function dataState(data: DataStatus, now: number, refreshing: boolean): DataState {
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
