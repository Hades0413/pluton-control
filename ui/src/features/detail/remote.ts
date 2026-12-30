/**
 * El detalle bajo demanda. Cada petición va a GitHub, así que se espera un momento antes de hacerla: quien recorre la
 * lista con las flechas solo pide aquello en lo que se detiene. Una respuesta que llega tarde se queda bajo su clave y
 * nunca se pinta sobre otro elemento.
 */
import { keepPreviousData, useQuery } from '@tanstack/react-query';

/** Lo que hay que quedarse en un elemento para que se pida. */
export const SETTLE_MS = 150;
/** Reabrir enseguida no repite la petición. No va bajo «core»: cada pasada de sincronización la repetiría. */
const FRESH_MS = 60_000;

const DETAIL_KEY = 'detail';

function settle(signal: AbortSignal): Promise<void> {
  return new Promise((resolve, reject) => {
    const timer = setTimeout(resolve, SETTLE_MS);
    signal.addEventListener('abort', () => {
      clearTimeout(timer);
      reject(new Error('aborted'));
    });
  });
}

export function useDetailQuery<T>(
  kind: 'dependencyAlert' | 'secretAlert' | 'secretCode' | 'pullRequest',
  repoId: string,
  number: number,
  load: () => Promise<T>,
  /** Qué parte del elemento: al cambiar se sigue viendo la anterior hasta que llega. */
  part: readonly number[] = [],
) {
  return useQuery({
    queryKey: [DETAIL_KEY, kind, repoId, number, ...part],
    ...(part.length > 0 ? { placeholderData: keepPreviousData } : {}),
    queryFn: async ({ signal }) => {
      await settle(signal);
      return load();
    },
    staleTime: FRESH_MS,
    gcTime: FRESH_MS,
  });
}
