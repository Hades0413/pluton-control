/** Cómo se quiere ver el historial de cada repositorio: ramas ocultas y columnas. Dura lo que la sesión. */
import { useSessionState } from '../../../app/session';
import { EVERYTHING, type BranchView } from './graph';

export function useBranchView(id: string) {
  const [view, setView] = useSessionState<BranchView>(`git.view.${id}`, EVERYTHING);
  return {
    view,
    showAll: () => setView(EVERYTHING),
    solo: (name: string) => setView({ ...view, solo: name }),
    /** Ocultar o enseñar una; con «solo una», enseñarla es salir de ahí. */
    toggle: (name: string) => {
      if (view.solo !== null) {
        setView(EVERYTHING);
      } else if (view.hidden.includes(name)) {
        setView({ hidden: view.hidden.filter((each) => each !== name), solo: null });
      } else {
        setView({ hidden: [...view.hidden, name], solo: null });
      }
    },
  };
}

export const COLUMNS = ['author', 'sha', 'date'] as const;
export type Column = (typeof COLUMNS)[number];
const ALL: readonly Column[] = COLUMNS;

export function useColumns() {
  const [shown, setShown] = useSessionState<readonly Column[]>('git.columns', ALL);
  return {
    shown,
    toggle: (column: Column) =>
      setShown(
        shown.includes(column) ? shown.filter((each) => each !== column) : [...shown, column],
      ),
  };
}
