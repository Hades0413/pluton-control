/** Lo que comparten las zonas de un repositorio abierto: su estado y cómo se actúa sobre él. */
import { createContext, use } from 'react';
import type { GitAction } from '../../bindings/GitAction';
import type { GitState } from '../../bindings/GitState';
import type { Ask } from './Dialogs';
import type { Running } from './tools/useActions';

export interface FileChoice {
  path: string;
  /** De dónde salen sus diferencias: un área de la carpeta o un commit. */
  source: 'unstaged' | 'staged' | { sha: string };
}

export type FileView = 'diff' | 'history' | 'blame';

export interface GitRepo {
  state: GitState;
  /** La acción en marcha; con una, las demás se bloquean. */
  running: Running | null;
  act: (action: GitAction, anyway?: boolean) => Promise<boolean>;
  /** Guardar y, si ha salido bien, subir. */
  commitAndPush: (commit: GitAction) => Promise<void>;
  /** La revisión de seguridad, en el centro. */
  openReview: () => void;
  /** Abre una confirmación o un formulario. */
  ask: (ask: Ask) => void;
  openFile: (file: FileChoice, view?: FileView) => void;
  /** Enseña un commit: lo elige y lo pone a la vista en el historial. */
  openCommit: (sha: string) => void;
  /** Ordenar a mano los commits que hay por encima de `base`. */
  openRebase: (base: string) => void;
  /** Arreglar por trozos un archivo en conflicto. */
  openConflict: (path: string) => void;
  /** Dos commits, o uno con la carpeta (`to` null). */
  openCompare: (from: string, to: string | null) => void;
  /** Deja `sha` como primer lado: el siguiente que se elija en el historial es el otro. */
  compareFrom: (sha: string) => void;
  /** Crea otra carpeta de trabajo con esa rama. */
  addWorktree: (branch: string) => Promise<boolean>;
  /** Elegir un parche y poner sus cambios en la carpeta. */
  applyPatch: () => Promise<void>;
  /** Lo anuncia junto al título, también a los lectores de pantalla. */
  say: (message: string) => void;
}

export const GitContext = createContext<GitRepo | null>(null);

export function useGit(): GitRepo {
  const repo = use(GitContext);
  if (!repo) {
    throw new Error('GitContext is not provided');
  }
  return repo;
}
