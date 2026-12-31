/** Actuar en GitHub y usar un mismo token para varios propietarios: sus órdenes. */
import type { InvokeArgs } from '@tauri-apps/api/core';
import type { z } from 'zod/mini';
import type { ConnectedAccount } from '../bindings/ConnectedAccount';
import type { RemoteAction } from '../bindings/RemoteAction';
import type { RemoteDone } from '../bindings/RemoteDone';
import type { RemoteEntry } from '../bindings/RemoteEntry';
import type { RemotePowers } from '../bindings/RemotePowers';

export interface RemoteTransport {
  /** Qué deja hacer el token en ese repositorio. Solo lee. */
  remotePowers(repoId: string): Promise<RemotePowers>;
  /** Cambia algo en GitHub: siempre después de que la persona lo confirme. */
  actOnGithub(repoId: string, action: RemoteAction): Promise<RemoteDone>;
  remoteHistory(): Promise<RemoteEntry[]>;
  /** Los propietarios sin conectar a los que llega el token de una cuenta. */
  tokenOwners(accountId: string): Promise<string[]>;
  connectSameToken(accountId: string, owner: string): Promise<ConnectedAccount>;
}

type Call = <T>(command: string, schema: z.ZodMiniType<T>, args?: InvokeArgs) => Promise<T>;

export function remoteTransport(call: Call): RemoteTransport {
  const schemas = () => import('./remote-schemas');
  return {
    remotePowers: async (repoId) =>
      call('get_remote_powers', (await schemas()).powersSchema, { repoId }),
    actOnGithub: async (repoId, action) =>
      call('act_on_github', (await schemas()).doneSchema, { repoId, action }),
    remoteHistory: async () => call('get_remote_history', (await schemas()).historySchema),
    tokenOwners: async (accountId) =>
      call('list_token_owners', (await schemas()).ownersSchema, { accountId }),
    connectSameToken: async (accountId, owner) =>
      call('connect_same_token', (await schemas()).connectedAccountSchema, { accountId, owner }),
  };
}
