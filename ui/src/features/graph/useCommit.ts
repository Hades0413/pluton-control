/** El detalle de un cambio: se pide al abrirlo, tras un momento, para no pedir los que solo se recorren. */
import { useQuery } from '@tanstack/react-query';
import { useTransport } from '../../transport/transport';
import { SETTLE_MS } from '../detail/remote';

export function useCommit(repoId: string, sha: string) {
  const transport = useTransport();
  return useQuery({
    queryKey: ['commit', repoId, sha],
    queryFn: async ({ signal }) => {
      await new Promise((resolve) => setTimeout(resolve, SETTLE_MS));
      signal.throwIfAborted();
      return transport.commit(repoId, sha);
    },
    staleTime: 60_000,
    gcTime: 60_000,
  });
}
