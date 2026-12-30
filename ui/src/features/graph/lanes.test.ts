import { describe, expect, it } from 'vitest';
import { assignLanes, type LaneBranch } from './lanes';

/** «d:c,b» es el commit `d` con padres `c` y `b`, del más nuevo al más antiguo. */
const commits = (...each: string[]) =>
  each.map((text) => {
    const [sha = '', parents = ''] = text.split(':');
    return { sha, parents: parents ? parents.split(',') : [] };
  });

const branch = (name: string, sha: string, isDefault = false): LaneBranch => ({
  name,
  sha,
  isDefault,
});

const lanes = (result: ReturnType<typeof assignLanes>) =>
  Object.fromEntries(result.rows.map((row) => [row.sha, row.lane]));

describe('assignLanes', () => {
  it('keeps the default branch on the first lane and each branch on its own', () => {
    const found = assignLanes(commits('f2:f1', 'm3:m2', 'f1:m1', 'm2:m1', 'm1'), [
      branch('feature/x', 'f2'),
      branch('main', 'm3', true),
    ]);

    expect(lanes(found)).toEqual({ f2: 1, m3: 0, f1: 1, m2: 0, m1: 0 });
    expect(found.width).toBe(2);
    expect(found.rows.map((row) => row.branch)).toEqual([
      'feature/x',
      'main',
      'feature/x',
      'main',
      'main',
    ]);
    // Las dos líneas se juntan al llegar al padre común.
    expect(found.rows[4]!.into).toEqual([{ lane: 0 }, { lane: 1 }]);
    expect(found.rows[1]!.through).toEqual([1]);
  });

  it('draws a merge as a line to the other parent', () => {
    const found = assignLanes(commits('m3:m2,f1', 'f1:m1', 'm2:m1', 'm1'), [
      branch('main', 'm3', true),
    ]);

    expect(found.rows[0]!.out).toEqual([{ lane: 0 }, { lane: 1 }]);
    expect(lanes(found)).toEqual({ m3: 0, f1: 1, m2: 0, m1: 0 });
  });

  it('handles more than two parents', () => {
    const found = assignLanes(commits('o:a,b,c', 'a:r', 'b:r', 'c:r', 'r'), [
      branch('main', 'o', true),
    ]);

    expect(found.rows[0]!.out.map((line) => line.lane)).toEqual([0, 1, 2]);
    expect(found.width).toBe(3);
    expect(found.rows[4]!.into).toHaveLength(3);
  });

  it('reuses a lane once its branch has joined', () => {
    const found = assignLanes(commits('m4:m3,b1', 'b1:m2', 'm3:m2', 'm2:m1,a1', 'a1:m1', 'm1'), [
      branch('main', 'm4', true),
    ]);

    expect(lanes(found)).toMatchObject({ b1: 1, a1: 1 });
    expect(found.width).toBe(2);
  });

  it('does not connect unrelated histories', () => {
    const found = assignLanes(commits('m2:m1', 'm1', 'p2:p1', 'p1'), [
      branch('main', 'm2', true),
      branch('pages', 'p2'),
    ]);

    expect(lanes(found)).toEqual({ m2: 0, m1: 0, p2: 1, p1: 1 });
    expect(found.rows[1]!.out).toEqual([]);
    expect(found.rows[2]!.into).toEqual([]);
    expect(found.rows[2]!.through).toEqual([]);
  });

  it('fades the line to a parent that was not read and frees its lane', () => {
    const found = assignLanes(commits('m2:gone,other', 'x:older'), [
      branch('main', 'm2', true),
      branch('x', 'x'),
    ]);

    expect(found.rows[0]!.out).toEqual([
      { lane: 0, faded: true },
      { lane: 1, faded: true },
    ]);
    expect(found.rows[1]).toMatchObject({ lane: 1, through: [] });
  });

  it('works without a default branch and with no commits', () => {
    expect(assignLanes(commits('b:a', 'a'), []).rows.map((row) => row.lane)).toEqual([0, 0]);
    expect(assignLanes([], [])).toEqual({ rows: [], width: 0 });
  });

  it('stays linear for the longest graph delivered', () => {
    const many = Array.from({ length: 300 }, (_, i) => `c${i}:c${i + 1}`);
    const found = assignLanes(commits(...many), [branch('main', 'c0', true)]);

    expect(found.width).toBe(1);
    expect(found.rows).toHaveLength(300);
  });
});
