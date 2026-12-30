import { describe, expect, it } from 'vitest';
import { placeJobs } from './flow';

const job = (id: string, ...needs: string[]) => ({ id, needs });
const places = (jobs: ReturnType<typeof job>[]) =>
  Object.fromEntries(placeJobs(jobs).map(({ job: each, column, row }) => [each.id, [column, row]]));

describe('placeJobs', () => {
  it('puts each job to the right of everything it needs', () => {
    expect(
      places([job('build'), job('lint'), job('test', 'build'), job('ship', 'test', 'lint')]),
    ).toEqual({ build: [0, 0], lint: [0, 1], test: [1, 0], ship: [2, 0] });
  });

  it('does not depend on the order and ignores unknown jobs and cycles', () => {
    expect(places([job('b', 'a'), job('a', 'gone')])).toEqual({ b: [1, 0], a: [0, 0] });
    expect(() => placeJobs([job('a', 'b'), job('b', 'a')])).not.toThrow();
  });
});
