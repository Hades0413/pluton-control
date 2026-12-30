/** En qué página está cada lista. Se guarda en la sesión para que la selección y los filtros puedan moverla. */
import { useInterface, useRemember } from '../app/remember';
import { useSessionState, type SessionStore } from '../app/session';

export const PAGE_SIZES = [25, 50, 100] as const;

const pageKey = (id: string) => `page.${id}`;

export function usePage(id: string, total: number) {
  // Las filas por página son una sola elección para todas las listas, y se recuerda.
  const size = useInterface().pageSize;
  const remember = useRemember();
  const [stored, setPage] = useSessionState(pageKey(id), 0);
  // Si la lista se acorta, la última página que quede.
  const page = Math.min(stored, Math.max(0, Math.ceil(total / size) - 1));
  return {
    page,
    size,
    setPage,
    /** La fila que encabezaba la página sigue a la vista. */
    setSize: (next: number) => {
      setPage(Math.floor((page * size) / next));
      // Si no se puede guardar, vuelve el de antes: no hace falta decir más junto a una lista.
      remember({ key: 'pageSize', value: next }).catch(() => undefined);
    },
  };
}

/** Pasa a la página en la que está el elemento `index`. */
export function showIndex(store: SessionStore, id: string, index: number, size: number): void {
  store.set(pageKey(id), Math.floor(index / size));
}
