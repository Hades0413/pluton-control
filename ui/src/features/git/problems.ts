/** Qué se hace con cada problema de git: lo que se ofrece para arreglarlo. */
import type { GitAction } from '../../bindings/GitAction';
import type { GitProblem } from '../../bindings/GitProblem';

export interface Failure {
  problem: GitProblem;
  output: string | null;
  /** Lo que se intentaba; `null` si no fue una acción. */
  action: GitAction | null;
  /** La subida de «Guardar y subir»: el commit ya está hecho. */
  saved?: boolean;
}

/** Los que se arreglan solos repitiendo. */
export const RETRY: readonly GitProblem[] = [
  'agentEmpty',
  'authFailed',
  'network',
  'timedOut',
  'locked',
  'signingFailed',
  'hookFailed',
  'changed',
  'dirtyTree',
  'ignoredFiles',
];

export const AUTHOR_COMMANDS = {
  name: 'git config --global user.name "Ada Ejemplo"',
  email: 'git config --global user.email "ada@example.org"',
} as const;
