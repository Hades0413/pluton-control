/** Las ramas por carpetas (`feature/…`, `release/…`): con menos de dos dentro no hay carpeta. */
export type RefRow<T> =
  | { kind: 'folder'; path: string; label: string; depth: number; count: number; open: boolean }
  | { kind: 'item'; item: T; depth: number; prefix: string };

export function treeRows<T>(
  items: readonly T[],
  nameOf: (item: T) => string,
  isOpen: (path: string) => boolean,
): RefRow<T>[] {
  const rows: RefRow<T>[] = [];
  const walk = (inside: readonly T[], prefix: string, depth: number) => {
    const folderOf = (item: T) => {
      const rest = nameOf(item).slice(prefix.length);
      const slash = rest.indexOf('/');
      return slash > 0 ? rest.slice(0, slash) : null;
    };
    const folders = new Map<string, T[]>();
    for (const item of inside) {
      const folder = folderOf(item);
      if (folder !== null) {
        const found = folders.get(folder);
        if (found) {
          found.push(item);
        } else {
          folders.set(folder, [item]);
        }
      }
    }
    const done = new Set<string>();
    for (const item of inside) {
      const folder = folderOf(item);
      const children = folder === null ? undefined : folders.get(folder)!;
      if (folder === null || !children || children.length < 2) {
        rows.push({ kind: 'item', item, depth, prefix });
      } else if (!done.has(folder)) {
        done.add(folder);
        const path = `${prefix}${folder}`;
        const open = isOpen(path);
        rows.push({ kind: 'folder', path, label: folder, depth, count: children.length, open });
        if (open) {
          walk(children, `${path}/`, depth + 1);
        }
      }
    }
  };
  walk(items, '', 0);
  return rows;
}
