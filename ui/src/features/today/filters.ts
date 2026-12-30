/** Buscar y acotar la bandeja. Solo presentación: el orden y las prioridades siguen siendo los del núcleo. */
import type { InboxItem } from '../../bindings/InboxItem';
import type { Label } from '../../bindings/Label';
import { fold } from '../repos/filters';
import type { FactoryView } from '../views/SavedViews';
import type { FilterRules } from '../views/views';

export interface TodayFilters {
  search: string;
  /** `critical`: secretos filtrados y alertas críticas. */
  only: 'all' | 'critical';
  label: Label | '';
}

export const NO_TODAY_FILTERS: TodayFilters = { search: '', only: 'all', label: '' };

export const TODAY_RULES: FilterRules<TodayFilters> = {
  search: null,
  only: ['all', 'critical'],
  label: ['', 'work', 'client'],
};

export const TODAY_VIEWS: FactoryView[] = [
  { id: 'critical', filters: { only: 'critical' } },
  { id: 'clients', filters: { label: 'client' } },
];

export const isFiltering = ({ search, only, label }: TodayFilters) =>
  search.trim() !== '' || only !== 'all' || label !== '';

/** `text`: lo que se lee del elemento, con su repositorio y su paquete. */
export function matches(
  item: InboxItem,
  { search, only, label }: TodayFilters,
  text: string,
  labels: readonly Label[],
): boolean {
  return (
    (only === 'all' ||
      item.kind === 'leakedSecret' ||
      (item.kind === 'dependencyAlert' && item.severity === 'critical')) &&
    (label === '' || labels.includes(label)) &&
    fold(text).includes(fold(search.trim()))
  );
}
