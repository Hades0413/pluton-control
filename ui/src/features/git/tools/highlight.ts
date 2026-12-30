/**
 * Qué rama se está señalando. Va aparte del estado de React de la pantalla: solo el historial se entera, y señalar una
 * rama no vuelve a pintar el resto.
 */
import { createContext, use, useSyncExternalStore } from 'react';

export class Highlight {
  #tip: string | null = null;
  readonly #listeners = new Set<() => void>();

  subscribe = (listener: () => void) => {
    this.#listeners.add(listener);
    return () => {
      this.#listeners.delete(listener);
    };
  };

  get = () => this.#tip;

  set = (tip: string | null) => {
    if (tip !== this.#tip) {
      this.#tip = tip;
      this.#listeners.forEach((listener) => listener());
    }
  };
}

export const HighlightContext = createContext(new Highlight());

export function useHighlight() {
  return use(HighlightContext);
}

export function useHighlightedTip(): string | null {
  const store = use(HighlightContext);
  return useSyncExternalStore(store.subscribe, store.get);
}
