/** Abrir un repositorio (o un archivo) en el editor o la terminal de este equipo. La lista se pide al usarla. */
import { useQueryClient } from '@tanstack/react-query';
import { useSession } from '../../../app/session';
import type { LocalApp } from '../../../bindings/LocalApp';
import type { LocalAppKind } from '../../../bindings/LocalAppKind';
import { useTransport, type Transport } from '../../../transport/transport';

const LAST = 'git.editor';

export const appsQuery = (transport: Transport) => ({
  queryKey: ['git', 'apps'],
  queryFn: () => transport.localApps(),
  staleTime: Infinity,
  gcTime: Infinity,
});

export function useOpenIn() {
  const transport = useTransport();
  const client = useQueryClient();
  const session = useSession();

  /** Primero los editores (el último elegido, delante) y después las terminales. */
  const sorted = (apps: readonly LocalApp[]) => {
    const last = session.get(LAST);
    const rank = (app: LocalApp) => (app.kind === 'terminal' ? 2 : app.id === last ? 0 : 1);
    return [...apps].sort((a, b) => rank(a) - rank(b));
  };
  const open = (id: string, app: LocalApp, path: string | null) => {
    if (app.kind === 'editor') {
      session.set(LAST, app.id);
    }
    return transport.openLocalIn(id, app.id, app.kind === 'editor' ? path : null);
  };
  /** El preferido de esa clase, para el atajo; `false` si no hay ninguno. */
  const first = async (id: string, kind: LocalAppKind) => {
    const app = sorted(await client.fetchQuery(appsQuery(transport))).find((a) => a.kind === kind);
    if (app) {
      await open(id, app, null);
    }
    return Boolean(app);
  };
  return { sorted, open, first };
}
