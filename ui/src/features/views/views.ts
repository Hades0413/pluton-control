/** Las vistas son filtros con nombre. Lo guardado puede venir de cualquier sitio: solo se aplica lo que se entiende. */
import type { SavedView } from '../../bindings/SavedView';
import type { ViewScreen } from '../../bindings/ViewScreen';

/** Los mismos topes que el núcleo (`pluton_domain::interface`). */
export const MAX_VIEWS = 20;
export const MAX_VIEW_NAME = 40;
export const MAX_SEARCH = 100;

export type FilterValues = Record<string, string>;

/** Los valores que admite cada filtro; `null`, texto libre. */
export type FilterRules<T> = { [K in keyof T]: readonly T[K][] | null };

/** Solo lo que se aparta de lo normal: es lo que se guarda. */
export function changed<T extends { [K in keyof T]: string }>(filters: T, none: T): FilterValues {
  return Object.fromEntries(
    (Object.keys(none) as (keyof T & string)[])
      .filter((key) => filters[key] !== none[key])
      .map((key) => [key, filters[key]]),
  );
}

export function restore<T extends { [K in keyof T]: string }>(
  saved: FilterValues,
  none: T,
  rules: FilterRules<T>,
): T {
  const found = { ...none };
  for (const key of Object.keys(none) as (keyof T & string)[]) {
    const value = saved[key];
    const allowed = rules[key] as readonly string[] | null;
    if (value !== undefined && (allowed === null || allowed.includes(value))) {
      found[key] = value as T[typeof key];
    }
  }
  return found;
}

export const sameValues = (one: FilterValues, other: FilterValues) =>
  Object.keys(one).length === Object.keys(other).length &&
  Object.entries(one).every(([key, value]) => other[key] === value);

/** Por qué no vale un nombre; `null` si vale. `current` es el de la vista que se está renombrando. */
export function nameProblem(
  name: string,
  screen: ViewScreen,
  views: readonly SavedView[],
  current?: string,
): 'empty' | 'taken' | null {
  const wanted = name.trim().toLowerCase();
  if (!wanted) {
    return 'empty';
  }
  return views.some(
    (view) => view.screen === screen && view.name !== current && view.name.toLowerCase() === wanted,
  )
    ? 'taken'
    : null;
}
