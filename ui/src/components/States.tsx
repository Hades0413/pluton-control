/** Estados comunes: cargando, vacío, error y lo que no se ha podido saber. */
import type { ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import type { Availability } from '../bindings/Availability';
import type { TransportErrorCode } from '../transport/transport';
import { Badge } from './Badge';
import { Button } from './Button';
import { Glyph, type GlyphName } from './Icon';
import styles from './States.module.css';

export function Loading() {
  const { t } = useTranslation();
  return (
    <p className={styles['loading']} role="status">
      <span>{t('state.loading')}</span>
    </p>
  );
}

/** Sin nada que enseñar: qué es, en una frase, y lo que toca hacer. */
export function Empty({
  children,
  glyph = 'search',
  action,
}: {
  children: ReactNode;
  glyph?: GlyphName;
  action?: ReactNode;
}) {
  return (
    <div className={styles['empty']}>
      <Glyph name={glyph} />
      <p>{children}</p>
      {action}
    </div>
  );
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
export function Unknown({ state }: { state: 'noPermission' | 'unavailable' | 'notSynced' }) {
  const { t } = useTranslation();
  return (
    <Badge tone={state === 'noPermission' ? 'warning' : 'neutral'}>
      {t(`availability.${state}`)}
    </Badge>
  );
}

export function Available<T>({
  value,
  children,
}: {
  value: Availability<T>;
  children: (value: T) => ReactNode;
}) {
  return value.state === 'known' ? children(value.value) : <Unknown state={value.state} />;
}
