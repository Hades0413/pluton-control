/**
 * Lo que la paleta puede pedir al repositorio abierto. Solo hay uno a la vez: la pantalla se apunta y la paleta, que va
 * en otro trozo, lo llama sin conocerla.
 */
export const GIT_COMMANDS = [
  'fetch',
  'pull',
  'push',
  'branch',
  'stash',
  'stageAll',
  'undo',
  'redo',
  'review',
  'applyPatch',
  'lost',
  'shortcuts',
] as const;
export type GitCommand = (typeof GIT_COMMANDS)[number];

export interface OpenRepo {
  name: string;
  /** Lo que ahora mismo se puede pedir. */
  available: () => readonly GitCommand[];
  run: (command: GitCommand) => void;
}

let open: OpenRepo | null = null;

export const openRepo = () => open;

export function announceRepo(repo: OpenRepo): () => void {
  open = repo;
  return () => {
    if (open === repo) {
      open = null;
    }
  };
}
