/** ¿Los commits marcados son un tramo seguido de una rama? Entonces se pueden ver juntos, como un solo cambio. */
import type { LocalCommit } from '../../../bindings/LocalCommit';

export type Run =
  | { from: string; to: string }
  | 'gap'
  | /* llega al primer commit: no hay con qué comparar */ 'root';

export function firstParentRun(picks: readonly LocalCommit[]): Run {
  const bySha = new Map(picks.map((commit) => [commit.sha, commit]));
  const parents = new Set(picks.map((commit) => commit.parents[0]));
  // El más nuevo: el que no es primer padre de ningún otro marcado.
  const tips = picks.filter((commit) => !parents.has(commit.sha));
  if (tips.length !== 1) {
    return 'gap';
  }
  let oldest = tips[0]!;
  let seen = 1;
  for (
    let next = bySha.get(oldest.parents[0] ?? '');
    next;
    next = bySha.get(oldest.parents[0] ?? '')
  ) {
    oldest = next;
    seen += 1;
  }
  if (seen !== picks.length) {
    return 'gap';
  }
  const from = oldest.parents[0];
  return from === undefined ? 'root' : { from, to: tips[0]!.sha };
}
