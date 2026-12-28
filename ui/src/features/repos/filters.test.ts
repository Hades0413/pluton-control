import { describe, expect, it } from 'vitest';
import type { RepoReport } from '../../bindings/RepoReport';
import { synthetic, REAL_SIZE } from '../../test/synthetic';
import { filterRepos, isFiltered, NO_FILTERS, type Filters } from './filters';

const { repos } = synthetic({ ...REAL_SIZE, now: 1_800_000_000 }).repos;
const run = (filters: Partial<Filters>) => filterRepos(repos, { ...NO_FILTERS, ...filters });
const names = (found: RepoReport[]) => found.map(({ repo }) => `${repo.owner}/${repo.name}`);

describe('repository filters', () => {
  it('puts the most urgent first: secrets, critical, broken CI, then high', () => {
    const [first] = run({});

    expect(first!.health.secrets).toEqual({ state: 'known', value: 3 });
    const critical = run({ severity: 'critical' });
    expect(critical.length).toBeGreaterThan(0);
    for (const { health } of critical) {
      expect(health.dependabot.state === 'known' && health.dependabot.value.critical > 0).toBe(
        true,
      );
    }
  });

  it('includes the worse severities', () => {
    expect(run({ severity: 'high' }).length).toBeGreaterThanOrEqual(
      run({ severity: 'critical' }).length,
    );
    expect(run({ severity: 'secrets' })).toHaveLength(2);
  });

  it('combines owner, label, visibility and the search without accents', () => {
    const found = run({ owner: 'example-org', label: 'work', visibility: 'public' });

    expect(found.length).toBeGreaterThan(0);
    expect(
      found.every(({ repo }) => repo.owner === 'example-org' && repo.visibility === 'public'),
    ).toBe(true);
    expect(names(run({ search: 'ÁTLAS-api' })).every((name) => name.includes('atlas-api'))).toBe(
      true,
    );
    expect(run({ search: 'nothing-like-this' })).toEqual([]);
  });

  it('keeps apart the repositories without Dependabot', () => {
    expect(run({ dependabot: 'known' })).toHaveLength(41);
    expect(run({ dependabot: 'unavailable' })).toHaveLength(72);
  });

  it('sorts by name and by activity', () => {
    const byName = names(run({ order: 'name' }));
    expect(byName).toEqual([...byName].sort((a, b) => a.localeCompare(b)));
    const activity = run({ order: 'activity' }).map(({ repo }) => repo.lastActivity ?? 0);
    expect(activity).toEqual([...activity].sort((a, b) => b - a));
  });

  it('does not count the order as a filter', () => {
    expect(isFiltered({ ...NO_FILTERS, order: 'name' })).toBe(false);
    expect(isFiltered({ ...NO_FILTERS, search: 'a' })).toBe(true);
  });
});
