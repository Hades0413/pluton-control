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

export type DataState = 'requested' | 'offline' | 'updating' | 'problem' | 'never' | 'stale' | 'ok';

/** `refreshing`: el núcleo está atendiendo un «Actualizar ahora». */
export function dataState(data: DataStatus, now: number, refreshing: boolean): DataState {
  if (refreshing) {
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
