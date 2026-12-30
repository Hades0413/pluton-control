/**
 * Lo que la persona deja puesto (filtros, grupos abiertos, página, detalle abierto) se conserva al cambiar de pantalla.
 * Vive en memoria lo que dura la ventana: nada va al almacenamiento.
 */
import { createContext, use, useSyncExternalStore } from 'react';

/** Está mientras haya algo preguntado al asistente. */
export const CHAT_HELD = 'assistant.held';

export class SessionStore {
  readonly #values = new Map<string, unknown>();
  readonly #listeners = new Set<() => void>();

  subscribe = (listener: () => void) => {
    this.#listeners.add(listener);
    return () => {
      this.#listeners.delete(listener);
    };
  };

  has(key: string): boolean {
    return this.#values.has(key);
  }

  get(key: string): unknown {
    return this.#values.get(key);
  }

  set(key: string, value: unknown): void {
    this.#values.set(key, value);
    this.#emit();
  }

  /** Todo lo recordado, para guardarlo mientras no hay ventana. */
  entries(): Record<string, unknown> {
    return Object.fromEntries(this.#values);
  }

  /** Olvida todo lo que empiece por `prefix`: vuelve a su valor inicial. */
  forget(prefix: string): void {
    for (const key of this.#values.keys()) {
      if (key.startsWith(prefix)) {
        this.#values.delete(key);
      }
    }
    this.#emit();
  }

  #emit(): void {
    this.#listeners.forEach((listener) => listener());
  }
}

export const SessionContext = createContext<SessionStore | null>(null);

export function useSession(): SessionStore {
  const store = use(SessionContext);
  if (!store) {
    throw new Error('SessionContext is not provided');
  }
  return store;
}

/**
 * Como `useState`, pero recuerda el valor bajo `key` aunque el componente se desmonte, y lo comparte entre quienes usen
 * la misma clave. `initial` debe ser siempre la misma referencia (una constante o un primitivo).
 */
export function useSessionState<T>(key: string, initial: T): [T, (next: T) => void] {
  const store = useSession();
  const value = useSyncExternalStore(store.subscribe, () =>
    store.has(key) ? (store.get(key) as T) : initial,
  );
  return [value, (next: T) => store.set(key, next)];
}
