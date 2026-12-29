/**
 * El veredicto de un repositorio y sus motivos, del más urgente al menos. Sale de lo que hay: lo que no se sabe se dice
 * y nunca cuenta como cero.
 */
import type { RepoReport } from '../../bindings/RepoReport';

export type Level = 'critical' | 'broken' | 'high' | 'unwatched' | 'unknown' | 'low' | 'ok';

export type ReasonKey =
  | 'secrets'
  | 'critical'
  | 'broken'
  | 'high'
  | 'unwatched'
  | 'alertsNoPermission'
  | 'secretsNoPermission'
  | 'ciNoPermission'
  | 'notSynced'
  | 'minor';

export interface Reason {
  key: ReasonKey;
  level: Level;
  /** 0 cuando el motivo no se cuenta. */
  count: number;
}

export interface Verdict {
  level: Level;
  /** Vacío si no hay nada que decir. */
  reasons: Reason[];
}

export function repoVerdict({ repo, health }: RepoReport): Verdict {
  const { dependabot, secrets, defaultBranchCi: ci } = health;
  const reasons: Reason[] = [];
  const add = (key: ReasonKey, level: Level, count = 0) => reasons.push({ key, level, count });
  const alerts = dependabot.state === 'known' ? dependabot.value : null;

  if (secrets.state === 'known' && secrets.value > 0) {
    add('secrets', 'critical', secrets.value);
  }
  if (alerts && alerts.critical > 0) {
    add('critical', 'critical', alerts.critical);
  }
  if (ci.state === 'known' && ci.value === 'broken') {
    add('broken', 'broken');
  }
  if (alerts && alerts.high > 0) {
    add('high', 'high', alerts.high);
  }
  // En un archivado no hay nada que activar.
  if (dependabot.state === 'unavailable' && !repo.archived) {
    add('unwatched', 'unwatched');
  }
  if (dependabot.state === 'noPermission') {
    add('alertsNoPermission', 'unknown');
  }
  if (secrets.state === 'noPermission') {
    add('secretsNoPermission', 'unknown');
  }
  if (ci.state === 'noPermission') {
    add('ciNoPermission', 'unknown');
  }
  if ([dependabot, secrets, ci].some(({ state }) => state === 'notSynced')) {
    add('notSynced', 'unknown');
  }
  if (alerts && alerts.medium + alerts.low > 0) {
    add('minor', 'low', alerts.medium + alerts.low);
  }
  return { level: reasons[0]?.level ?? 'ok', reasons };
}

export const QUICK_FILTERS = ['all', 'critical', 'broken', 'high', 'unwatched', 'ok'] as const;
export type Quick = (typeof QUICK_FILTERS)[number];

/** Un repositorio puede estar en varios: «CI rota» incluye los que además son críticos. */
export function matchesQuick(report: RepoReport, quick: Quick): boolean {
  if (quick === 'all') {
    return true;
  }
  const { level, reasons } = repoVerdict(report);
  if (quick === 'ok') {
    return level === 'ok' || level === 'low';
  }
  return quick === 'critical' ? level === 'critical' : reasons.some(({ key }) => key === quick);
}
