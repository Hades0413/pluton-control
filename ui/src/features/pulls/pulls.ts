/** Cómo se reparten los PR abiertos: por lo que toca hacer y, los automáticos, por paquete. */
import type { PullItem } from '../../bindings/PullItem';
import { fold } from '../../format/text';

export type GroupKey = 'ready' | 'failing' | 'running' | 'draft' | 'noCi';

export const GROUPS: readonly GroupKey[] = ['ready', 'failing', 'running', 'draft', 'noCi'];

export function groupOf({ draft, ci }: PullItem): GroupKey {
  if (draft) {
    return 'draft';
  }
  return ci === 'passing' ? 'ready' : ci === 'failing' || ci === 'running' ? ci : 'noCi';
}

export const pullKey = ({ repo, number }: PullItem) => `${repo.id}#${number}`;

export type Author = 'all' | 'people' | 'bots';

export interface PullFilters {
  author: Author;
  repo: string;
  search: string;
}

export const NO_FILTERS: PullFilters = { author: 'all', repo: '', search: '' };

export function filterPulls(items: readonly PullItem[], { author, repo, search }: PullFilters) {
  const wanted = fold(search.trim()).replace(/^#/, '');
  return items.filter(
    (item) =>
      (author === 'all' || item.bot === (author === 'bots')) &&
      (repo === '' || item.repo.id === repo) &&
      (wanted === '' ||
        fold(
          `${item.title} ${item.number} ${item.author} ${item.repo.owner}/${item.repo.name}`,
        ).includes(wanted)),
  );
}

/** El paquete que actualiza un PR automático, según su título. */
export function packageOf({ bot, title }: PullItem): string | null {
  if (!bot) {
    return null;
  }
  const found =
    /\bbump (?:the )?(\S+) (?:from|group)\b/i.exec(title) ??
    /\bupdate (?:dependency |module )?(\S+) to\b/i.exec(title);
  return found?.[1] ?? null;
}

export type Entry =
  | { kind: 'pull'; item: PullItem }
  | { kind: 'package'; name: string; items: PullItem[]; repos: number };

/** Los que repiten paquete se juntan donde estaba el primero; uno solo se queda como fila normal. */
export function entries(items: readonly PullItem[]): Entry[] {
  const byPackage = new Map<string, PullItem[]>();
  for (const item of items) {
    const name = packageOf(item);
    if (name !== null) {
      byPackage.set(name, [...(byPackage.get(name) ?? []), item]);
    }
  }
  return items.flatMap((item): Entry[] => {
    const name = packageOf(item);
    const same = name === null ? undefined : byPackage.get(name);
    if (!same || same.length < 2) {
      return [{ kind: 'pull', item }];
    }
    return same[0] === item
      ? [
          {
            kind: 'package',
            name: name!,
            items: same,
            repos: new Set(same.map((each) => each.repo.id)).size,
          },
        ]
      : [];
  });
}
