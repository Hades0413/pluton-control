import { describe, expect, it } from 'vitest';
import type { RepoHealth } from '../../bindings/RepoHealth';
import type { RepoReport } from '../../bindings/RepoReport';
import { REAL_SIZE, synthetic } from '../../test/synthetic';
import { matchesQuick, repoVerdict } from './verdict';

const [base] = synthetic({ ...REAL_SIZE, now: 1_800_000_000 }).repos.repos;

const counts = (critical = 0, high = 0, medium = 0, low = 0) => ({
  state: 'known' as const,
  value: { critical, high, medium, low },
});

function report(health: Partial<RepoHealth> = {}, archived = false): RepoReport {
  return {
    ...base!,
    repo: { ...base!.repo, archived },
    health: {
      ...base!.health,
      dependabot: counts(),
      secrets: { state: 'known', value: 0 },
      defaultBranchCi: { state: 'known', value: 'passing' },
      ...health,
    },
  };
}

describe('the verdict of a repository', () => {
  it('has no reasons when everything is known and clean', () => {
    expect(repoVerdict(report())).toEqual({ level: 'ok', reasons: [] });
  });

  it('takes its level from the most urgent reason and keeps the others in order', () => {
    const { level, reasons } = repoVerdict(
      report({
        dependabot: counts(4, 2, 1, 1),
        secrets: { state: 'known', value: 1 },
        defaultBranchCi: { state: 'known', value: 'broken' },
      }),
    );

    expect(level).toBe('critical');
    expect(reasons.map(({ key, count }) => [key, count])).toEqual([
      ['secrets', 1],
      ['critical', 4],
      ['broken', 0],
      ['high', 2],
      ['minor', 2],
    ]);
  });

  it('says a repository without Dependabot is unwatched, unless it is archived', () => {
    const off = { dependabot: { state: 'unavailable' as const } };

    expect(repoVerdict(report(off)).level).toBe('unwatched');
    expect(repoVerdict(report(off, true)).level).toBe('ok');
  });

  it('never takes what is not known for zero', () => {
    const { level, reasons } = repoVerdict(
      report({ dependabot: { state: 'noPermission' }, secrets: { state: 'notSynced' } }),
    );

    expect(level).toBe('unknown');
    expect(reasons.map((reason) => reason.key)).toEqual(['alertsNoPermission', 'notSynced']);
  });

  it('lets a repository fall in several quick filters', () => {
    const both = report({
      dependabot: counts(1, 3),
      defaultBranchCi: { state: 'known', value: 'broken' },
    });

    expect(
      (['all', 'critical', 'broken', 'high', 'unwatched', 'ok'] as const).filter((quick) =>
        matchesQuick(both, quick),
      ),
    ).toEqual(['all', 'critical', 'broken', 'high']);
    expect(matchesQuick(report({ dependabot: counts(0, 0, 2) }), 'ok')).toBe(true);
  });
});
