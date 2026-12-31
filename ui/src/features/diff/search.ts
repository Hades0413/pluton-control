/** Buscar dentro de las diferencias: sobre los datos, no sobre lo pintado, que va llegando según se baja. */
import type { ChangedFile } from '../../bindings/ChangedFile';
import type { Found, FoundMap } from './DiffTable';

export interface Match {
  file: number;
  hunk: number;
  line: number;
  /** Cuántas líneas del archivo hay hasta ella, contándola: para pintar hasta allí. */
  depth: number;
  start: number;
  end: number;
}

/** A partir de aquí no se cuentan más: nadie recorre mil coincidencias. */
export const MOST_MATCHES = 1000;

export function findMatches(files: readonly ChangedFile[], query: string): Match[] {
  const wanted = query.toLowerCase();
  const found: Match[] = [];
  if (!wanted) {
    return found;
  }
  for (const [file, { diff }] of files.entries()) {
    if (diff.kind !== 'lines') {
      continue;
    }
    let depth = 0;
    for (const [hunk, { lines }] of diff.hunks.entries()) {
      for (const [line, { text }] of lines.entries()) {
        depth++;
        const lower = text.toLowerCase();
        for (
          let start = lower.indexOf(wanted);
          start >= 0;
          start = lower.indexOf(wanted, start + wanted.length)
        ) {
          found.push({ file, hunk, line, depth, start, end: start + wanted.length });
          if (found.length === MOST_MATCHES) {
            return found;
          }
        }
      }
    }
  }
  return found;
}

/** Las de cada archivo, como las espera la tabla. */
export function byFile(matches: readonly Match[], current: number): Map<number, FoundMap> {
  const files = new Map<number, Map<number, Map<number, Found[]>>>();
  matches.forEach(({ file, hunk, line, start, end }, at) => {
    const hunks = files.get(file) ?? new Map<number, Map<number, Found[]>>();
    files.set(file, hunks);
    const lines = hunks.get(hunk) ?? new Map<number, Found[]>();
    hunks.set(hunk, lines);
    const list = lines.get(line) ?? [];
    lines.set(line, list);
    list.push({ start, end, current: at === current });
  });
  return files;
}
