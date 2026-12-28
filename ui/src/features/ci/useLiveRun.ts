import { useEffect, useState } from 'react';
import type { RunUpdate } from '../../bindings/RunUpdate';
import { useTransport, type TransportErrorCode } from '../../transport/transport';

/** Lo último de una ejecución mientras el componente esté montado. Quien lo usa pone `key` por ejecución. */
export function useLiveRun(repoId: string, runId: string) {
  const transport = useTransport();
  const [update, setUpdate] = useState<RunUpdate | null>(null);
  const [failure, setFailure] = useState<TransportErrorCode | null>(null);
  useEffect(
    () => transport.watchRun({ repoId, runId }, setUpdate, (error) => setFailure(error.code)),
    [transport, repoId, runId],
  );
  return { update, failure };
}
