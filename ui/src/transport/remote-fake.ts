/** El transporte de las pruebas para las acciones en GitHub: apunta lo pedido y no sale a ningún sitio. */
import type { ConnectedAccount } from '../bindings/ConnectedAccount';
import type { RemoteAction } from '../bindings/RemoteAction';
import type { RemoteEntry } from '../bindings/RemoteEntry';
import type { RemotePowers } from '../bindings/RemotePowers';
import type { RemoteTransport } from './remote';
import { TransportError } from './transport';

export interface RemoteData {
  /** Sin dato, un token que escribe en un repositorio que admite todo. */
  powers?: RemotePowers;
  remoteHistory?: RemoteEntry[];
  tokenOwners?: string[];
  /** Lo enviado, para comprobarlo. */
  acted?: { repoId: string; action: RemoteAction }[];
}

const isBlank = (action: RemoteAction) =>
  (action.kind === 'comment' || action.kind === 'requestChanges') && action.body.trim() === '';

export function createRemoteFake(
  data: () => RemoteData & { connected: ConnectedAccount },
  answer: <T>(name: keyof RemoteTransport, value: () => T) => Promise<T>,
): RemoteTransport {
  const found = (repoId: string) => {
    if (repoId === '999') {
      throw new TransportError('notFound');
    }
  };
  return {
    remotePowers: (repoId) =>
      answer('remotePowers', () => {
        found(repoId);
        return (
          data().powers ?? {
            token: 'yes' as const,
            push: true,
            methods: ['squash', 'merge'],
            labelLocked: false,
          }
        );
      }),
    actOnGithub: (repoId, action) =>
      answer('actOnGithub', () => {
        found(repoId);
        if (isBlank(action)) {
          throw new TransportError('remoteInvalid');
        }
        (data().acted ??= []).push({ repoId, action });
        return { created: action.kind === 'create' ? 12 : null };
      }),
    remoteHistory: () => answer('remoteHistory', () => data().remoteHistory ?? []),
    tokenOwners: () => answer('tokenOwners', () => data().tokenOwners ?? []),
    connectSameToken: () => answer('connectSameToken', () => data().connected),
  };
}
