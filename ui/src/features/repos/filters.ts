/** Filtrar y ordenar la lista de repositorios. Solo presentación: los datos y sus estados vienen del núcleo. */
import type { Label } from '../../bindings/Label';
import type { RepoReport } from '../../bindings/RepoReport';
import type { Visibility } from '../../bindings/Visibility';
import type { FactoryView } from '../views/SavedViews';
import type { FilterRules } from '../views/views';
import { matchesQuick, QUICK_FILTERS, type Quick } from './verdict';

export const SEVERITY_FILTERS = ['any', 'critical', 'high', 'medium', 'low', 'secrets'] as const;
export const DEPENDABOT_FILTERS = [
  'any',
  'known',
  'unavailable',
  'noPermission',
  'notSynced',
] as const;
export const ORDERS = ['attention', 'name', 'activity'] as const;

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

export const REPO_RULES: FilterRules<Filters> = {
  quick: QUICK_FILTERS,
  search: null,
  label: ['', 'work', 'client'],
  severity: SEVERITY_FILTERS,
  dependabot: DEPENDABOT_FILTERS,
  visibility: ['', 'public', 'private', 'internal'],
  order: ORDERS,
};

export const REPO_VIEWS: FactoryView[] = [
  { id: 'critical', filters: { quick: 'critical' } },
  { id: 'clients', filters: { label: 'client' } },
  { id: 'unwatched', filters: { quick: 'unwatched' } },
];

/** El orden no esconde nada: no cuenta como filtro. */
export function isFiltered(filters: Filters): boolean {
  return (Object.keys(NO_FILTERS) as (keyof Filters)[]).some(
    (key) => key !== 'order' && filters[key] !== NO_FILTERS[key],
  );
}

/** «Altas» incluye las críticas: se busca lo de esa gravedad o peor. */
function hasSeverity({ health }: RepoReport, severity: Filters['severity']): boolean {
  if (severity === 'any') {
    return true;
  }
  if (severity === 'secrets') {
    return health.secrets.state === 'known' && health.secrets.value > 0;
  }
  if (health.dependabot.state !== 'known') {
    return false;
  }
  const { critical, high, medium, low } = health.dependabot.value;
  const upTo = { critical, high: critical + high, medium: critical + high + medium };
  return (severity === 'low' ? critical + high + medium + low : upTo[severity]) > 0;
}

export const fold = (text: string) => text.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase();

const fullName = ({ repo }: RepoReport) => `${repo.owner}/${repo.name}`;

const known = <T>(value: { state: string; value?: T }, otherwise: T): T => value.value ?? otherwise;

/** Lo más urgente primero, en el mismo orden que «Hoy»: secretos, críticas, CI rota, altas y el resto. */
function urgency({ health }: RepoReport): number[] {
  const alerts = known(health.dependabot, { critical: 0, high: 0, medium: 0, low: 0 });
  return [
    known(health.secrets, 0),
    alerts.critical,
    health.defaultBranchCi.state === 'known' && health.defaultBranchCi.value === 'broken' ? 1 : 0,
    alerts.high,
    alerts.medium,
    alerts.low,
  ];
}

const byName = (a: RepoReport, b: RepoReport) => fullName(a).localeCompare(fullName(b));

const COMPARE: Record<Filters['order'], (a: RepoReport, b: RepoReport) => number> = {
  name: byName,
  activity: (a, b) => (b.repo.lastActivity ?? 0) - (a.repo.lastActivity ?? 0) || byName(a, b),
  attention: (a, b) => {
    const other = urgency(b);
    const found = urgency(a).findIndex((value, index) => value !== other[index]);
    return found < 0 ? byName(a, b) : (other[found] ?? 0) - (urgency(a)[found] ?? 0);
  },
};

export function filterRepos(repos: readonly RepoReport[], filters: Filters): RepoReport[] {
  const search = fold(filters.search.trim());
  return repos
    .filter(
      (report) =>
        matchesQuick(report, filters.quick) &&
        (!search || fold(fullName(report)).includes(search)) &&
        (!filters.label || report.repo.labels.includes(filters.label)) &&
        (!filters.visibility || report.repo.visibility === filters.visibility) &&
        (filters.dependabot === 'any' || report.health.dependabot.state === filters.dependabot) &&
        hasSeverity(report, filters.severity),
    )
    .sort(COMPARE[filters.order]);
}
