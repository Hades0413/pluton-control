import { describe, expect, it } from 'vitest';
import type { InboxItem } from '../../bindings/InboxItem';
import type { RepoReport } from '../../bindings/RepoReport';
import { synthetic, REAL_SIZE } from '../../test/synthetic';
import { ACTION_ORDER, recommend } from './recommend';

const data = synthetic({ ...REAL_SIZE, now: 1_800_000_000 }).today;
const items: InboxItem[] = data.items;
const repos: RepoReport[] = synthetic({ ...REAL_SIZE, now: 1_800_000_000 }).repos.repos;
const of = (kind: InboxItem['kind']) => items.filter((item) => item.kind === kind);

const unwatched = (name: string, archived = false): RepoReport => {
  const [first] = repos;
  return {
    ...first!,
    repo: { ...first!.repo, id: name, name, archived },
    health: { ...first!.health, dependabot: { state: 'unavailable' } },
  };
};

describe('what to do first', () => {
  it('follows the fixed order, whatever order the items arrive in', () => {
    const kinds = recommend([...items].reverse(), [unwatched('a')]).map((each) => each.kind);

    expect(kinds).toEqual(ACTION_ORDER.filter((kind) => kinds.includes(kind)));
    expect(kinds.slice(0, 3)).toEqual(['secrets', 'critical', 'brokenCi']);
  });

  it('puts a rejected token before everything, and an expiring one behind', () => {
    const token = of('token')[0] as Extract<InboxItem, { kind: 'token' }>;
    const rejected: InboxItem = { ...token, issue: { kind: 'rejected' } };
    const expiring: InboxItem = {
      ...token,
      issue: { kind: 'expiring', expiresAt: 1_800_100_000 },
    };

    expect(recommend([...of('leakedSecret'), rejected], [])[0]?.kind).toBe('tokenRejected');
    expect(recommend([expiring, ...of('leakedSecret')], []).map((each) => each.kind)).toEqual([
      'secrets',
      'token',
    ]);
  });

  it('groups by action and counts where, with the busiest repository first', () => {
    const [secrets] = recommend(items, []);

    expect(secrets!.count).toBe(of('leakedSecret').length);
    expect(secrets!.repos.reduce((sum, repo) => sum + repo.count, 0)).toBe(secrets!.count);
    expect(secrets!.repos.map((repo) => repo.count)).toEqual(
      secrets!.repos.map((repo) => repo.count).sort((a, b) => b - a),
    );
    expect(secrets!.first).toBe(of('leakedSecret')[0]);
  });

  it('asks to turn Dependabot on only where it is off and the repository is not archived', () => {
    const found = recommend([], [unwatched('a'), unwatched('old', true), repos[0]!]);

    expect(found).toHaveLength(1);
    expect(found[0]).toMatchObject({ kind: 'dependabot', count: 1, first: null });
    expect(found[0]!.repos.map((repo) => repo.name)).toEqual(['a']);
  });

  it('asks to check, not to revoke, when every key only identifies an app', () => {
    const appKeys = of('leakedSecret').map((item) => ({
      ...(item as Extract<InboxItem, { kind: 'leakedSecret' }>),
      secretType: 'Google API Key',
      path: 'app/google-services.json',
    }));

    expect(recommend(appKeys, [])[0]?.appKeys).toBe(true);
    // Con una sola de otra clase, vale el consejo general.
    expect(recommend([...appKeys, ...of('leakedSecret')], [])[0]?.appKeys).toBeUndefined();
  });

  it('recommends nothing when there is nothing', () => {
    expect(recommend([], [])).toEqual([]);
  });
});
