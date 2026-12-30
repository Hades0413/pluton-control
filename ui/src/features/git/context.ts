/** Lo que comparten las zonas de un repositorio abierto: su estado y cómo se actúa sobre él. */
import { createContext, use } from 'react';
import type { GitAction } from '../../bindings/GitAction';
import type { GitState } from '../../bindings/GitState';
import type { Ask } from './Dialogs';

export interface FileChoice {
  path: string;
  /** De dónde salen sus diferencias: un área de la carpeta o un commit. */
  source: 'unstaged' | 'staged' | { sha: string };
}

export type FileView = 'diff' | 'history' | 'blame';

export interface GitRepo {
  state: GitState;
  /** La acción en marcha; con una, las demás se bloquean. */
  running: GitAction['kind'] | null;
  act: (action: GitAction) => Promise<boolean>;
  /** Abre una confirmación o un formulario. */
  ask: (ask: Ask) => void;
  openFile: (file: FileChoice, view?: FileView) => void;
  /** Enseña un commit: lo elige y lo pone a la vista en el historial. */
  openCommit: (sha: string) => void;
}

export const GitContext = createContext<GitRepo | null>(null);

export function useGit(): GitRepo {
  const repo = use(GitContext);
  if (!repo) {
    throw new Error('GitContext is not provided');
  }
  return repo;
}
