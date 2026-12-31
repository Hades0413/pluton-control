import { describe, expect, it } from 'vitest';
import type { LocalCommit } from '../../../bindings/LocalCommit';
import { firstParentRun } from './range';

const commit = (sha: string, ...parents: string[]): LocalCommit => ({
  sha,
  parents,
  message: sha,
  author: 'Ada Ejemplo',
  date: 0,
  branches: [],
  remoteBranches: [],
  tags: [],
});
const [a, b, c, d] = [commit('a', 'b'), commit('b', 'c', 'x'), commit('c', 'd'), commit('d')];

describe('firstParentRun', () => {
  it('compares the parent of the oldest with the newest, in any order', () => {
    expect(firstParentRun([b, a])).toEqual({ from: 'c', to: 'a' });
    expect(firstParentRun([a, b, c])).toEqual({ from: 'd', to: 'a' });
  });

  it('rejects gaps, side branches and the first commit', () => {
    expect(firstParentRun([a, c])).toBe('gap');
    expect(firstParentRun([b, commit('x', 'c')])).toBe('gap');
    expect(firstParentRun([c, d])).toBe('root');
  });
});
