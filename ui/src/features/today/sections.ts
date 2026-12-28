/**
 * La bandeja partida para verla: el núcleo da la lista ya ordenada y cuántos hay de cada prioridad, así que aquí solo
 * se corta y se junta lo del mismo repositorio. Ninguna regla de prioridad se decide en la interfaz.
 */
import { useTranslation } from 'react-i18next';
import { workflowName } from '../../format/format';
import type { InboxItem } from '../../bindings/InboxItem';
import type { Priority } from '../../bindings/Priority';
import type { PriorityCount } from '../../bindings/PriorityCount';
import type { Tone } from '../../components/Icon';

export const PRIORITY_TONES: Record<Priority, Tone> = {
  leakedSecret: 'danger',
  criticalAlert: 'danger',
  brokenDefaultBranch: 'danger',
  failedDeployment: 'danger',
  highAlert: 'warning',
  greenPullRequest: 'ok',
  token: 'warning',
};

export interface Group {
  key: string;
  name: string;
  items: InboxItem[];
  /** Desde cuándo espera lo más viejo, si se sabe. */
  oldest: number | null;
}

export interface Section {
  priority: Priority;
  count: number;
  groups: Group[];
}

export function itemKey(item: InboxItem): string {
  switch (item.kind) {
    case 'leakedSecret':
    case 'dependencyAlert':
    case 'greenPullRequest':
      return `${item.kind} ${item.repo.id} ${item.number}`;
    case 'brokenDefaultBranch':
      return `${item.kind} ${item.runId}`;
    case 'failedDeployment':
      return `${item.kind} ${item.deploymentId}`;
    case 'token':
      return `${item.kind} ${item.accountId}`;
  }
}

export const itemOwner = (item: InboxItem): string =>
  item.kind === 'token' ? item.owner : item.repo.owner;

/** La frase que describe un elemento. */
export function useItemText(item: InboxItem): string {
  const { t } = useTranslation();
  switch (item.kind) {
    case 'leakedSecret':
      return item.secretType;
    case 'dependencyAlert':
      return item.summary;
    case 'brokenDefaultBranch':
      return t('today.broken', { workflow: workflowName(item.workflow), branch: item.branch });
    case 'failedDeployment':
      return t('today.deployment', { environment: item.environment });
    case 'greenPullRequest':
      return `#${item.number} ${item.title}`;
    case 'token':
      return t(`token.${item.issue.kind}`);
  }
}

/** La bandeja sin lo de los propietarios que no se enseñan, con cada prioridad recontada sobre su tramo. */
export function scopeItems(
  items: readonly InboxItem[],
  priorities: readonly PriorityCount[],
  shows: (owner: string) => boolean,
): { items: InboxItem[]; priorities: PriorityCount[] } {
  let start = 0;
  const kept: InboxItem[] = [];
  const counted = priorities.map(({ priority, count }) => {
    const slice = items.slice(start, start + count).filter((item) => shows(itemOwner(item)));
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

function group(items: readonly InboxItem[]): Group[] {
  const groups = new Map<string, Group>();
  for (const item of items) {
    const key = item.kind === 'token' ? `account ${item.accountId}` : item.repo.id;
    const name = item.kind === 'token' ? item.owner : `${item.repo.owner}/${item.repo.name}`;
    const found = groups.get(key) ?? { key, name, items: [], oldest: null };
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
): Section[] {
  let start = 0;
  return priorities.flatMap(({ priority, count }) => {
    const slice = items.slice(start, start + count);
    start += count;
    return count > 0 ? [{ priority, count, groups: group(slice) }] : [];
  });
}

export const sectionId = (priority: Priority) => `priority-${priority}`;
