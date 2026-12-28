import type { UseQueryResult } from '@tanstack/react-query';
import type { ReactNode } from 'react';
import { errorCode } from '../transport/transport';
import { ErrorState, Loading } from './States';

/** Carga y error de una consulta. Si falla un refresco, lo que había se sigue viendo junto al error. */
export function QueryView<T>({
  query,
  children,
}: {
  query: UseQueryResult<T>;
  children: (data: T) => ReactNode;
}) {
  return (
    <>
      {query.isError && (
        <ErrorState code={errorCode(query.error)} onRetry={() => void query.refetch()} />
      )}
      {query.isPending && <Loading />}
      {/* Con la configuración rota no se enseña lo anterior: podría incluir lo que se acaba de excluir. */}
      {query.data !== undefined &&
        !(query.isError && errorCode(query.error) === 'config') &&
        children(query.data)}
    </>
  );
}
