/** Buscar y acotar la bandeja. Solo presentación: el orden y las prioridades siguen siendo los del núcleo. */
import type { InboxItem } from '../../bindings/InboxItem';
import type { Label } from '../../bindings/Label';
import type { Priority } from '../../bindings/Priority';
import { fold } from '../../format/text';
import type { FactoryView } from '../views/SavedViews';
import type { FilterRules } from '../views/views';

export interface TodayFilters {
  search: string;
  /** `critical`: secretos filtrados y alertas críticas. */
  only: 'all' | 'critical';
  label: Label | '';
  /** La prioridad elegida en los contadores. */
  priority: Priority | '';
}

export const NO_TODAY_FILTERS: TodayFilters = { search: '', only: 'all', label: '', priority: '' };

export const TODAY_RULES: FilterRules<TodayFilters> = {
  search: null,
  only: ['all', 'critical'],
  label: ['', 'work', 'client'],
  priority: [
    '',
    'leakedSecret',
    'criticalAlert',
    'brokenDefaultBranch',
    'failedDeployment',
    'highAlert',
    'greenPullRequest',
    'token',
  ],
};

export const TODAY_VIEWS: FactoryView[] = [
  { id: 'critical', filters: { only: 'critical' } },
  { id: 'clients', filters: { label: 'client' } },
];

export const isFiltering = ({ search, only, label, priority }: TodayFilters) =>
  search.trim() !== '' || only !== 'all' || label !== '' || priority !== '';

/** En qué contador cae cada elemento. */
function priorityOf(item: InboxItem): Priority {
  switch (item.kind) {
    case 'dependencyAlert':
      return item.severity === 'critical' ? 'criticalAlert' : 'highAlert';
    case 'brokenDefaultBranch':
    case 'failedDeployment':
    case 'greenPullRequest':
    case 'leakedSecret':
      return item.kind;
    case 'token':
    case 'expiration':
      return 'token';
  }
}

/** `text`: lo que se lee del elemento, con su repositorio y su paquete. */
export function matches(
  item: InboxItem,
  { search, only, label, priority }: TodayFilters,
  text: string,
  labels: readonly Label[],
): boolean {
  const wanted = fold(search.trim());
  return (
    (only === 'all' ||
      item.kind === 'leakedSecret' ||
      (item.kind === 'dependencyAlert' && item.severity === 'critical')) &&
    (priority === '' || priorityOf(item) === priority) &&
    (label === '' || labels.includes(label)) &&
    (!wanted || fold(text).includes(wanted))
  );
}
