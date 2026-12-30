/**
 * Reparte los commits de un grafo en carriles. Es una función pura: entran los commits (los hijos antes que sus padres)
 * y sale, por fila, lo que hay que dibujar en ella; así cada fila se pinta sin mirar las demás.
 */
export interface LaneCommit {
  sha: string;
  parents: readonly string[];
}

export interface LaneBranch {
  name: string;
  sha: string;
  isDefault: boolean;
}

export interface Line {
  /** El carril del otro extremo; el de este es el del commit. */
  lane: number;
  /** El padre no está en lo leído: la línea se desvanece. */
  faded?: boolean;
}

export interface LaneRow {
  sha: string;
  lane: number;
  /** A qué rama se atribuye, siguiendo el primer padre desde cada punta; `null` si a ninguna. */
  branch: string | null;
  /** Carriles que cruzan la fila sin tocar su commit. */
  through: number[];
  /** Líneas que llegan al commit desde arriba. */
  into: Line[];
  /** Líneas que salen del commit hacia sus padres. */
  out: Line[];
}

export interface Lanes {
  rows: LaneRow[];
  /** Cuántos carriles se usan como mucho. */
  width: number;
}

/** La principal primero: lo compartido es suyo. */
function owners(
  commits: ReadonlyMap<string, LaneCommit>,
  branches: readonly LaneBranch[],
): Map<string, string> {
  const owner = new Map<string, string>();
  const ordered = [...branches].sort((a, b) => Number(b.isDefault) - Number(a.isDefault));
  for (const { name, sha } of ordered) {
    let next: string | undefined = sha;
    while (next !== undefined && commits.has(next) && !owner.has(next)) {
      owner.set(next, name);
      next = commits.get(next)?.parents[0];
    }
  }
  return owner;
}

export function assignLanes(
  commits: readonly LaneCommit[],
  branches: readonly LaneBranch[],
): Lanes {
  const known = new Map(commits.map((commit) => [commit.sha, commit]));
  const owner = owners(known, branches);
  const main = branches.find((branch) => branch.isDefault)?.name;
  const onMain = (sha: string) => main !== undefined && owner.get(sha) === main;
  // El carril 0 es siempre de la principal.
  const reserved = main === undefined ? 0 : 1;
  /** Qué commit espera cada carril; `null`, libre. */
  const waiting: (string | null)[] = [];
  let width = 0;

  const free = (taken: ReadonlySet<number>) => {
    let lane = reserved;
    while ((waiting[lane] ?? null) !== null || taken.has(lane)) {
      lane += 1;
    }
    return lane;
  };

  const rows = commits.map(({ sha, parents }): LaneRow => {
    const arriving = waiting.flatMap((expected, lane) => (expected === sha ? [lane] : []));
    const lane = onMain(sha) ? 0 : (arriving[0] ?? free(new Set()));
    for (const each of arriving) {
      waiting[each] = null;
    }
    const through = waiting.flatMap((expected, each) =>
      expected !== null && each !== lane ? [each] : [],
    );
    const into = arriving.map((each) => ({ lane: each }));
    const out: Line[] = [];
    const used = new Set([lane, ...through]);

    parents.forEach((parent, index) => {
      if (!known.has(parent)) {
        const stub = index === 0 ? lane : free(used);
        used.add(stub);
        out.push({ lane: stub, faded: true });
        return;
      }
      if (index === 0) {
        // Su rama sigue recta hasta el padre, aunque otra ya lo espere: se juntan al llegar.
        waiting[lane] = parent;
        out.push({ lane });
        return;
      }
      let target = waiting.indexOf(parent);
      if (target < 0) {
        target = onMain(parent) && (waiting[0] ?? null) === null && lane !== 0 ? 0 : free(used);
        waiting[target] = parent;
      }
      used.add(target);
      out.push({ lane: target });
    });

    width = Math.max(width, lane + 1, ...[...used].map((each) => each + 1));
    return { sha, lane, branch: owner.get(sha) ?? null, through, into, out };
  });

  return { rows, width };
}
