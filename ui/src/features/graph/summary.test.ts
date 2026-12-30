import { describe, expect, it } from 'vitest';
import { sampleBranchGraph } from '../../transport/insight-samples';
import { failureStarts, mergedBranch } from './summary';

const sample = () => sampleBranchGraph({ id: '1', owner: 'example-user', name: 'alpha' });

describe('failureStarts', () => {
  it('names where a broken branch started failing, only when it is certain', () => {
    const graph = sample();
    // La «e» falla, la «d» también y la «2», su padre, pasaba.
    graph.commits.find((commit) => commit.sha.startsWith('e'))!.ci = {
      status: 'failing',
      runId: '3',
    };

    expect(failureStarts(graph).map(({ commit, branch }) => [commit.message, branch])).toEqual([
      ['Change the parser', 'fix/parser'],
    ]);

    // Con un cambio sin comprobar en medio no se puede saber.
    graph.commits.find((commit) => commit.sha.startsWith('d'))!.ci = null;
    expect(failureStarts(graph)).toEqual([]);
  });
});

describe('mergedBranch', () => {
  it('reads the branch from the usual merge messages', () => {
    expect(mergedBranch('Merge pull request #3 from example-user/feature/x')).toBe('feature/x');
    expect(mergedBranch("Merge branch 'release' into main")).toBe('release');
    expect(mergedBranch('Fix the merge')).toBeNull();
  });
});
