/** Aparte de `filters.ts` para que «Hoy» no cargue todo el filtrado de repositorios. */
import type { Label } from '../../bindings/Label';
import type { Visibility } from '../../bindings/Visibility';
import type { DEPENDABOT_FILTERS, ORDERS, SEVERITY_FILTERS } from './filters';
import type { Quick } from './verdict';

export interface Filters {
  quick: Quick;
  search: string;
  label: Label | '';
  severity: (typeof SEVERITY_FILTERS)[number];
  dependabot: (typeof DEPENDABOT_FILTERS)[number];
  visibility: Visibility | '';
  order: (typeof ORDERS)[number];
}

export const NO_FILTERS: Filters = {
  quick: 'all',
  search: '',
  label: '',
  severity: 'any',
  dependabot: 'any',
  visibility: '',
  order: 'attention',
};
