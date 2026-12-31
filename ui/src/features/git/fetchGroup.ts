/** «Traer todos» de un grupo: de uno en uno, se puede cancelar y solo cuando la persona lo pide. */
import { useEffect, useRef, useState } from 'react';
import type { GitProblem } from '../../bindings/GitProblem';
import { errorCode, useTransport, type TransportErrorCode } from '../../transport/transport';
import type { Group } from './groups';
import { useStoreOutcome } from './queries';

export type FetchFailure = { name: string } & (
  { problem: GitProblem; output: string | null } | { code: TransportErrorCode }
);

export interface Fetching {
  key: string;
  total: number;
  /** Cuántos se han traído bien. */
  done: number;
  /** El que se está trayendo; `null` al terminar. */
  current: { index: number; name: string } | null;
  failures: readonly FetchFailure[];
  stopped: 'cancelled' | 'key' | null;
}

export function useFetchGroup() {
  const transport = useTransport();
  const store = useStoreOutcome();
  const [fetching, setFetching] = useState<Fetching | null>(null);
  const run = useRef<{ id: string; cancelled: boolean } | null>(null);

  const cancel = () => {
    const now = run.current;
    if (now) {
      now.cancelled = true;
      void transport.cancelGit(now.id).catch(() => undefined);
    }
  };
  // Al salir de la pantalla no sigue nada por detrás.
  useEffect(
    () => () => {
      const now = run.current;
      if (now) {
        now.cancelled = true;
        void transport.cancelGit(now.id).catch(() => undefined);
      }
    },
    [transport],
  );

  const start = async (group: Group) => {
    if (run.current) {
      return;
    }
    const targets = group.repos.filter(({ repo }) => !repo.problem);
    const now = { id: '', cancelled: false };
    run.current = now;
    const result: Fetching = {
      key: group.key,
      total: targets.length,
      done: 0,
      current: null,
      failures: [],
      stopped: null,
    };
    for (const [index, { repo }] of targets.entries()) {
      if (now.cancelled) {
        break;
      }
      now.id = repo.id;
      result.current = { index: index + 1, name: repo.name };
      setFetching({ ...result });
      let failure: FetchFailure | null = null;
      try {
        const outcome = await transport.gitAct(repo.id, { kind: 'fetch', anyKey: false });
        await store(repo.id, outcome);
        if (outcome.kind === 'failed') {
          failure = { name: repo.name, problem: outcome.problem, output: outcome.output };
        }
      } catch (error) {
        failure = { name: repo.name, code: errorCode(error) };
      }
      if (failure && 'problem' in failure && failure.problem === 'cancelled') {
        now.cancelled = true;
      } else if (failure) {
        result.failures = [...result.failures, failure];
        // Sin clave SSH los demás fallarían igual: no se insiste.
        const problem = 'problem' in failure ? failure.problem : null;
        if (problem === 'agentEmpty' || (problem === 'authFailed' && index === 0)) {
          result.stopped = 'key';
          break;
        }
      } else {
        result.done += 1;
      }
    }
    result.current = null;
    result.stopped ??= now.cancelled ? 'cancelled' : null;
    run.current = null;
    setFetching({ ...result });
  };

  return {
    fetching,
    start: (group: Group) => void start(group),
    cancel,
    dismiss: () => setFetching(null),
  };
}
