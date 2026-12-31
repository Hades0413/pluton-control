/** Arrastrar un repositorio a otro grupo, con el puntero. Lo mismo está en su menú, que va con teclado. */
import { useEffect, useRef, type RefObject } from 'react';

/** Lo que hay que mover para que cuente como arrastrar y no como clic. */
const SLACK = 6;

export function useRowDrag(
  area: RefObject<HTMLElement | null>,
  onDrop: (repo: string, group: string) => void,
  ghostClass: string,
): void {
  const drop = useRef(onDrop);
  useEffect(() => {
    drop.current = onDrop;
  });
  useEffect(() => {
    const element = area.current;
    if (!element) {
      return;
    }
    let from: { id: string; name: string; group: string; x: number; y: number } | null = null;
    let ghost: HTMLElement | null = null;
    let over: HTMLElement | null = null;
    const aim = (next: HTMLElement | null) => {
      over?.removeAttribute('data-drop');
      over = next;
      over?.setAttribute('data-drop', '');
    };
    const groupAt = (target: EventTarget | null) =>
      target instanceof Element ? target.closest<HTMLElement>('[data-group]') : null;
    const move = (event: PointerEvent) => {
      if (!from) {
        return;
      }
      if (!ghost) {
        if (Math.hypot(event.clientX - from.x, event.clientY - from.y) < SLACK) {
          return;
        }
        ghost = document.body.appendChild(document.createElement('span'));
        ghost.className = ghostClass;
        ghost.textContent = from.name;
      }
      ghost.style.left = `${event.clientX}px`;
      ghost.style.top = `${event.clientY}px`;
      const next = groupAt(document.elementFromPoint(event.clientX, event.clientY));
      aim(next && next.dataset['group'] !== from.group ? next : null);
    };
    const stop = () => {
      from = null;
      aim(null);
      ghost?.remove();
      ghost = null;
      window.removeEventListener('pointermove', move);
      window.removeEventListener('pointerup', up);
      window.removeEventListener('pointercancel', stop);
    };
    const up = () => {
      if (from && ghost) {
        // El clic que sigue al soltar no abre el repositorio.
        const swallow = (event: Event) => event.stopPropagation();
        window.addEventListener('click', swallow, { capture: true, once: true });
        setTimeout(() => window.removeEventListener('click', swallow, true));
        if (over) {
          drop.current(from.id, over.dataset['name'] ?? '');
        }
      }
      stop();
    };
    const down = (event: PointerEvent) => {
      const target = event.target as Element;
      const row = target.closest<HTMLElement>('[data-repo]');
      if (event.button !== 0 || !row || target.closest('[aria-haspopup]')) {
        return;
      }
      from = {
        id: row.dataset['repo']!,
        name: row.dataset['label']!,
        group: groupAt(row)?.dataset['group'] ?? '',
        x: event.clientX,
        y: event.clientY,
      };
      window.addEventListener('pointermove', move);
      window.addEventListener('pointerup', up);
      window.addEventListener('pointercancel', stop);
    };
    element.addEventListener('pointerdown', down);
    return () => {
      stop();
      element.removeEventListener('pointerdown', down);
    };
  }, [area, ghostClass]);
}
