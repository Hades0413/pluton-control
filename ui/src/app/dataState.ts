/**
 * En qué estado están los datos, dicho una sola vez. Solo sale de lo que el núcleo cuenta: fallos por fuente,
 * repositorios sin consultar, la antigüedad del dato más viejo y si se acaba de pedir una actualización.
 */
import type { DataStatus } from '../bindings/DataStatus';
import type { SyncError } from '../bindings/SyncError';

/** La cadencia más lenta y un margen, como `STALE_SECS` del núcleo. */
export const STALE_SECS = 65 * 60;
/** Lo que se espera a que llegue algo nuevo tras «Actualizar ahora» antes de dejar de animar. */
export const REQUEST_SECS = 180;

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

export interface Request {
  /** Cuándo se pidió, en segundos Unix. */
  at: number;
  /** El dato más viejo que había entonces: cuando cambia, ha llegado algo. */
  updatedAt: number | null;
}

export type DataState = 'requested' | 'offline' | 'updating' | 'problem' | 'never' | 'stale' | 'ok';

export function dataState(data: DataStatus, now: number, request: Request | null): DataState {
  if (request && request.updatedAt === data.updatedAt && now - request.at < REQUEST_SECS) {
    return 'requested';
  }
  const failures = currentFailures(data.sources);
  if (failures.some(({ error }) => error === 'network')) {
    return 'offline';
  }
  if (data.pendingRepos > 0) {
    return 'updating';
  }
  if (failures.length > 0) {
    return 'problem';
  }
  if (data.updatedAt === null) {
    return 'never';
  }
  return now - data.updatedAt > STALE_SECS ? 'stale' : 'ok';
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
