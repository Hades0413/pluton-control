import { useSyncExternalStore } from 'react';

/** La hora para las antigüedades: basta con refrescarla de vez en cuando. */
const AGE_TICK_MS = 15_000;

interface Clock {
  subscribe: (listener: () => void) => () => void;
  read: () => number;
}

/**
 * Un solo temporizador por cadencia para todo lo que hay en pantalla. Se para sin nadie mirando o con la ventana
 * oculta; al volver a verse se pone en hora.
 */
function createClock(period: number): Clock {
  const listeners = new Set<() => void>();
  let now = Date.now();
  let timer: ReturnType<typeof setInterval> | undefined;
  const tick = () => {
    now = Date.now();
    listeners.forEach((each) => each());
  };
  // Deja el temporizador como toca: ninguno sin nadie mirando o con la ventana oculta.
  const reset = () => {
    clearInterval(timer);
    timer = document.hidden || !listeners.size ? undefined : setInterval(tick, period);
  };
  const onVisibility = () => {
    reset();
    if (!document.hidden) {
      tick();
    }
  };
  const watch = (method: 'addEventListener' | 'removeEventListener') =>
    document[method]('visibilitychange', onVisibility);
  return {
    subscribe(listener) {
      listeners.add(listener);
      now = Date.now();
      if (listeners.size === 1) {
        watch('addEventListener');
        reset();
      }
      return () => {
        listeners.delete(listener);
        if (listeners.size === 0) {
          watch('removeEventListener');
          reset();
        }
      };
    },
    read: () => now,
  };
}

const clocks = new Map<number, Clock>();

function useClock<T>(period: number, pick: (now: number) => T): T {
  let clock = clocks.get(period);
  if (!clock) {
    clock = createClock(period);
    clocks.set(period, clock);
  }
  const { subscribe, read } = clock;
  return useSyncExternalStore(subscribe, () => pick(read()));
}

/** La hora actual en milisegundos, refrescada cada `period`. Solo se vuelve a dibujar quien la pide. */
export const useNow = (period: number = AGE_TICK_MS) => useClock(period, (now) => now);

/** Un texto que depende de la hora: solo se vuelve a dibujar cuando el texto cambia. */
export const useNowText = (text: (now: number) => string) => useClock(AGE_TICK_MS, text);
