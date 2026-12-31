/** Cálculos de las diferencias: qué parte cambia dentro de una línea y cómo se emparejan en dos columnas. */
import type { DiffLine } from '../../bindings/DiffLine';

/** Las líneas larguísimas (minificados) no se comparan. */
const LONGEST = 500;

export type Mark = readonly [start: number, end: number];

/** Tramos seguidos: primero las quitadas y luego las añadidas que las sustituyen. */
function runs(lines: readonly DiffLine[]): [removed: number[], added: number[]][] {
  const found: [number[], number[]][] = [];
  let removed: number[] = [];
  let added: number[] = [];
  const close = () => {
    if (removed.length + added.length > 0) {
      found.push([removed, added]);
    }
    removed = [];
    added = [];
  };
  lines.forEach((line, index) => {
    if (line.kind === 'context') {
      close();
    } else if (line.kind === 'removed') {
      if (added.length > 0) {
        close();
      }
      removed.push(index);
    } else {
      added.push(index);
    }
  });
  close();
  return found;
}

/** Entre cada pareja quitada/añadida, lo que queda al descontar el principio y el final comunes. */
export function marks(lines: readonly DiffLine[]): ReadonlyMap<number, Mark> {
  const found = new Map<number, Mark>();
  for (const [removed, added] of runs(lines)) {
    for (let pair = 0; pair < Math.min(removed.length, added.length); pair++) {
      const before = lines[removed[pair]!]!.text;
      const after = lines[added[pair]!]!.text;
      if (before.length > LONGEST || after.length > LONGEST) {
        continue;
      }
      const most = Math.min(before.length, after.length);
      let start = 0;
      while (start < most && before[start] === after[start]) {
        start++;
      }
      let end = 0;
      while (end < most - start && before.at(-1 - end) === after.at(-1 - end)) {
        end++;
      }
      // Si solo coinciden los espacios o un signo, son líneas distintas: resaltar todo no dice nada.
      const common = before.slice(0, start).trim() + before.slice(before.length - end).trim();
      if (common.length < 3) {
        continue;
      }
      if (start < before.length - end) {
        found.set(removed[pair]!, [start, before.length - end]);
      }
      if (start < after.length - end) {
        found.set(added[pair]!, [start, after.length - end]);
      }
    }
  }
  return found;
}

export interface Pair {
  left: number | null;
  right: number | null;
}

export function pairs(lines: readonly DiffLine[]): Pair[] {
  const rows: Pair[] = [];
  const changed = runs(lines);
  let run = 0;
  for (let index = 0; index < lines.length;) {
    if (lines[index]!.kind === 'context') {
      rows.push({ left: index, right: index });
      index++;
      continue;
    }
    const [removed, added] = changed[run++]!;
    for (let at = 0; at < Math.max(removed.length, added.length); at++) {
      rows.push({ left: removed[at] ?? null, right: added[at] ?? null });
    }
    index += removed.length + added.length;
  }
  return rows;
}
