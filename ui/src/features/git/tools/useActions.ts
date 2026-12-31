/** Cómo se actúa sobre el repositorio abierto: una sola acción a la vez, y lo que devuelve es el estado nuevo. */
import { useQueryClient } from '@tanstack/react-query';
import { useCallback, useRef, useState } from 'react';
import { useInterface } from '../../../app/remember';
import { useSession } from '../../../app/session';
import type { GitAction } from '../../../bindings/GitAction';
import type { GitOutcome } from '../../../bindings/GitOutcome';
import { errorCode, useTransport, type TransportErrorCode } from '../../../transport/transport';
import { draftKey } from '../Changes';
import type { Failure } from '../problems';
import { known, useStoreState } from '../queries';
import { dependenciesKey, stopsPush } from '../review/gate';

/** Lo que se está haciendo: una acción, crear otra carpeta de trabajo, aplicar un parche o mirar las dependencias antes de subir. */
export type Running = GitAction['kind'] | 'addWorktree' | 'applyPatch' | 'checkDependencies';

/** Una subida parada por la revisión de seguridad, para repetirla si la persona quiere. */
export interface Held {
  action: Extract<GitAction, { kind: 'push' | 'pushTag' }>;
  /** `partial`: no se ha visto ninguna clave, pero algo ha quedado sin mirar. */
  reason: 'secrets' | 'dependencies' | 'partial';
  /** Lo que respondió git (los archivos), por si la revisión no encuentra dónde. */
  output: string | null;
}

export interface Done {
  kind: Exclude<Running, 'checkDependencies'>;
  /** Se ha subido sin poder mirar (entero) las dependencias. */
  unchecked?: boolean;
  /** Las copias de lo descartado (una de lo cambiado y otra de lo nuevo), para recuperarlo. */
  undo: readonly string[];
}

/** Lo que responde git cuando no ha visto claves pero no ha podido mirarlo todo. */
const UNSEEN = '…';
/** Lo que se espera a la consulta antes de subir: más tarde, se sube y se avisa. */
const CHECK_MS = 20_000;

async function inTime<T>(answer: Promise<T>): Promise<T> {
  let timer: ReturnType<typeof setTimeout> | undefined;
  const late = new Promise<never>((_, reject) => {
    timer = setTimeout(() => reject(new Error('timeout')), CHECK_MS);
  });
  try {
    return await Promise.race([answer, late]);
  } finally {
    clearTimeout(timer);
  }
}

export function useActions(id: string, onHeld: (held: Held) => void) {
  const { reviewDependencies } = useInterface();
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
      kind: Done['kind'],
      action: GitAction | null,
      run: () => Promise<GitOutcome>,
      check = false,
    ): Promise<boolean> => {
      if (busy.current) {
        return false;
      }
      busy.current = true;
      setFailure(null);
      setBroken(null);
      setDone(null);
      let unchecked = false;
      try {
        if (check && action?.kind === 'push') {
          setRunning('checkDependencies');
          try {
            const report = await inTime(transport.checkDependencies(id));
            client.setQueryData(dependenciesKey(id, known(client, id)?.head ?? null), report);
            if (report.vulnerabilities.some(stopsPush)) {
              onHeld({ action, reason: 'dependencies', output: null });
              return false;
            }
            unchecked = !report.complete;
          } catch {
            // Sin red o con la consulta caída no se deja de subir: se avisa.
            unchecked = true;
          }
        }
        setRunning(kind);
        const before = new Set(known(client, id)?.stashes.map(({ sha }) => sha));
        const outcome = await run();
        await store(outcome);
        void client.invalidateQueries({ queryKey: ['git', 'diff', id] });
        void client.invalidateQueries({ queryKey: ['git', 'blame', id] });
        if (outcome.kind === 'failed') {
          if (
            (action?.kind === 'push' || action?.kind === 'pushTag') &&
            outcome.problem === 'secrets'
          ) {
            const reason = outcome.output === UNSEEN ? 'partial' : 'secrets';
            onHeld({ action, reason, output: outcome.output });
            return false;
          }
          // Cerrar el selector no es un problema.
          const picking = kind === 'addWorktree' || kind === 'applyPatch';
          if (!picking || outcome.problem !== 'cancelled') {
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
        setDone({ kind, unchecked, undo: kind === 'discard' ? copies.map(({ sha }) => sha) : [] });
        return true;
      } catch (error) {
        setBroken(errorCode(error));
        return false;
      } finally {
        busy.current = false;
        setRunning(null);
      }
    },
    [client, session, store, transport, onHeld, id],
  );

  /** `anyway`: la persona ya ha visto la revisión y sube sin volver a mirar las dependencias. */
  const act = useCallback(
    (action: GitAction, anyway = false) =>
      perform(
        action.kind,
        action,
        () => transport.gitAct(id, action),
        reviewDependencies && !anyway,
      ),
    [perform, transport, id, reviewDependencies],
  );
  /** Dos acciones seguidas: sin commit no se sube; si falla la subida, se dice que el commit ya está. */
  const commitAndPush = useCallback(
    async (commit: GitAction) => {
      if (
        (await act(commit)) &&
        !(await act({ kind: 'push', replace: false, anyKey: false, allowSecrets: false }))
      ) {
        setFailure((failed) => failed && { ...failed, saved: true });
      }
    },
    [act],
  );
  const addWorktree = useCallback(
    (branch: string) => perform('addWorktree', null, () => transport.addWorktree(id, branch)),
    [perform, transport, id],
  );
  const applyPatch = useCallback(
    () => perform('applyPatch', null, () => transport.applyPatch(id)),
    [perform, transport, id],
  );

  const dismiss = useCallback(() => {
    setFailure(null);
    setBroken(null);
  }, []);

  return { running, failure, broken, done, act, commitAndPush, addWorktree, applyPatch, dismiss };
}
