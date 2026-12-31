/** Lo que comparten las acciones en GitHub: qué deja hacer el token y cómo se envía una. */
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { useState } from 'react';
import { useRepos } from '../../app/queries';
import { useInterface } from '../../app/remember';
import type { RemoteAction } from '../../bindings/RemoteAction';
import type { RemotePowers } from '../../bindings/RemotePowers';
import type { RemoteDone } from '../../bindings/RemoteDone';
import { errorCode, useTransport, type TransportErrorCode } from '../../transport/transport';

const REMOTE = 'remote';
export const POWERS_KEY = [REMOTE, 'powers'] as const;

/** Se puede escribir ahí: el token, y que no sea un repositorio de trabajo o de cliente sin activarlo. */
export const mayWrite = (powers: RemotePowers) => powers.token !== 'no' && !powers.labelLocked;
/** Después de esto no se repite desde el mismo diálogo: puede estar hecho, o ya no es lo que se veía. */
export const isOver = (code: TransportErrorCode) =>
  code === 'remoteUncertain' || code === 'remoteHeadMoved';
/** Los permisos de un token no cambian de un minuto a otro. */
const POWERS_FRESH_MS = 5 * 60_000;

export function usePowers(repoId: string) {
  const transport = useTransport();
  // Cambiar la preferencia o las etiquetas cambia la respuesta: van en la clave.
  const { actOnLabeled } = useInterface();
  const labels = useRepos().data?.repos.find(({ repo }) => repo.id === repoId)?.repo.labels;
  return useQuery({
    queryKey: [...POWERS_KEY, repoId, actOnLabeled, labels?.join() ?? ''],
    queryFn: () => transport.remotePowers(repoId),
    staleTime: POWERS_FRESH_MS,
    gcTime: POWERS_FRESH_MS,
  });
}

export function useRemoteHistory() {
  const transport = useTransport();
  return useQuery({ queryKey: [REMOTE, 'history'], queryFn: () => transport.remoteHistory() });
}

/** Envía una acción ya confirmada, una sola vez. Al acabar, lo que se veía de ese elemento ya no vale. */
export function useAct(repoId: string) {
  const transport = useTransport();
  const client = useQueryClient();
  const [sending, setSending] = useState(false);
  const [failure, setFailure] = useState<TransportErrorCode | null>(null);

  const act = async (action: RemoteAction): Promise<RemoteDone | null> => {
    setSending(true);
    setFailure(null);
    try {
      return await transport.actOnGithub(repoId, action);
    } catch (error) {
      setFailure(errorCode(error));
      return null;
    } finally {
      setSending(false);
      void client.invalidateQueries({ queryKey: [REMOTE, 'history'] });
      void client.invalidateQueries({ queryKey: ['detail', 'pullRequest', repoId] });
    }
  };
  return { act, sending, failure };
}
