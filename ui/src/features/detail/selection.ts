/** Qué elemento de una lista tiene el detalle abierto, y el paso al anterior o al siguiente. */
import { useRef } from 'react';
import { flushSync } from 'react-dom';
import { useSessionState } from '../../app/session';

export function rowElement(key: string): HTMLElement | undefined {
  return [...document.querySelectorAll<HTMLElement>('[data-row]')].find(
    (each) => each.dataset['row'] === key,
  );
}

export function useSelection(
  id: string,
  /** Las claves en el orden en que se ven, con todas sus páginas y grupos. */
  order: readonly string[],
  /** Pone a la vista (página, grupo) la fila de `key`. */
  reveal: (key: string) => void,
) {
  const [selected, setSelected] = useSessionState<string | null>(`detail.${id}`, null);
  // El foco entra al panel cuando se abre a mano, no al volver a la pantalla con él abierto.
  const enter = useRef(false);
  // Lo que abrió el detalle cuando no fue una fila: allí vuelve el foco al cerrar.
  const opener = useRef<HTMLButtonElement | null>(null);
  const index = selected === null ? -1 : order.indexOf(selected);

  const close = () => {
    const key = selected;
    const from = opener.current;
    opener.current = null;
    if (from?.isConnected) {
      // En estrecho la lista está oculta bajo el panel: hay que quitarlo antes de poder enfocar.
      const scroller = from.closest('[data-scroll]');
      const top = from.getBoundingClientRect().top;
      flushSync(() => setSelected(null));
      // El botón se queda donde estaba aunque la lista cambie de ancho.
      if (scroller) {
        scroller.scrollTop += from.getBoundingClientRect().top - top;
      }
      from.focus();
      return;
    }
    flushSync(() => {
      if (key !== null && order.includes(key)) {
        reveal(key);
      }
      setSelected(null);
    });
    const row = key === null ? undefined : rowElement(key);
    (row ?? document.querySelector('h1'))?.focus();
  };

  return {
    selected,
    index,
    total: order.length,
    /** `true` una sola vez tras abrir a mano: el panel debe tomar el foco. */
    takeFocus: () => {
      const taken = enter.current;
      enter.current = false;
      return taken;
    },
    close,
    /** Pulsar la fila abierta la cierra. */
    open: (key: string) => {
      if (key === selected) {
        close();
        return;
      }
      const active = document.activeElement;
      opener.current =
        active instanceof HTMLButtonElement && !active.matches('[data-row]') ? active : null;
      enter.current = true;
      setSelected(key);
    },
    step: (delta: -1 | 1) => {
      const next = index < 0 ? undefined : order[index + delta];
      if (next === undefined) {
        return;
      }
      flushSync(() => {
        reveal(next);
        setSelected(next);
      });
      const row = rowElement(next);
      // Si se iba de fila en fila, el foco acompaña.
      if (document.activeElement?.matches('[data-row]')) {
        row?.focus();
      }
      row?.scrollIntoView?.({ block: 'nearest' });
    },
  };
}

export type Selection = ReturnType<typeof useSelection>;
