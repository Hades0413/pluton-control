/**
 * «Revisar seguridad» de todos los repositorios que se ven: de uno en uno, sin red y solo a petición. Se puede parar, y
 * lo encontrado se conserva al abrir un repositorio y volver.
 */
import { useEffect, useRef, useState } from 'react';
import { useSession, useSessionState } from '../../../app/session';
import type { GitReview } from '../../../bindings/GitReview';
import type { LocalRepo } from '../../../bindings/LocalRepo';
import { errorCode, useTransport, type TransportErrorCode } from '../../../transport/transport';

export interface Reviewed {
  id: string;
  name: string;
  critical: number;
  high: number;
  other: number;
  /** Algo no se ha podido mirar entero. */
  partial: boolean;
  failed: TransportErrorCode | null;
}

export interface ReviewRun {
  results: readonly Reviewed[];
  /** El que se está mirando; `null` al terminar. */
  current: { index: number; total: number; name: string } | null;
  stopped: boolean;
  /** Se ha cerrado el resumen: el resultado sigue en cada fila. */
  closed?: boolean;
}

/** Con qué se pide que un repositorio se abra por su revisión. */
export const REVIEW_NOW = 'git.reviewNow';

function sum({ id, name }: LocalRepo, review: GitReview): Reviewed {
  const of = (severity: string) =>
    review.findings.filter((each) => each.severity === severity).length;
  const critical = of('critical');
  const high = of('high');
  return {
    id,
    name,
    critical,
    high,
    other: review.findings.length - critical - high + review.more,
    partial: !review.complete,
    failed: null,
  };
}

/** Primero lo que más urge; lo que no se ha podido mirar, antes que lo limpio. */
export const byUrgency = (a: Reviewed, b: Reviewed) =>
  b.critical - a.critical ||
  b.high - a.high ||
  Number(b.failed !== null) - Number(a.failed !== null) ||
  b.other - a.other ||
  a.name.localeCompare(b.name);

const KEY = 'git.reviewAll';
/** Lo último que se vio de cada uno: revisar unos pocos no borra lo de los demás. */
const SEEN = 'git.reviewSeen';
const NOTHING: Readonly<Record<string, Reviewed>> = {};
/** Lo último que se pidió: parar no corta lo que ya se está leyendo, y otra revisión espera a que acabe. */
let last: Promise<unknown> = Promise.resolve();

export function useReviewAll() {
  const transport = useTransport();
  const session = useSession();
  const [kept] = useSessionState<ReviewRun | null>(KEY, null);
  const [seen] = useSessionState(SEEN, NOTHING);
  const [live, setLive] = useState<ReviewRun | null>(null);
  const running = useRef<{ results: readonly Reviewed[] } | null>(null);
  // Al salir de la pantalla no sigue; lo visto hasta ahí se conserva.
  useEffect(
    () => () => {
      const now = running.current;
      running.current = null;
      if (now) {
        session.set(KEY, { results: now.results, current: null, stopped: true });
      }
    },
    [session],
  );

  const start = async (repos: readonly LocalRepo[]) => {
    if (running.current) {
      return;
    }
    const now: { results: readonly Reviewed[] } = { results: [] };
    running.current = now;
    const targets = repos.filter((repo) => !repo.problem);
    const before = last;
    for (const [index, repo] of targets.entries()) {
      setLive({
        results: now.results,
        current: { index: index + 1, total: targets.length, name: repo.name },
        stopped: false,
      });
      await before;
      if (running.current !== now) {
        return;
      }
      const looking = transport.reviewRepo(repo.id, 'all').then(
        (review) => sum(repo, review),
        (error: unknown): Reviewed => ({
          id: repo.id,
          name: repo.name,
          critical: 0,
          high: 0,
          other: 0,
          partial: true,
          failed: errorCode(error),
        }),
      );
      last = looking;
      const result = await looking;
      if (running.current !== now) {
        return;
      }
      now.results = [...now.results, result];
      const known = session.get(SEEN) as typeof NOTHING | undefined;
      // Si ahora no se ha podido mirar, lo de antes sigue valiendo.
      if (result.failed === null) {
        session.set(SEEN, { ...known, [repo.id]: result });
      }
    }
    running.current = null;
    setLive(null);
    session.set(KEY, { results: now.results, current: null, stopped: false });
  };

  return {
    run: live ?? kept,
    seen,
    start: (repos: readonly LocalRepo[]) => void start(repos),
    stop: () => {
      const now = running.current;
      running.current = null;
      if (now) {
        setLive(null);
        session.set(KEY, { results: now.results, current: null, stopped: true });
      }
    },
    dismiss: () => kept && session.set(KEY, { ...kept, closed: true }),
  };
}
