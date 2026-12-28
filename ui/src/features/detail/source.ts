/** De dónde sale el detalle. Sin proveedor (`null`), el panel solo enseña lo que ya se tiene. */
import { useQuery } from '@tanstack/react-query';
import { createContext, use } from 'react';
import type { DetailResult, DetailSource } from './types';

export const DetailSourceContext = createContext<DetailSource | null>(null);

export const useDetailSource = () => use(DetailSourceContext);

export function useDetailQuery<T>(
  key: readonly (string | number)[],
  load: () => Promise<DetailResult<T>>,
) {
  // Bajo «core», como el resto: cuando el núcleo avisa de cambios, se vuelve a pedir.
  return useQuery({ queryKey: ['core', 'detail', ...key], queryFn: load });
}
