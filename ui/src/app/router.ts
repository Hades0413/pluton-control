/**
 * Rutas en el fragmento de la URL (`#/ci`). Son pocas y sin parámetros: no compensa una librería, y siguen siendo
 * direcciones reales para una futura web (ADR-0001).
 */
import { useSyncExternalStore } from 'react';

export const ROUTES = [
  'today',
  'pulls',
  'ci',
  'repos',
  'git',
  'pc',
  'calendar',
  'trends',
  'assistant',
  'guide',
  'settings',
] as const;
export type Route = (typeof ROUTES)[number];

export const href = (route: Route) => `#/${route}`;

export function parseRoute(hash: string): Route {
  return ROUTES.find((route) => href(route) === hash) ?? 'today';
}

function subscribe(listener: () => void) {
  window.addEventListener('hashchange', listener);
  return () => window.removeEventListener('hashchange', listener);
}

export function useRoute(): Route {
  return useSyncExternalStore(subscribe, () => parseRoute(window.location.hash));
}
