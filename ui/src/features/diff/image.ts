/** Comparar imágenes: se importa de aquí y el componente llega en su trozo cuando hay una que enseñar. */
import { createElement, Suspense } from 'react';
import { ready } from '../../app/ready';
import type { GitImages } from '../../bindings/GitImages';

/** Las que sabe enviar el núcleo y decodificar la ventana. */
export const isImage = (path: string) => /\.(png|jpe?g|gif|webp)$/i.test(path);

export interface ImageDiffProps {
  path: string;
  /** Clave de la consulta: se piden al pintarse, no antes. */
  queryKey: readonly unknown[];
  load: () => Promise<GitImages>;
}

const Piece = ready<ImageDiffProps>(async () => (await import('./ImageDiff')).ImageDiff);

export function ImageDiff(props: ImageDiffProps) {
  return createElement(Suspense, { fallback: null }, createElement(Piece, props));
}
