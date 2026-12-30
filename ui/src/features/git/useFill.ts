/** El área de trabajo llega hasta abajo de la ventana: así cada columna se desplaza por su cuenta. */
import { useLayoutEffect, type RefObject } from 'react';

export function useFill(ref: RefObject<HTMLElement | null>): void {
  useLayoutEffect(() => {
    const element = ref.current;
    const scroller = element?.closest<HTMLElement>('[data-scroll]');
    const main = element?.closest('main');
    if (!element || !scroller || !main) {
      return;
    }
    const measure = () => {
      const top =
        element.getBoundingClientRect().top -
        scroller.getBoundingClientRect().top +
        scroller.scrollTop;
      // El margen de abajo de la página se respeta: así no aparece una segunda barra de desplazamiento.
      const bottom = Number.parseFloat(getComputedStyle(main).paddingBottom) || 0;
      const height = scroller.clientHeight - top - bottom;
      element.style.setProperty('--fill', `${Math.floor(height)}px`);
    };
    measure();
    if (typeof ResizeObserver !== 'function') {
      return;
    }
    // La ventana cambia de tamaño o aparece un aviso encima.
    const observer = new ResizeObserver(measure);
    observer.observe(scroller);
    observer.observe(main);
    return () => observer.disconnect();
  }, [ref]);
}
