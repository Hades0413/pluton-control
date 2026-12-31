/**
 * «Traer todos» y «Poner al día»: de uno en uno, se puede cancelar y solo cuando la persona lo pide. Poner al día avanza
 * además la rama actual, y solo si no hay nada propio de por medio: lo demás se deja como está y se dice por qué.
 */
import { useEffect, useRef, useState } from 'react';
import type { GitOutcome } from '../../bindings/GitOutcome';
import type { GitProblem } from '../../bindings/GitProblem';
import { errorCode, useTransport, type TransportErrorCode } from '../../transport/transport';
import type { Member } from './groups';
import { useStoreOutcome } from './queries';

export type FetchFailure = { name: string } & (
  { problem: GitProblem; output: string | null } | { code: TransportErrorCode }
);

/** Por qué no se ha avanzado uno que tenía novedades. */
export type Left = 'changed' | 'diverged' | 'busy';

/** «Poner al día» todos los que se ven. */
export const EVERY = '*';

export interface Fetching {
  key: string;
  /** También se avanza la rama actual. */
  advance: boolean;
  /** Los que han avanzado. */
  advanced: number;
  left: readonly { id: string; name: string; why: Left }[];
  total: number;
  /** Cuántos se han traído bien. */
  done: number;
  /** El que se está trayendo; `null` al terminar. */
  current: { index: number; name: string } | null;
  failures: readonly FetchFailure[];
  stopped: 'cancelled' | 'key' | null;
}

/** Qué hacer tras traer: `null`, nada nuevo; `go`, avanzar; si no, por qué se deja. */
function next(outcome: GitOutcome): Left | 'go' | null {
  const state = outcome.state;
  if (!state || state.repo.behind === 0 || state.upstream === null) {
    return null;
  }
  if (state.operation !== null || state.repo.conflicts > 0) {
    return 'busy';
  }
  if (state.repo.ahead > 0) {
    return 'diverged';
  }
  return state.repo.changed > 0 ? 'changed' : 'go';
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

  const start = async (key: string, members: readonly Member[], advance: boolean) => {
    if (run.current) {
      return;
    }
    const targets = members.filter(({ repo }) => !repo.problem);
    const now = { id: '', cancelled: false };
    run.current = now;
    const result: Fetching = {
      key,
      advance,
      advanced: 0,
      left: [],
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
      let fetched = false;
      try {
        let outcome = await transport.gitAct(repo.id, { kind: 'fetch', anyKey: false });
        await store(repo.id, outcome);
        fetched = outcome.kind === 'done';
        if (advance && outcome.kind === 'done' && !now.cancelled) {
          const step = next(outcome);
          if (step === 'go') {
            outcome = await transport.gitAct(repo.id, {
              kind: 'pull',
              mode: 'fastForward',
              anyKey: false,
            });
            await store(repo.id, outcome);
            result.advanced += outcome.kind === 'done' ? 1 : 0;
          } else if (step !== null) {
            result.left = [...result.left, { id: repo.id, name: repo.name, why: step }];
          }
        }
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
      }
      result.done += fetched ? 1 : 0;
    }
    result.current = null;
    result.stopped ??= now.cancelled ? 'cancelled' : null;
    run.current = null;
    setFetching({ ...result });
  };

  return {
    fetching,
    start: (key: string, members: readonly Member[], advance = false) =>
      void start(key, members, advance),
    cancel,
    dismiss: () => setFetching(null),
  };
}
