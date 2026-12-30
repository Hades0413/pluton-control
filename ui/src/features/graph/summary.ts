/** Lo que se puede decir del grafo sin saber git. Solo lo seguro: ante la duda, nada. */
import type { BranchGraph } from '../../bindings/BranchGraph';
import type { GraphCommit } from '../../bindings/GraphCommit';

export interface FailureStart {
  commit: GraphCommit;
  branch: string;
}

/**
 * El commit donde empezó a fallar cada rama rota: el último de la racha cuyo primer padre pasaba. Si entre medias hay
 * un cambio sin comprobar, no se sabe cuál fue.
 */
export function failureStarts({ branches, commits }: BranchGraph): FailureStart[] {
  const bySha = new Map(commits.map((commit) => [commit.sha, commit]));
  return branches.flatMap(({ name, sha }) => {
    let commit = bySha.get(sha);
    while (commit?.ci?.status === 'failing') {
      const parent = bySha.get(commit.parents[0] ?? '');
      if (parent?.ci?.status === 'passing') {
        return [{ commit, branch: name }];
      }
      commit = parent;
    }
    return [];
  });
}

/** La rama que se une, según dice el mensaje de la fusión. */
export function mergedBranch(message: string): string | null {
  const found =
    /^Merge pull request #\d+ from [^/\s]+\/(\S+)/.exec(message) ??
    /^Merge (?:remote-tracking )?branch '([^']+)'/.exec(message);
  return found?.[1] ?? null;
}
