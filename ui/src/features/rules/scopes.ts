import type { Scope } from '../../bindings/Scope';

/** GitHub no distingue mayúsculas. */
export const sameScope = (a: Scope, b: Scope) =>
  a.owner.toLowerCase() === b.owner.toLowerCase() &&
  a.repo?.toLowerCase() === b.repo?.toLowerCase();

export const scopeName = ({ owner, repo }: Scope) => (repo === null ? owner : `${owner}/${repo}`);
