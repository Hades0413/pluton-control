/** Lo que se pide solo al mirarlo: el archivo del flujo, el historial y el grafo. Se libera al rato de cerrarse. */
import { useQuery } from '@tanstack/react-query';
import { useTransport } from '../../transport/transport';

/** Reabrir enseguida no repite la petición; pasado este rato, no queda nada en memoria. */
const KEPT_MS = 60_000;

/** Fuera de «core»: cada pasada de sincronización repetiría la petición a GitHub. */
const onDemand = { staleTime: KEPT_MS, gcTime: KEPT_MS };

export function useRunHistory(repoId: string, runId: string) {
  const transport = useTransport();
  return useQuery({
    queryKey: ['ci', 'history', repoId, runId],
    queryFn: () => transport.runHistory({ repoId, runId }),
    ...onDemand,
  });
}

export function useWorkflowFile(repoId: string, runId: string, path: string | null) {
  const transport = useTransport();
  return useQuery({
    queryKey: ['ci', 'file', repoId, runId, path],
    queryFn: () => transport.workflowFile({ repoId, runId }, path ?? undefined),
    ...onDemand,
  });
}

export function useBranchGraph(repoId: string) {
  const transport = useTransport();
  return useQuery({
    queryKey: ['ci', 'graph', repoId],
    queryFn: () => transport.branchGraph(repoId),
    ...onDemand,
  });
}
