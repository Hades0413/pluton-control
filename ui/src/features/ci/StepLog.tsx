import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { StepLog as Log } from '../../bindings/StepLog';
import { Button } from '../../components/Button';
import { ErrorState, Loading } from '../../components/States';
import {
  errorCode,
  useTransport,
  type StepRef,
  type TransportErrorCode,
} from '../../transport/transport';
import styles from './RunDetail.module.css';

type State =
  { status: 'closed' | 'loading' } | { status: 'read'; log: Log } | { status: TransportErrorCode };

/** El registro se pide al abrirlo y vive solo en este componente: ni caché de consultas ni disco. */
export function StepLog({ step, name }: { step: StepRef; name: string }) {
  const { t } = useTranslation();
  const transport = useTransport();
  const [state, setState] = useState<State>({ status: 'closed' });
  const open = state.status !== 'closed';

  const toggle = () => {
    if (open) {
      setState({ status: 'closed' });
      return;
    }
    setState({ status: 'loading' });
    transport.stepLog(step).then(
      (log) => setState({ status: 'read', log }),
      (error: unknown) => setState({ status: errorCode(error) }),
    );
  };

  return (
    <>
      <Button aria-expanded={open} aria-label={t('ci.logOf', { name })} onClick={toggle}>
        {t('ci.log')}
      </Button>
      {state.status === 'loading' && <Loading />}
      {state.status === 'read' &&
        (state.log.state === 'available' ? (
          <div className={styles['log']}>
            {state.log.wholeJob && <p>{t('ci.wholeJob')}</p>}
            {state.log.truncated && <p>{t('ci.truncated')}</p>}
            {/* Siempre como texto, nunca como HTML. */}
            <pre className={styles['text']} tabIndex={0} aria-label={t('ci.logOf', { name })}>
              {state.log.text}
            </pre>
          </div>
        ) : (
          <p role="status">{t(`stepLog.${state.log.state}`)}</p>
        ))}
      {state.status !== 'closed' && state.status !== 'loading' && state.status !== 'read' && (
        <ErrorState code={state.status} />
      )}
    </>
  );
}
