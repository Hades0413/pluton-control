/** Piezas comunes de los contenidos del panel. */
import type { UseQueryResult } from '@tanstack/react-query';
import type { ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import { Button } from '../../components/Button';
import { Empty, ErrorState, Loading } from '../../components/States';
import { errorCode } from '../../transport/transport';
import styles from './Detail.module.css';

export function Facts({ items }: { items: readonly (readonly [string, ReactNode])[] }) {
  return (
    <dl className={styles['facts']}>
      {items.map(([name, value]) => (
        <div key={name}>
          <dt>{name}</dt>
          <dd>{value}</dd>
        </div>
      ))}
    </dl>
  );
}

export function Section({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section className={styles['section']}>
      <h3>{title}</h3>
      {children}
    </section>
  );
}

/** Texto de terceros, tal cual: sin Markdown ni HTML. */
export function Prose({ text }: { text: string }) {
  return <p className={styles['prose']}>{text}</p>;
}

/** El permiso de solo lectura que pide cada detalle. */
const PERMISSIONS = {
  dependencyAlert: 'dependabotAlerts',
  secretAlert: 'secretAlerts',
  secretCode: 'secretAlerts',
  pullRequest: 'pullRequests',
} as const;

/** Carga y fallo de un detalle. «No existe» y «falta un permiso» se dicen con lo que hay que hacer. */
export function Loaded<T>({
  query,
  kind,
  children,
}: {
  query: UseQueryResult<T>;
  kind: keyof typeof PERMISSIONS;
  children: (data: T) => ReactNode;
}) {
  const { t } = useTranslation();
  if (query.isError) {
    const code = errorCode(query.error);
    const retry = () => void query.refetch();
    if (code === 'notFound' || code === 'sourceUnavailable') {
      // GitHub responde lo mismo si no existe que si el token no llega.
      return <Empty>{t('detail.notFound')}</Empty>;
    }
    return code === 'forbidden' ? (
      <div className={styles['note']} role="alert">
        <p>{t('detail.forbidden', { permission: t(`resource.${PERMISSIONS[kind]}`) })}</p>
        <Button onClick={retry}>{t('state.retry')}</Button>
      </div>
    ) : (
      <ErrorState code={code} onRetry={retry} />
    );
  }
  return query.data === undefined ? <Loading /> : children(query.data);
}
