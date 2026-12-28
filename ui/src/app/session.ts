/**
 * Lo que la persona deja puesto (filtros, grupos abiertos, cuánto se ha desplegado) se conserva al cambiar de pantalla.
 * Vive en memoria lo que dura la ventana: nada va al almacenamiento.
 */
import { createContext, use, useState } from 'react';

export type SessionStore = Map<string, unknown>;

export const SessionContext = createContext<SessionStore | null>(null);

/** Como `useState`, pero recuerda el valor bajo `key` aunque el componente se desmonte. */
export function useSessionState<T>(key: string, initial: T): [T, (next: T) => void] {
  const store = use(SessionContext);
  const [value, setValue] = useState<T>(() => (store?.has(key) ? (store.get(key) as T) : initial));
  const set = (next: T) => {
    store?.set(key, next);
    setValue(next);
  };
  return [value, set];
}
