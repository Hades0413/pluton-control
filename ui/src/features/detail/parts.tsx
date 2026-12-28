/** Piezas comunes de los contenidos del panel. */
import type { UseQueryResult } from '@tanstack/react-query';
import type { ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import { Empty, ErrorState, Loading } from '../../components/States';
import { errorCode } from '../../transport/transport';
import styles from './Detail.module.css';
import type { DetailResult } from './types';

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

/** Carga, fallo, sin permiso y ya no existe. */
export function Loaded<T>({
  query,
  children,
}: {
  query: UseQueryResult<DetailResult<T>>;
  children: (data: T) => ReactNode;
}) {
  const { t } = useTranslation();
  if (query.isError) {
    return <ErrorState code={errorCode(query.error)} onRetry={() => void query.refetch()} />;
  }
  if (!query.data) {
    return <Loading />;
  }
  if (query.data.state !== 'ready') {
    return <Empty>{t(`detail.${query.data.state}`)}</Empty>;
  }
  return children(query.data.data);
}
