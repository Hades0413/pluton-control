/** Coloca los trabajos en columnas: cada uno a la derecha de todos aquellos de los que depende. */
export interface Placed<T> {
  job: T;
  column: number;
  row: number;
}

export function placeJobs<T extends { id: string; needs: readonly string[] }>(
  jobs: readonly T[],
): Placed<T>[] {
  const byId = new Map(jobs.map((job) => [job.id, job]));
  const columns = new Map<string, number>();
  const column = (job: T, seen: ReadonlySet<string>): number => {
    const known = columns.get(job.id);
    if (known !== undefined) {
      return known;
    }
    // Un ciclo no puede darse en un flujo válido, pero no debe colgar la pantalla.
    const path = new Set(seen).add(job.id);
    const found = job.needs.reduce((most, id) => {
      const need = byId.get(id);
      return need && !path.has(id) ? Math.max(most, column(need, path) + 1) : most;
    }, 0);
    columns.set(job.id, found);
    return found;
  };
  const used: number[] = [];
  return jobs.map((job) => {
    const at = column(job, new Set());
    const row = used[at] ?? 0;
    used[at] = row + 1;
    return { job, column: at, row };
  });
}
