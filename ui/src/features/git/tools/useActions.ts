/** Cómo se actúa sobre el repositorio abierto: una sola acción a la vez, y lo que devuelve es el estado nuevo. */
import { useQueryClient } from '@tanstack/react-query';
import { useCallback, useRef, useState } from 'react';
import { useSession } from '../../../app/session';
import type { GitAction } from '../../../bindings/GitAction';
import type { GitOutcome } from '../../../bindings/GitOutcome';
import { errorCode, useTransport, type TransportErrorCode } from '../../../transport/transport';
import { draftKey } from '../Changes';
import type { Failure } from '../problems';
import { known, useStoreState } from '../queries';

/** Lo que se está haciendo o se acaba de hacer: una acción o crear otra carpeta de trabajo. */
export type Running = GitAction['kind'] | 'addWorktree';

export interface Done {
  kind: Running;
  /** Las copias de lo descartado (una de lo cambiado y otra de lo nuevo), para recuperarlo. */
  undo: readonly string[];
}

export function useActions(id: string) {
  const transport = useTransport();
  const client = useQueryClient();
  const session = useSession();
  const [running, setRunning] = useState<Running | null>(null);
  const [failure, setFailure] = useState<Failure | null>(null);
  const [broken, setBroken] = useState<TransportErrorCode | null>(null);
  const [done, setDone] = useState<Done | null>(null);
  const busy = useRef(false);
  const store = useStoreState(id);

  const perform = useCallback(
    async (
      kind: Running,
      action: GitAction | null,
      run: () => Promise<GitOutcome>,
    ): Promise<boolean> => {
      if (busy.current) {
        return false;
      }
      busy.current = true;
      setRunning(kind);
      setFailure(null);
      setBroken(null);
      setDone(null);
      try {
        const before = new Set(known(client, id)?.stashes.map(({ sha }) => sha));
        const outcome = await run();
        await store(outcome);
        void client.invalidateQueries({ queryKey: ['git', 'diff', id] });
        void client.invalidateQueries({ queryKey: ['git', 'blame', id] });
        if (outcome.kind === 'failed') {
          // Cerrar el selector de carpetas no es un problema.
          if (kind !== 'addWorktree' || outcome.problem !== 'cancelled') {
            setFailure({ problem: outcome.problem, output: outcome.output, action });
          }
          return false;
        }
        if (kind === 'commit') {
          session.forget(draftKey(id));
        }
        const copies = outcome.state.stashes.filter(
          ({ sha, backup }) => backup && !before.has(sha),
        );
        setDone({ kind, undo: kind === 'discard' ? copies.map(({ sha }) => sha) : [] });
        return true;
      } catch (error) {
        setBroken(errorCode(error));
        return false;
      } finally {
        busy.current = false;
        setRunning(null);
      }
    },
    [client, session, store, id],
  );

  const act = useCallback(
    (action: GitAction) => perform(action.kind, action, () => transport.gitAct(id, action)),
    [perform, transport, id],
  );
  const addWorktree = useCallback(
    (branch: string) => perform('addWorktree', null, () => transport.addWorktree(id, branch)),
    [perform, transport, id],
  );

  const dismiss = useCallback(() => {
    setFailure(null);
    setBroken(null);
  }, []);

  return { running, failure, broken, done, act, addWorktree, dismiss };
}
