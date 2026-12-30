/**
 * Solo se dibujan las filas que se ven (y unas pocas más): 2000 commits van igual de ligeros que 20. Todas las filas
 * miden lo mismo; la altura se toma de la primera dibujada, así sigue al tamaño de letra.
 */
import { useCallback, useEffect, useRef, useState } from 'react';

const OVERSCAN = 8;
/** Sin medidas (antes de pintar, o en las pruebas) se supone esto. */
const ROW = 36;
const VIEWPORT = 720;

const rowHeight = (element: HTMLElement) =>
  element.querySelector<HTMLElement>('[data-vrow]')?.offsetHeight || ROW;

export function useVirtual(count: number) {
  const scroller = useRef<HTMLDivElement>(null);
  const [view, setView] = useState({ top: 0, height: VIEWPORT, row: ROW });

  const measure = useCallback(() => {
    const element = scroller.current;
    if (!element) {
      return;
    }
    const row = rowHeight(element);
    const next = { top: element.scrollTop, height: element.clientHeight || VIEWPORT, row };
    setView((old) =>
      old.row === next.row &&
      old.height === next.height &&
      Math.abs(old.top - next.top) < (old.row * OVERSCAN) / 2
        ? old
        : next,
    );
  }, []);

  useEffect(() => {
    const element = scroller.current;
    if (!element) {
      return;
    }
    element.addEventListener('scroll', measure, { passive: true });
    // Avisa también nada más empezar a mirar: esa es la primera medida.
    const observer = typeof ResizeObserver === 'function' ? new ResizeObserver(measure) : null;
    observer?.observe(element);
    return () => {
      element.removeEventListener('scroll', measure);
      observer?.disconnect();
    };
  }, [measure, count]);

  const visible = Math.ceil(view.height / view.row) + OVERSCAN * 2;
  const first = Math.max(0, Math.min(count - visible, Math.floor(view.top / view.row) - OVERSCAN));
  const last = Math.min(count, first + visible);

  /** Deja la fila `index` a la vista; `center`, en medio. */
  const reveal = (index: number, center = false) => {
    const element = scroller.current;
    if (!element) {
      return;
    }
    const row = rowHeight(element);
    const at = index * row;
    const height = element.clientHeight || VIEWPORT;
    if (center) {
      element.scrollTop = Math.max(0, at - height / 2);
    } else if (at < element.scrollTop) {
      element.scrollTop = at;
    } else if (at + row > element.scrollTop + height) {
      element.scrollTop = at + row - height;
    }
    measure();
  };

  const before = first * view.row;
  const after = (count - last) * view.row;
  return { scroller, first, last, before, after, reveal };
}

/** Da a un hueco del principio o del final el alto de las filas que no se dibujan. */
export const gap = (height: number) => (element: HTMLElement | null) => {
  if (element) {
    element.style.height = `${height}px`;
  }
};
