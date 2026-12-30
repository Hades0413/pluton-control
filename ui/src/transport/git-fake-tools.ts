/** Lo avanzado de «Git local», de pega: lecturas con datos inventados. */
import type { ConflictFile } from '../bindings/ConflictFile';
import type { GitCompare } from '../bindings/GitCompare';
import type { LostCommits } from '../bindings/LostCommits';
import type { MergePreview } from '../bindings/MergePreview';
import type { RebasePlan } from '../bindings/RebasePlan';
import { fakeSha, type FakeRepo } from './git-samples';

export function fakePlan(entry: FakeRepo, base: string): RebasePlan {
  const below = entry.history.findIndex(({ sha }) => sha === base);
  const above = entry.history.slice(0, Math.max(0, below));
  const block =
    below < 0
      ? 'notBelow'
      : above.length === 0
        ? 'nothing'
        : above.some(({ parents }) => parents.length > 1)
          ? 'merges'
          : null;
  return {
    block,
    commits:
      block === null
        ? above
            .map(({ sha, message, author, date }) => ({
              sha,
              message: `${message}\n\nCon su explicación.`,
              author,
              date,
              pushed: false,
            }))
            .reverse()
        : [],
  };
}

export const fakeConflict = (path: string): ConflictFile => ({
  path,
  version: 'c0f11c7',
  currentLabel: 'main',
  incomingLabel: 'feature/descuentos',
  block: null,
  pieces: [
    { kind: 'same', text: 'export function total(lines) {\n' },
    {
      kind: 'conflict',
      current: '  return round(sum(lines));\n',
      base: '  return sum(lines);\n',
      incoming: '  const base = sum(lines);\n  return base - discount(base);\n',
    },
    { kind: 'same', text: '}\n\nexport function count(lines) {\n' },
    {
      kind: 'conflict',
      current: '  return lines.length;\n',
      base: null,
      incoming: '  return lines.filter(Boolean).length;\n',
    },
    { kind: 'same', text: '}\n' },
  ],
});

export const fakePreview = (branch: string): MergePreview => ({
  known: true,
  incoming: 3,
  own: 2,
  conflicts: branch.includes('descuento') ? ['src/carrito/total.ts'] : [],
});

export const fakeCompare = (files: GitCompare['files']): GitCompare => ({
  files,
  moreFiles: false,
  ahead: 3,
  behind: 1,
});

export const fakeLost = (now: number): LostCommits => ({
  truncated: false,
  commits: ['Prueba de cupones', 'Borrador del resumen'].map((message, index) => ({
    sha: fakeSha(9000 + index),
    message,
    author: 'Ada Ejemplo',
    date: now - (index + 1) * 86_400,
  })),
});
