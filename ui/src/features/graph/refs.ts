/** Cómo se ordenan las ramas y las versiones que acompañan al grafo. */
import type { GraphBranch } from '../../bindings/GraphBranch';
import type { GraphCommit } from '../../bindings/GraphCommit';

export type BranchGroup = 'main' | 'pull' | 'dependabot' | 'other';

export const BRANCH_GROUPS: readonly BranchGroup[] = ['main', 'pull', 'dependabot', 'other'];

export function branchGroup({ isDefault, name, pullRequest }: GraphBranch): BranchGroup {
  if (isDefault) {
    return 'main';
  }
  if (name.startsWith('dependabot/')) {
    return 'dependabot';
  }
  return pullRequest ? 'pull' : 'other';
}

export interface Tag {
  name: string;
  sha: string;
}

/** En el orden del grafo: la más reciente arriba. */
export function tagsOf(commits: readonly GraphCommit[]): Tag[] {
  return commits.flatMap(({ sha, tags }) => tags.map((name) => ({ name, sha })));
}

/** Las iniciales de quien firma; no se piden imágenes a nadie. */
export function initials(author: string): string {
  const words = author
    .replace(/\[bot\]$/, '')
    .split(/[\s._-]+/)
    .filter(Boolean);
  const letters =
    words.length > 1
      ? [...words[0]!][0]! + [...words[1]!][0]!
      : [...(words[0] ?? '?')].slice(0, 2).join('');
  return letters.toUpperCase();
}
