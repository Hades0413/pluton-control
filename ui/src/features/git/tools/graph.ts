/** Cuentas sobre la historia ya leída: qué se ve con ramas ocultas, por dónde va una rama y qué es antepasado. */
import type { GitState } from '../../../bindings/GitState';
import type { LocalCommit } from '../../../bindings/LocalCommit';

/** Ramas ocultas (local o `origin/rama`) o la única que se quiere ver. */
export interface BranchView {
  hidden: readonly string[];
  solo: string | null;
}

export const EVERYTHING: BranchView = { hidden: [], solo: null };

export const narrowed = ({ hidden, solo }: BranchView) => hidden.length > 0 || solo !== null;

/** Una rama local arrastra a la que sigue: si no, sus commits seguirían a la vista. */
function withUpstream(state: GitState, names: readonly string[]): Set<string> {
  const all = new Set(names);
  for (const { name, upstream } of state.branches) {
    if (upstream !== null && all.has(name)) {
      all.add(upstream);
    }
  }
  return all;
}

export const hiddenNames = (state: GitState, { hidden, solo }: BranchView): Set<string> => {
  if (solo === null) {
    return withUpstream(state, hidden);
  }
  const shown = withUpstream(state, [solo]);
  return new Set(
    [...state.branches, ...state.remoteBranches]
      .map(({ name }) => name)
      .filter((name) => !shown.has(name)),
  );
};

/** Los hijos van antes que sus padres: con una pasada basta. */
export function reachable(commits: readonly LocalCommit[], tips: Iterable<string>): Set<string> {
  const wanted = new Set(tips);
  for (const { sha, parents } of commits) {
    if (wanted.has(sha)) {
      for (const parent of parents) {
        wanted.add(parent);
      }
    }
  }
  return wanted;
}

export function visibleCommits(
  commits: readonly LocalCommit[],
  state: GitState,
  view: BranchView,
): readonly LocalCommit[] {
  if (!narrowed(view)) {
    return commits;
  }
  const hidden = hiddenNames(state, view);
  const tips = [...state.branches, ...state.remoteBranches]
    .filter(({ name }) => !hidden.has(name))
    .map(({ sha }) => sha);
  // Con todo lo demás a la vista, lo actual y las etiquetas siguen; al ver una sola, no.
  if (view.solo === null) {
    tips.push(...state.tags.map(({ sha }) => sha), ...(state.head === null ? [] : [state.head]));
  }
  const wanted = reachable(commits, tips);
  return commits.filter(({ sha }) => wanted.has(sha));
}

/** La línea de una rama: desde su punta, siguiendo siempre al primer padre. */
export function lineOf(commits: readonly LocalCommit[], tip: string): Set<string> {
  const line = new Set<string>();
  let next: string | undefined = tip;
  for (const { sha, parents } of commits) {
    if (sha === next) {
      line.add(sha);
      next = parents[0];
    }
  }
  return line;
}
