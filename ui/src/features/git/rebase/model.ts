/** El plan de un rebase interactivo: cada commit con lo que se hará con él, del más antiguo al más nuevo. */
import type { RebaseChoice } from '../../../bindings/RebaseChoice';
import type { RebaseCommit } from '../../../bindings/RebaseCommit';
import type { RebaseStep } from '../../../bindings/RebaseStep';

export interface Item {
  commit: RebaseCommit;
  choice: RebaseChoice;
  /** El mensaje nuevo, para `reword`. */
  message: string;
}

export const initial = (commits: readonly RebaseCommit[]): Item[] =>
  commits.map((commit) => ({ commit, choice: 'pick', message: commit.message.trimEnd() }));

export const joins = (choice: RebaseChoice) => choice === 'squash' || choice === 'fixup';

export const subject = (message: string) => message.split('\n', 1)[0]!;
export const body = (message: string) =>
  message.split('\n').slice(1).join('\n').replace(/^\n+/, '');
export const message = (title: string, rest: string) =>
  rest === '' ? title : `${title}\n\n${rest}`;

export function move(items: readonly Item[], from: number, to: number): Item[] {
  const next = [...items];
  const [item] = next.splice(from, 1);
  next.splice(Math.max(0, Math.min(items.length - 1, to)), 0, item!);
  return next;
}

/** El primero que se conserva no tiene a quién unirse. */
export function orphan(items: readonly Item[]): boolean {
  const first = items.find(({ choice }) => choice !== 'drop');
  return first !== undefined && joins(first.choice);
}

export const incomplete = (items: readonly Item[]) =>
  items.some((item) => item.choice === 'reword' && subject(item.message).trim() === '');

export const changed = (items: readonly Item[], commits: readonly RebaseCommit[]) =>
  items.some((item, at) => item.choice !== 'pick' || item.commit.sha !== commits[at]?.sha);

export const steps = (items: readonly Item[]): RebaseStep[] =>
  items.map((item) => ({
    sha: item.commit.sha,
    choice: item.choice,
    message: item.choice === 'reword' ? item.message.trim() : null,
  }));

export interface Outcome {
  sha: string;
  title: string;
  /** Cuántos commits se unen a este. */
  joined: number;
  reworded: boolean;
}

/** Cómo quedará la historia, del más antiguo al más nuevo. */
export function preview(items: readonly Item[]): Outcome[] {
  const result: Outcome[] = [];
  for (const item of items) {
    const last = result.at(-1);
    if (item.choice === 'drop') {
      continue;
    }
    if (joins(item.choice) && last) {
      last.joined += 1;
    } else {
      const reworded = item.choice === 'reword';
      result.push({
        sha: item.commit.sha,
        title: subject(reworded ? item.message : item.commit.message),
        joined: 0,
        reworded,
      });
    }
  }
  return result;
}
