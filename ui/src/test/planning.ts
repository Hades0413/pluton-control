/** Datos ficticios del auditor, las caducidades y la limpieza. */
import type { AuditRule } from '../bindings/AuditRule';
import type { Check } from '../bindings/Check';
import type { RepoAudit } from '../bindings/RepoAudit';
import type { PlanningData } from '../transport/fake-planning';

const check = (
  rule: AuditRule,
  state: Check['outcome'],
  level: Check['level'] = 'important',
  detail: string[] = [],
): Check => ({ rule, level, outcome: state, detail });

const fail = { state: 'fail' } as const;
const pass = { state: 'pass' } as const;

function audit(id: string, name: string, checks: Check[]): RepoAudit {
  return {
    repo: { id, owner: 'example-user', name },
    visibility: 'private',
    url: `https://github.com/example-user/${name}`,
    checkedAt: 1_700_000_000,
    checks,
    dependabotYml:
      'version: 2\nupdates:\n  - package-ecosystem: "cargo"\n    directory: "/"\n    schedule:\n      interval: "weekly"\n',
  };
}

export function planningData(): PlanningData {
  const repos = [
    audit('901', 'example-tool', [
      check('branchProtection', fail),
      check('pinnedActions', fail, 'important', ['actions/checkout@v4']),
      check('secretScanning', { state: 'unknown', reason: 'plan' }),
      check('ciPresent', pass),
      check('dependabotConfig', fail, 'recommended', ['cargo']),
      check('license', { state: 'notApplicable', reason: 'notPublic' }, 'recommended'),
    ]),
    audit('902', 'example-site', [
      check('branchProtection', fail),
      check('ciPresent', pass),
      check('dependabotConfig', pass, 'recommended'),
    ]),
  ];
  const rules = (['branchProtection', 'pinnedActions', 'secretScanning', 'ciPresent'] as const).map(
    (rule) => ({ rule, level: 'important' as const }),
  );
  return {
    audit: {
      repos,
      rules: [...rules, { rule: 'dependabotConfig' as const, level: 'recommended' as const }].map(
        (each) => ({ ...each, failing: 0, passing: 0, unknown: 0, notApplicable: 0 }),
      ),
      pending: 0,
      checkedAt: 1_700_000_000,
      running: false,
      error: null,
    },
    calendar: {
      entries: [
        {
          id: null,
          accountId: '1',
          name: 'example-user',
          date: '2030-01-02',
          purpose: '',
          renewAt: '',
          noticeDays: 14,
          daysLeft: 6,
          status: 'soon',
        },
        {
          id: 1,
          accountId: null,
          name: 'Dominio de ejemplo',
          date: '2030-03-01',
          purpose: 'La web pública de ejemplo',
          renewAt: 'registrador.example.test',
          noticeDays: 30,
          daysLeft: 64,
          status: 'later',
        },
      ],
    },
    inventory: {
      months: 6,
      choices: [3, 6, 12, 24],
      suggested: [
        {
          repo: { id: '901', owner: 'example-user', name: 'old-demo' },
          url: 'https://github.com/example-user/old-demo',
          lastActivity: 1_600_000_000,
          reasons: [
            { kind: 'inactive', months: 14 },
            { kind: 'noPullRequests' },
            { kind: 'noCi' },
            { kind: 'openAlerts', count: 3 },
          ],
        },
      ],
      kept: [],
    },
  };
}
