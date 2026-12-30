/** Qué sección de Ajustes se está viendo, para marcarla en el índice. */
import { useEffect, useRef, useState } from 'react';

/** Cuánto por debajo del borde puede empezar un título para contar ya como la sección que se lee. */
const MARGIN = 96;

/**
 * La última cuyo título ha pasado la línea. Al final del recorrido las de abajo no llegan a subir: se toma la última.
 */
export function sectionAt(tops: readonly number[], line: number, atEnd: boolean): number {
  if (atEnd) {
    return tops.length - 1;
  }
  return Math.max(
    0,
    tops.findLastIndex((top) => top <= line),
  );
}

export function useCurrentSection(ids: readonly string[]) {
  const [current, setCurrent] = useState(ids[0]);
  // La elegida en el índice manda sobre el desplazamiento que ella misma provoca.
  const chosen = useRef(false);
  const list = ids.join(' ');
  useEffect(() => {
    const onScroll = (event: Event) => {
      const scroller = event.target;
      if (!(scroller instanceof HTMLElement) || !scroller.hasAttribute('data-scroll')) {
        return;
      }
      if (chosen.current) {
        chosen.current = false;
        return;
      }
      const found = list.split(' ');
      const tops = found.map(
        (id) => document.getElementById(id)?.getBoundingClientRect().top ?? Infinity,
      );
      const atEnd = scroller.scrollTop + scroller.clientHeight >= scroller.scrollHeight - 2;
      setCurrent(found[sectionAt(tops, scroller.getBoundingClientRect().top + MARGIN, atEnd)]);
    };
    // El desplazamiento no burbujea: se escucha en la captura.
    document.addEventListener('scroll', onScroll, true);
    return () => document.removeEventListener('scroll', onScroll, true);
  }, [list]);
  const jumped = (id: string) => {
    const scroller = document.querySelector<HTMLElement>('[data-scroll]');
    const top = scroller?.scrollTop;
    setCurrent(id);
    chosen.current = true;
    // Si no hubo que moverse, no llega ningún desplazamiento que descartar.
    requestAnimationFrame(() => {
      if (scroller?.scrollTop === top) {
        chosen.current = false;
      }
    });
  };
  return [current, jumped] as const;
}
