/** Un fallo del asistente con lo que se puede hacer: ir a Ajustes o volver a intentarlo. */
import { useTranslation } from 'react-i18next';
import { useSession } from '../../app/session';
import { Button } from '../../components/Button';
import { ErrorState } from '../../components/States';
import type { TransportErrorCode } from '../../transport/transport';
import styles from './Assistant.module.css';
import { openSettings } from './jump';

const IN_SETTINGS: readonly TransportErrorCode[] = [
  'aiDisabled',
  'aiNotConfigured',
  'aiNoKey',
  'aiKeyRejected',
  'aiForbidden',
  'aiRejected',
  'aiModelNotFound',
  'aiBudgetReached',
  'notFound',
];
const RETRY: readonly TransportErrorCode[] = [
  'aiNetwork',
  'aiServer',
  'aiInvalidResponse',
  'aiQuota',
  'aiStale',
  'network',
  'server',
  'rateLimited',
  'keyringLocked',
];

export function AiProblem({ code, onRetry }: { code: TransportErrorCode; onRetry?: () => void }) {
  const { t } = useTranslation();
  const session = useSession();
  return (
    <div className={styles['stack']}>
      {code === 'notFound' ? (
        // Lo que no se comparte se comporta como si no estuviera.
        <p className={styles['warning']} role="alert">
          {t('assistant.notShared')}
        </p>
      ) : (
        <ErrorState code={code} />
      )}
      <div className={styles['actions']}>
        {onRetry && RETRY.includes(code) && <Button onClick={onRetry}>{t('state.retry')}</Button>}
        {IN_SETTINGS.includes(code) && (
          <Button onClick={() => openSettings(session, 'assistant')}>
            {t('assistant.openSettings')}
          </Button>
        )}
      </div>
    </div>
  );
}
