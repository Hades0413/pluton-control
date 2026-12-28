import { useSyncExternalStore } from 'react';

/** La hora para las antigüedades: basta con refrescarla de vez en cuando. */
const AGE_TICK_MS = 15_000;

interface Clock {
  subscribe: (listener: () => void) => () => void;
  read: () => number;
}

/** Un solo temporizador por cadencia para todo lo que hay en pantalla; sin nadie mirando, se para. */
function createClock(period: number): Clock {
  const listeners = new Set<() => void>();
  let now = Date.now();
  let timer: ReturnType<typeof setInterval> | undefined;
  return {
    subscribe(listener) {
      listeners.add(listener);
      now = Date.now();
      timer ??= setInterval(() => {
        now = Date.now();
        listeners.forEach((each) => each());
      }, period);
      return () => {
        listeners.delete(listener);
        if (listeners.size === 0) {
          clearInterval(timer);
          timer = undefined;
        }
      };
    },
    read: () => now,
  };
}

const clocks = new Map<number, Clock>();

/** La hora actual en milisegundos, refrescada cada `period`. Solo se vuelve a dibujar quien la pide. */
export function useNow(period: number = AGE_TICK_MS): number {
  let clock = clocks.get(period);
  if (!clock) {
    clock = createClock(period);
    clocks.set(period, clock);
  }
  return useSyncExternalStore(clock.subscribe, clock.read);
}
