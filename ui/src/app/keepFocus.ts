/**
 * El foco no se pierde cuando lo que lo tenía deja de existir sin que la persona haya hecho nada: una ejecución que
 * termina con su detalle abierto cambia de lista, y su panel se vuelve a dibujar.
 */
import { useEffect } from 'react';
import { rowElement } from '../features/detail/selection';

interface Held {
  element: HTMLElement;
  row: string | null;
  label: string | null;
  inPanel: boolean;
}

/** Lo que merece la pena recordar: una fila de una lista o algo del panel de detalle. */
function held(element: HTMLElement): Held | null {
  const row = element.closest<HTMLElement>('[data-row]')?.dataset['row'] ?? null;
  const inPanel = element.closest('[data-panel]') !== null;
  const label = element.getAttribute('aria-label') ?? element.textContent;
  return row !== null || inPanel ? { element, row, label, inPanel } : null;
}

function replacement({ row, label, inPanel }: Held): HTMLElement | null {
  const panel = document.querySelector<HTMLElement>('[data-panel]');
  if (inPanel && panel) {
    const same = [...panel.querySelectorAll<HTMLElement>('button, a[href], [tabindex]')].find(
      (each) => (each.getAttribute('aria-label') ?? each.textContent) === label,
    );
    return same ?? panel;
  }
  return (row !== null && rowElement(row)) || panel || document.querySelector('h1');
}

export function useKeepFocus(): void {
  useEffect(() => {
    let last: Held | null = null;
    const remember = (event: FocusEvent) => {
      last = event.target instanceof HTMLElement ? held(event.target) : null;
    };
    // Con el puntero, soltar el foco es cosa de la persona: no se le devuelve.
    const forget = () => {
      last = null;
    };
    const observer = new MutationObserver(() => {
      if (!last || last.element.isConnected || document.activeElement !== document.body) {
        return;
      }
      replacement(last)?.focus();
    });
    document.addEventListener('focusin', remember);
    document.addEventListener('pointerdown', forget);
    observer.observe(document.body, { childList: true, subtree: true });
    return () => {
      observer.disconnect();
      document.removeEventListener('focusin', remember);
      document.removeEventListener('pointerdown', forget);
    };
  }, []);
}
