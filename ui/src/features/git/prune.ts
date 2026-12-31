/** Qué ramas de este equipo se pueden ofrecer para borrar, y cuáles vienen marcadas. */
import type { GitState } from '../../bindings/GitState';

const KEPT = new Set(['main', 'master', 'develop']);

export function prunable({ branches, worktrees }: GitState): GitState['branches'] {
  const busy = new Set(worktrees.map((tree) => tree.branch));
  return branches.filter(
    (branch) =>
      !branch.current &&
      !KEPT.has(branch.name) &&
      !busy.has(branch.name) &&
      (branch.merged || branch.upstreamGone),
  );
}
