/** Añadir repositorios: buscarlos en una carpeta del equipo, clonar uno de GitHub o crear uno vacío. */
import { lazy, Suspense, useState } from 'react';
import type { FoundRepos } from '../../bindings/FoundRepos';
import { errorCode, useTransport, type TransportErrorCode } from '../../transport/transport';

const Found = lazy(async () => ({ default: (await import('./AddDialogs')).Found }));
const Clone = lazy(async () => ({ default: (await import('./AddDialogs')).Clone }));
const Create = lazy(async () => ({ default: (await import('./AddDialogs')).Create }));

type Step =
  | { kind: 'searching' }
  | { kind: 'found'; found: FoundRepos; chosen: ReadonlySet<string> }
  | { kind: 'broken'; code: TransportErrorCode };

function useFinder() {
  const transport = useTransport();
  const [step, set] = useState<Step | null>(null);
  const search = () => {
    set({ kind: 'searching' });
    transport.findLocalRepos().then(
      (found) =>
        // Cerrar el selector sin elegir no deja un diálogo vacío.
        set(found.folder === null ? null : { kind: 'found', found, chosen: new Set() }),
      (error: unknown) => set({ kind: 'broken', code: errorCode(error) }),
    );
  };
  return { step, set, search };
}
export type Finder = ReturnType<typeof useFinder>;

/** Las tres formas de añadir, con sus diálogos: `dialogs` va en la pantalla. */
export function useAddRepos(onAdded: (id: string) => void) {
  const finder = useFinder();
  const [dialog, setDialog] = useState<'clone' | 'create' | null>(null);
  const added = (id: string) => {
    setDialog(null);
    onAdded(id);
  };
  return {
    find: finder.search,
    clone: () => setDialog('clone'),
    create: () => setDialog('create'),
    dialogs: (
      <Suspense>
        {finder.step && <Found onFind={finder} onClose={() => finder.set(null)} />}
        {dialog === 'clone' && <Clone onClose={() => setDialog(null)} onCloned={added} />}
        {dialog === 'create' && <Create onClose={() => setDialog(null)} onCreated={added} />}
      </Suspense>
    ),
  };
}
