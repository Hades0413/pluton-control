/** El árbol de archivos: las cadenas de carpetas con un solo hijo van juntas (`src/main/java`). */
export interface Folder {
  kind: 'folder';
  /** Lo que se lee: puede ser varias carpetas. */
  name: string;
  path: string;
  children: Node[];
}
export interface Leaf {
  kind: 'file';
  name: string;
  /** Su posición en la lista de archivos. */
  index: number;
}
export type Node = Folder | Leaf;

export function buildTree(paths: readonly string[]): Node[] {
  const root: Folder = { kind: 'folder', name: '', path: '', children: [] };
  const folders = new Map<string, Folder>([['', root]]);
  paths.forEach((full, index) => {
    const parts = full.split('/');
    const name = parts.pop()!;
    let parent = root;
    let path = '';
    for (const part of parts) {
      path = path ? `${path}/${part}` : part;
      let folder = folders.get(path);
      if (!folder) {
        folder = { kind: 'folder', name: part, path, children: [] };
        folders.set(path, folder);
        parent.children.push(folder);
      }
      parent = folder;
    }
    parent.children.push({ kind: 'file', name, index });
  });
  return tidy(root.children);
}

/** Junta las cadenas y pone las carpetas antes que los archivos, cada grupo por nombre. */
function tidy(nodes: Node[]): Node[] {
  return nodes
    .map((node): Node => {
      if (node.kind === 'file') {
        return node;
      }
      let { name, path, children } = node;
      while (children.length === 1 && children[0]!.kind === 'folder') {
        const only = children[0] as Folder;
        name = `${name}/${only.name}`;
        path = only.path;
        children = only.children;
      }
      return { kind: 'folder', name, path, children: tidy(children) };
    })
    .sort((a, b) =>
      a.kind === b.kind ? a.name.localeCompare(b.name) : a.kind === 'folder' ? -1 : 1,
    );
}

/** El orden en que se leen en el árbol: así se pintan también a la derecha. */
export function treeOrder(nodes: readonly Node[]): number[] {
  return nodes.flatMap((node) => (node.kind === 'file' ? [node.index] : treeOrder(node.children)));
}
