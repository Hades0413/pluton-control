/**
 * La bandeja partida para verla: el núcleo da la lista ya ordenada y cuántos hay de cada prioridad, así que aquí solo
 * se corta y se junta lo del mismo repositorio. Ninguna regla de prioridad se decide en la interfaz.
 */
import type { TFunction } from 'i18next';
import { useTranslation } from 'react-i18next';
import { useSessionState } from '../../app/session';
import { dueKey } from '../calendar/dates';
import { describeRun } from '../ci/jargon';
import type { InboxItem } from '../../bindings/InboxItem';
import type { Priority } from '../../bindings/Priority';
import type { PriorityCount } from '../../bindings/PriorityCount';
import type { GlyphName, Tone } from '../../components/Icon';

export const PRIORITY_TONES: Record<Priority, Tone> = {
  leakedSecret: 'danger',
  criticalAlert: 'danger',
  brokenDefaultBranch: 'danger',
  failedDeployment: 'danger',
  highAlert: 'warning',
  greenPullRequest: 'ok',
  token: 'warning',
};

export const PRIORITY_GLYPHS: Record<Priority, GlyphName> = {
  leakedSecret: 'key',
  criticalAlert: 'critical',
  brokenDefaultBranch: 'ci',
  failedDeployment: 'rocket',
  highAlert: 'warning',
  greenPullRequest: 'ok',
  token: 'token',
};

export type Grouping = 'package' | 'repo';

/** Solo las alertas se pueden agrupar por librería; se recuerda lo que dura la ventana. */
export const useGrouping = (priority: 'highAlert' | 'criticalAlert') =>
  useSessionState<Grouping>(
    `today.group.${priority}`,
    priority === 'highAlert' ? 'package' : 'repo',
  );

export interface Group {
  key: string;
  name: string;
  /** `null` en los avisos de token, que no son de un repositorio, y en los grupos por librería. */
  repo: { owner: string; name: string } | null;
  /** Agrupado por librería: `name` es la suya. */
  byPackage: boolean;
  items: InboxItem[];
  /** Desde cuándo espera lo más viejo, si se sabe. */
  oldest: number | null;
}

export interface Section {
  priority: Priority;
  count: number;
  groups: Group[];
}

/** La clave que da el núcleo: la misma con la que se pospone. */
export const itemKey = (item: InboxItem): string => item.key;

/** `''` en lo apuntado en el calendario, que no es de ningún propietario. */
export function itemOwner(item: InboxItem): string {
  if (item.kind === 'expiration') {
    return '';
  }
  return item.kind === 'token' ? item.owner : item.repo.owner;
}

/** El repositorio, o `null` en lo que no es de ninguno. */
export const itemRepo = (item: InboxItem) => ('repo' in item ? item.repo : null);

/** De qué es: su repositorio, su cuenta o el nombre apuntado. */
export function itemPlace(item: InboxItem): string {
  if (item.kind === 'expiration') {
    return item.name;
  }
  return item.kind === 'token' ? item.owner : `${item.repo.owner}/${item.repo.name}`;
}

/** La frase que describe un elemento. */
export function useItemText(item: InboxItem): string {
  const { t } = useTranslation();
  return itemText(item, t);
}

export function itemText(item: InboxItem, t: TFunction): string {
  switch (item.kind) {
    case 'leakedSecret':
      return item.secretType;
    case 'dependencyAlert':
      // El paquete se dice cuando el resumen no lo nombra ya.
      return item.summary.includes(item.package)
        ? item.summary
        : `${item.package}: ${item.summary}`;
    case 'brokenDefaultBranch':
      return t('today.broken', { workflow: describeRun(item.workflow, t), branch: item.branch });
    case 'failedDeployment':
      return t('today.deployment', { environment: item.environment });
    case 'greenPullRequest':
      return `#${item.number} ${item.title}`;
    case 'token':
      return t(`token.${item.issue.kind}`);
    case 'expiration': {
      const { key, count } = dueKey(item.daysLeft);
      return t(key, { count });
    }
  }
}

/** La bandeja sin lo de los propietarios que no se enseñan, con cada prioridad recontada sobre su tramo. */
export function scopeItems(
  items: readonly InboxItem[],
  priorities: readonly PriorityCount[],
  shows: (owner: string) => boolean,
): { items: InboxItem[]; priorities: PriorityCount[] } {
  return keepItems(items, priorities, (item) => shows(itemOwner(item)));
}

export function keepItems(
  items: readonly InboxItem[],
  priorities: readonly PriorityCount[],
  keeps: (item: InboxItem) => boolean,
): { items: InboxItem[]; priorities: PriorityCount[] } {
  let start = 0;
  const kept: InboxItem[] = [];
  const counted = priorities.map(({ priority, count }) => {
    const slice = items.slice(start, start + count).filter(keeps);
    start += count;
    kept.push(...slice);
    return { priority, count: slice.length };
  });
  return { items: kept, priorities: counted };
}

/** Desde cuándo espera, si se sabe. El último fallo de una CI no dice desde cuándo está rota. */
function sinceWhen(item: InboxItem): number | null {
  if (item.kind === 'brokenDefaultBranch') {
    return item.brokenSince;
  }
  return 'createdAt' in item ? item.createdAt : null;
}

function group(items: readonly InboxItem[], by: Grouping): Group[] {
  const groups = new Map<string, Group>();
  for (const item of items) {
    // Sin nombre de librería, por repositorio.
    const library =
      by === 'package' && item.kind === 'dependencyAlert' && item.package ? item.package : null;
    const repo = library === null ? itemRepo(item) : null;
    let key = repo?.id ?? item.key;
    if (library !== null) {
      key = `package ${library}`;
    } else if (item.kind === 'token') {
      key = `account ${item.accountId}`;
    }
    const name = library ?? itemPlace(item);
    const found = groups.get(key) ?? {
      key,
      name,
      repo,
      byPackage: library !== null,
      items: [],
      oldest: null,
    };
    found.items.push(item);
    const since = sinceWhen(item);
    if (since !== null) {
      found.oldest = Math.min(found.oldest ?? since, since);
    }
    groups.set(key, found);
  }
  return [...groups.values()];
}

export function sections(
  items: readonly InboxItem[],
  priorities: readonly PriorityCount[],
  groupings: Partial<Record<Priority, Grouping>> = {},
): Section[] {
  let start = 0;
  return priorities.flatMap(({ priority, count }) => {
    const slice = items.slice(start, start + count);
    start += count;
    return count > 0
      ? [{ priority, count, groups: group(slice, groupings[priority] ?? 'repo') }]
      : [];
  });
}

/** En cuántos repositorios hay elementos. */
export const repoCount = (items: readonly InboxItem[]) =>
  new Set(items.flatMap((item) => itemRepo(item)?.id ?? [])).size;

export const sectionId = (priority: Priority) => `priority-${priority}`;
