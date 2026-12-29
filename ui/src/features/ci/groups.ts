/** Las ejecuciones ordenadas para entenderlas: en marcha, fallos propios, intentos de Dependabot y lo que va bien. */
import type { CiRun } from '../../bindings/CiRun';
import type { RunStatus } from '../../bindings/RunStatus';
import { isDependabot } from './jargon';
import { runTone } from './status';

/** En cola o esperando más de esto: ya no es «enseguida». */
export const STUCK_SECS = 15 * 60;

const PENDING_ORDER: Record<RunStatus['state'], number> = {
  inProgress: 0,
  waiting: 1,
  queued: 2,
  completed: 3,
};

export interface RepoRuns {
  repo: CiRun['repo'];
  runs: CiRun[];
}

export interface GroupedRuns {
  pending: CiRun[];
  failing: RepoRuns[];
  dependabot: RepoRuns[];
  /** Terminadas sin fallo: correctas, canceladas, omitidas… */
  rest: RepoRuns[];
}

const newest = (a: CiRun, b: CiRun) => (b.run.startedAt ?? 0) - (a.run.startedAt ?? 0);

/** Por repositorio, con el que más acumula delante y dentro lo más reciente. */
function byRepo(runs: readonly CiRun[]): RepoRuns[] {
  const groups = new Map<string, RepoRuns>();
  for (const item of [...runs].sort(newest)) {
    const group = groups.get(item.repo.id) ?? { repo: item.repo, runs: [] };
    group.runs.push(item);
    groups.set(item.repo.id, group);
  }
  return [...groups.values()].sort((a, b) => b.runs.length - a.runs.length);
}

export function groupRuns(runs: readonly CiRun[]): GroupedRuns {
  const pending = runs
    .filter(({ run }) => run.status.state !== 'completed')
    .sort(
      (a, b) =>
        PENDING_ORDER[a.run.status.state] - PENDING_ORDER[b.run.status.state] || newest(a, b),
    );
  const finished = runs.filter(({ run }) => run.status.state === 'completed');
  const failed = finished.filter(({ run }) => runTone(run.status) === 'danger');
  return {
    pending,
    failing: byRepo(failed.filter(({ run }) => !isDependabot(run))),
    dependabot: byRepo(failed.filter(({ run }) => isDependabot(run))),
    rest: byRepo(finished.filter(({ run }) => runTone(run.status) !== 'danger')),
  };
}

export const countRuns = (groups: readonly RepoRuns[]) =>
  groups.reduce((sum, { runs }) => sum + runs.length, 0);
