/**
 * El visor de cambios (un commit o un PR dentro de la app). Se importa de aquí: el componente llega en su propio trozo
 * la primera vez que se abre.
 *
 *   <ChangesViewer load={{ key: ['git', 'commit', repoId], sha, list, read }} onClose={close} />
 *   <ChangesViewer data={changes} onClose={close} />
 *
 * Se monta para abrirlo y se desmonta al cerrar; el foco vuelve a donde estaba.
 */
import { createElement, Suspense } from 'react';
import { ready } from '../../app/ready';
import type { ChangedFile } from '../../bindings/ChangedFile';
import type { CommitDetail } from '../../bindings/CommitDetail';
import type { GitImages } from '../../bindings/GitImages';
import type { LocalCommitDetail } from '../../bindings/LocalCommitDetail';

export interface ViewerChanges {
  title: string;
  body: string;
  bodyTruncated?: boolean;
  author: string | null;
  /** En segundos. */
  date: number | null;
  /** `null`: no es un solo commit (un PR). */
  sha: string | null;
  parents: readonly string[];
  files: readonly ChangedFile[];
  additions: number;
  deletions: number;
  /** Cuántos cambian en total, si no vienen todos en `files`. */
  changedFiles?: number;
  verified: boolean | null;
  url: string | null;
  moreFiles: boolean;
  /** Es de un repositorio de este equipo: dentro de «Git local» se pueden comparar sus imágenes. */
  local?: boolean;
  /** Las dos versiones de una imagen, si quien abre el visor las sabe pedir. */
  images?: (path: string, previous: string | null) => Promise<GitImages>;
}

export interface ViewerLoad {
  /** Clave de la consulta, sin el sha: el visor lo añade. */
  key: readonly unknown[];
  /** El que se abre. */
  sha: string;
  /** La lista de la que sale, en su orden: para pasar al anterior y al siguiente. */
  list?: readonly string[];
  read: (sha: string) => Promise<ViewerChanges>;
}

export type ChangesViewerProps = { onClose: () => void } & (
  { data: ViewerChanges; load?: never } | { load: ViewerLoad; data?: never }
);

const Piece = ready<ChangesViewerProps>(
  async () => (await import('./ChangesViewer')).ChangesViewer,
);

export function ChangesViewer(props: ChangesViewerProps) {
  // Con su propio hueco: mientras llega, la pantalla de debajo no se esconde.
  return createElement(Suspense, { fallback: null }, createElement(Piece, props));
}

export function fromCommit(commit: CommitDetail): ViewerChanges {
  return { ...commit, date: commit.committedAt };
}

export function fromLocalCommit(commit: LocalCommitDetail): ViewerChanges {
  const sum = (of: 'additions' | 'deletions') =>
    commit.files.reduce((total, file) => total + file[of], 0);
  return {
    ...commit,
    additions: sum('additions'),
    deletions: sum('deletions'),
    verified: null,
    local: true,
  };
}
