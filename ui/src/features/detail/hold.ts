/**
 * Mientras alguien escribe, envía o lee el resultado de una acción, su panel no se va aunque el elemento salga de la
 * lista: se perdería lo escrito o el «no se sabe si se ha hecho».
 */
import { useEffect, useState, useSyncExternalStore } from 'react';

let holds = 0;
const listeners = new Set<() => void>();
const change = (by: 1 | -1) => {
  holds += by;
  listeners.forEach((listener) => listener());
};
const subscribe = (listener: () => void) => {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
};

export function useHold(active: boolean) {
  useEffect(() => {
    if (!active) {
      return;
    }
    change(1);
    return () => change(-1);
  }, [active]);
}

/** Lo encontrado o, si ha desaparecido con algo a medias, lo último que se vio de ese mismo elemento. */
export function useKept<T>(found: T | undefined, selected: string | null): T | undefined {
  const held = useSyncExternalStore(subscribe, () => holds > 0);
  const [kept, setKept] = useState<{ key: string; value: T } | null>(null);
  if (found !== undefined && selected !== null && kept?.value !== found) {
    setKept({ key: selected, value: found });
  }
  return found ?? (held && kept?.key === selected ? kept.value : undefined);
}
