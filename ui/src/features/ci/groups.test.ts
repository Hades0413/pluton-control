import { describe, expect, it } from 'vitest';
import type { CiRun } from '../../bindings/CiRun';
import type { RunStatus } from '../../bindings/RunStatus';
import { REAL_SIZE, synthetic } from '../../test/synthetic';
import { countRuns, groupRuns } from './groups';

const [base] = synthetic({ ...REAL_SIZE, now: 1_800_000_000 }).ci.runs;

const run = (
  id: string,
  repo: string,
  status: RunStatus,
  startedAt = 0,
  branch = 'main',
): CiRun => ({
  ...base!,
  repo: { ...base!.repo, id: repo, name: repo },
  run: { ...base!.run, id, status, startedAt, branch, workflow: 'ci', actor: 'dependabot[bot]' },
});

const failed: RunStatus = { state: 'completed', conclusion: 'failure' };
const ok: RunStatus = { state: 'completed', conclusion: 'success' };

describe('grouped runs', () => {
  it('separates what is pending, your failures, Dependabot and the rest', () => {
    const groups = groupRuns([
      run('1', 'a', failed),
      run('2', 'a', failed, 0, 'dependabot/npm/x'),
      run('3', 'a', ok),
      run('4', 'a', { state: 'queued' }),
      run('5', 'a', { state: 'inProgress' }),
    ]);

    expect(groups.pending.map((each) => each.run.id)).toEqual(['5', '4']);
    expect([groups.failing, groups.dependabot, groups.rest].map(countRuns)).toEqual([1, 1, 1]);
  });

  it('puts the repository with most runs first and the newest run first inside', () => {
    const { failing } = groupRuns([
      run('1', 'a', failed, 10),
      run('2', 'b', failed, 20),
      run('3', 'b', failed, 30),
    ]);

    expect(failing.map((group) => group.repo.name)).toEqual(['b', 'a']);
    expect(failing[0]!.runs.map((each) => each.run.id)).toEqual(['3', '2']);
  });
});
