/** El detalle de un cambio: se pide al abrirlo, tras un momento, para no pedir los que solo se recorren. */
import { useQuery } from '@tanstack/react-query';
import { useTransport, type Transport } from '../../transport/transport';
import { SETTLE_MS } from '../detail/remote';
import { fromCommit, type ViewerLoad } from '../diff/viewer';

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

/** El mismo cambio, para el visor; `list`: de dónde sale, para pasar al anterior y al siguiente. */
export function commitLoad(
  transport: Transport,
  repoId: string,
  sha: string,
  list?: readonly string[],
): ViewerLoad {
  return {
    key: ['viewer', 'commit', repoId],
    sha,
    ...(list ? { list } : {}),
    read: async (each) => fromCommit(await transport.commit(repoId, each)),
  };
}
