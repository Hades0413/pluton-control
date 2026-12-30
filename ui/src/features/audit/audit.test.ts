import { describe, expect, it } from 'vitest';
import type { Check } from '../../bindings/Check';
import type { RepoAudit } from '../../bindings/RepoAudit';
import type { RuleSummary } from '../../bindings/RuleSummary';
import { failingRepos, missingRules, repoState } from './audit';

const check = (
  rule: Check['rule'],
  outcome: Check['outcome'],
  level: Check['level'] = 'important',
): Check => ({ rule, level, outcome, detail: [] });

const repo = (id: string, checks: Check[], checkedAt: number | null = 1): RepoAudit => ({
  repo: { id, owner: 'example-user', name: `project-${id}` },
  visibility: 'private',
  url: `https://github.com/example-user/project-${id}`,
  checkedAt,
  checks,
  dependabotYml: null,
});

const summary = (rule: Check['rule'], level: Check['level']): RuleSummary => ({
  rule,
  level,
  failing: 99,
  passing: 99,
  unknown: 99,
  notApplicable: 99,
});

const fail = { state: 'fail' } as const;
const pass = { state: 'pass' } as const;
const unknown = { state: 'unknown', reason: 'noPermission' } as const;

describe('audit', () => {
  const repos = [
    repo('1', [
      check('readme', fail, 'recommended'),
      check('ciPresent', fail),
      check('lockfile', pass),
    ]),
    repo('2', [check('readme', fail, 'recommended'), check('ciPresent', unknown)]),
  ];

  it('counts only what is shown, important first, and never counts the unknown as missing', () => {
    const rules = [
      summary('readme', 'recommended'),
      summary('ciPresent', 'important'),
      summary('lockfile', 'important'),
    ];

    expect(missingRules(rules, repos)).toEqual([
      {
        ...summary('ciPresent', 'important'),
        failing: 1,
        passing: 0,
        unknown: 1,
        notApplicable: 0,
      },
      {
        ...summary('readme', 'recommended'),
        failing: 2,
        passing: 0,
        unknown: 0,
        notApplicable: 0,
      },
    ]);
    expect(failingRepos('ciPresent', repos).map((each) => each.repo.id)).toEqual(['1']);
  });

  it('says what state a repository is in', () => {
    expect(repoState(repos[0]!)).toEqual({
      kind: 'failing',
      important: 1,
      recommended: 1,
      unknown: 0,
    });
    expect(repoState(repo('3', [check('ciPresent', unknown)]))).toEqual({
      kind: 'fine',
      unknown: 1,
    });
    expect(repoState(repo('4', [], null))).toEqual({ kind: 'unread' });
    const archived = { state: 'notApplicable', reason: 'archived' } as const;
    expect(repoState(repo('5', [check('readme', archived)], null))).toEqual({
      kind: 'skipped',
      reason: 'archived',
    });
  });
});
