import { useEffect, useState } from 'react';
import type { RunUpdate } from '../../bindings/RunUpdate';
import { useTransport, type TransportErrorCode } from '../../transport/transport';
import { SETTLE_MS } from '../detail/remote';

/** GitHub tarda un momento en dar por relanzada una ejecución. */
const RESTART_MS = 3000;
/** Y a veces más: si aún la da por acabada, se vuelve a mirar. */
const RESTART_TRIES = 4;

/**
 * Lo último de una ejecución mientras el componente esté montado. Quien lo usa pone `key` por
 * ejecución; con otra `round` se vuelve a mirar, porque una terminada ya no se sigue. */
export function useLiveRun(repoId: string, runId: string, round = 0) {
  const transport = useTransport();
  const [update, setUpdate] = useState<RunUpdate | null>(null);
  const [failure, setFailure] = useState<TransportErrorCode | null>(null);
  useEffect(() => {
    let stop: (() => void) | undefined;
    let timer: ReturnType<typeof setTimeout>;
    let tries = round === 0 ? 1 : RESTART_TRIES;
    const watch = () => {
      tries -= 1;
      stop = transport.watchRun(
        { repoId, runId },
        (next) => {
          setUpdate(next);
          setFailure(null);
          if (next.kind !== 'detail') {
            return;
          }
          if (next.detail.run.status.state !== 'completed') {
            // Ya se mueve: cuando acabe, habrá acabado.
            tries = 0;
          } else if (next.detail.finished && tries > 0) {
            stop?.();
            clearTimeout(timer);
            timer = setTimeout(watch, RESTART_MS);
          }
        },
        (error) => setFailure(error.code),
      );
    };
    // Recorriendo la lista deprisa no se empieza a mirar cada ejecución por la que se pasa.
    timer = setTimeout(watch, round === 0 ? SETTLE_MS : RESTART_MS);
    return () => {
      clearTimeout(timer);
      stop?.();
    };
  }, [transport, repoId, runId, round]);
  return { update, failure };
}
