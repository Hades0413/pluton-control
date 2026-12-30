/** Recuentos del auditor sobre lo que se está viendo. Ninguna regla se juzga aquí: eso lo hace el núcleo. */
import type { AuditRule } from '../../bindings/AuditRule';
import type { Check } from '../../bindings/Check';
import type { RepoAudit } from '../../bindings/RepoAudit';
import type { RuleSummary } from '../../bindings/RuleSummary';

/** Lo que falta en más repositorios, primero las importantes. Lo que no se sabe no cuenta ni como falta ni como bien. */
export function missingRules(
  rules: readonly RuleSummary[],
  repos: readonly RepoAudit[],
): RuleSummary[] {
  return rules
    .map((summary) => {
      const found = repos.flatMap(({ checks }) =>
        checks.filter((check) => check.rule === summary.rule),
      );
      const count = (state: Check['outcome']['state']) =>
        found.filter((check) => check.outcome.state === state).length;
      return {
        ...summary,
        failing: count('fail'),
        passing: count('pass'),
        unknown: count('unknown'),
        notApplicable: count('notApplicable'),
      };
    })
    .filter((summary) => summary.failing > 0)
    .sort(
      (a, b) =>
        Number(a.level === 'recommended') - Number(b.level === 'recommended') ||
        b.failing - a.failing,
    );
}

export const failingRepos = (rule: AuditRule, repos: readonly RepoAudit[]) =>
  repos.filter(({ checks }) =>
    checks.some((check) => check.rule === rule && check.outcome.state === 'fail'),
  );

export type RepoState =
  | { kind: 'unread' }
  | { kind: 'skipped'; reason: 'archived' | 'fork' }
  | { kind: 'failing'; important: number; recommended: number; unknown: number }
  | { kind: 'fine'; unknown: number };

export function repoState({ checks, checkedAt }: RepoAudit): RepoState {
  for (const { outcome } of checks) {
    if (
      outcome.state === 'notApplicable' &&
      (outcome.reason === 'archived' || outcome.reason === 'fork')
    ) {
      return { kind: 'skipped', reason: outcome.reason };
    }
  }
  if (checkedAt === null) {
    return { kind: 'unread' };
  }
  const failing = (level: Check['level']) =>
    checks.filter((check) => check.level === level && check.outcome.state === 'fail').length;
  const unknown = checks.filter((check) => check.outcome.state === 'unknown').length;
  const important = failing('important');
  const recommended = failing('recommended');
  return important + recommended > 0
    ? { kind: 'failing', important, recommended, unknown }
    : { kind: 'fine', unknown };
}

/** Dónde se cambia en GitHub lo que no es un archivo. */
export const SETTINGS_PAGE: Partial<Record<AuditRule, string>> = {
  secretScanning: 'settings/security_analysis',
  dependabotAlerts: 'settings/security_analysis',
  branchProtection: 'settings/rules',
};

/** Reglas cuyo arreglo tiene un texto que copiar. `dependabotConfig` lo trae el núcleo. */
export const SNIPPETS = ['workflowPermissions', 'securityPolicy', 'jobTimeouts'] as const;
export type Snippet = (typeof SNIPPETS)[number];
export const snippetOf = (rule: AuditRule): Snippet | undefined =>
  SNIPPETS.find((each) => each === rule);
