/** Estados comunes: cargando, vacío, error, sin permiso y datos antiguos o incompletos. */
import type { ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import type { Availability } from '../bindings/Availability';
import type { DataStatus } from '../bindings/DataStatus';
import { useNow } from '../format/now';
import type { TransportErrorCode } from '../transport/transport';
import { Age } from './Age';
import { Badge } from './Badge';
import { Button } from './Button';
import styles from './States.module.css';

/** La cadencia más lenta y un margen, como `STALE_SECS` del núcleo. */
export const STALE_SECS = 65 * 60;

export function Loading() {
  const { t } = useTranslation();
  return (
    <p className={styles['muted']} role="status">
      {t('state.loading')}
    </p>
  );
}

export function Empty({ children }: { children: ReactNode }) {
  return <p className={styles['empty']}>{children}</p>;
}

export function ErrorState({ code, onRetry }: { code: TransportErrorCode; onRetry?: () => void }) {
  const { t } = useTranslation();
  return (
    <div className={styles['error']} role="alert">
      <p>{t(`errors.${code}`)}</p>
      {onRetry && <Button onClick={onRetry}>{t('state.retry')}</Button>}
    </div>
  );
}

/** «Sin permiso», «no disponible» y «sin consultar» no son un cero. */
export function Available<T>({
  value,
  children,
}: {
  value: Availability<T>;
  children: (value: T) => ReactNode;
}) {
  const { t } = useTranslation();
  switch (value.state) {
    case 'known':
      return children(value.value);
    case 'noPermission':
      return <Badge tone="warning">{t('availability.noPermission')}</Badge>;
    case 'unavailable':
      return <Badge tone="neutral">{t('availability.unavailable')}</Badge>;
    case 'notSynced':
      return <Badge tone="neutral">{t('availability.notSynced')}</Badge>;
  }
}

/** Antigüedad de la vista y, si no se puede confiar en ella, por qué. */
export function DataNotice({ data }: { data: DataStatus }) {
  const { t } = useTranslation();
  const now = useNow();
  if (data.sources.length === 0) {
    return null;
  }
  const stale = data.updatedAt !== null && now / 1000 - data.updatedAt > STALE_SECS;
  const failures = [
    ...new Set(
      data.sources.flatMap(({ lastOk, lastError }) =>
        lastError && (lastOk === null || lastError.at >= lastOk) ? [lastError.error] : [],
      ),
    ),
  ];
  return (
    <div className={styles['notice']}>
      <span>
        {t('data.updated')} <Age at={data.updatedAt} />
      </span>
      {stale && <Badge tone="warning">{t('data.stale')}</Badge>}
      {!data.complete && <Badge tone="warning">{t('data.incomplete')}</Badge>}
      {failures.map((failure) => (
        <Badge key={failure} tone="danger">
          {t(`syncError.${failure}`)}
        </Badge>
      ))}
    </div>
  );
}
