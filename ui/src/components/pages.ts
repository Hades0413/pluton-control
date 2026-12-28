/** En qué página está cada lista. Se guarda en la sesión para que la selección y los filtros puedan moverla. */
import { useSessionState, type SessionStore } from '../app/session';

export const PAGE_SIZES = [25, 50, 100] as const;
export const DEFAULT_PAGE_SIZE: number = PAGE_SIZES[0];

const pageKey = (id: string) => `page.${id}`;
const sizeKey = (id: string) => `size.${id}`;

export function usePage(id: string, total: number) {
  const [size, setSize] = useSessionState(sizeKey(id), DEFAULT_PAGE_SIZE);
  const [stored, setPage] = useSessionState(pageKey(id), 0);
  // Si la lista se acorta, la última página que quede.
  const page = Math.min(stored, Math.max(0, Math.ceil(total / size) - 1));
  return {
    page,
    size,
    setPage,
    /** La fila que encabezaba la página sigue a la vista. */
    setSize: (next: number) => {
      setSize(next);
      setPage(Math.floor((page * size) / next));
    },
  };
}

/** Pasa a la página en la que está el elemento `index`. */
export function showIndex(store: SessionStore, id: string, index: number): void {
  const size = store.has(sizeKey(id)) ? (store.get(sizeKey(id)) as number) : DEFAULT_PAGE_SIZE;
  store.set(pageKey(id), Math.floor(index / size));
}
