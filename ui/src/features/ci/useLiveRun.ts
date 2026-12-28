import { useEffect, useState } from 'react';
import type { RunUpdate } from '../../bindings/RunUpdate';
import { useTransport, type TransportErrorCode } from '../../transport/transport';
import { SETTLE_MS } from '../detail/remote';

/** Lo último de una ejecución mientras el componente esté montado. Quien lo usa pone `key` por ejecución. */
export function useLiveRun(repoId: string, runId: string) {
  const transport = useTransport();
  const [update, setUpdate] = useState<RunUpdate | null>(null);
  const [failure, setFailure] = useState<TransportErrorCode | null>(null);
  useEffect(() => {
    let stop: (() => void) | undefined;
    // Recorriendo la lista deprisa no se empieza a mirar cada ejecución por la que se pasa.
    const timer = setTimeout(() => {
      stop = transport.watchRun({ repoId, runId }, setUpdate, (error) => setFailure(error.code));
    }, SETTLE_MS);
    return () => {
      clearTimeout(timer);
      stop?.();
    };
  }, [transport, repoId, runId]);
  return { update, failure };
}
