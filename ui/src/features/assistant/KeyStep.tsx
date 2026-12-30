/**
 * La clave no pasa por el estado de React, la caché de consultas ni el almacenamiento: el campo no está controlado, se
 * lee al enviar y se vacía en el mismo momento. Guardada, no se vuelve a enseñar.
 */
import { useState, type SyntheticEvent } from 'react';
import { useTranslation } from 'react-i18next';
import { useRefreshCore } from '../../app/queries';
import type { Assistant } from '../../bindings/Assistant';
import { Button } from '../../components/Button';
import { Dialog, DialogActions } from '../../components/Dialog';
import { Field } from '../../components/Field';
import { ErrorState } from '../../components/States';
import { errorCode, useTransport, type TransportErrorCode } from '../../transport/transport';
import styles from './Assistant.module.css';

export function KeyStep({ assistant }: { assistant: Assistant }) {
  const { t } = useTranslation();
  const transport = useTransport();
  const refresh = useRefreshCore();
  const [busy, setBusy] = useState(false);
  const [done, setDone] = useState<'saved' | 'deleted' | null>(null);
  const [failure, setFailure] = useState<TransportErrorCode | null>(null);
  const [asking, setAsking] = useState(false);
  const { origin, host, hasKey, local } = assistant;

  const run = (sent: Promise<void>, result: 'saved' | 'deleted') => {
    setBusy(true);
    setDone(null);
    setFailure(null);
    sent
      .then(
        () => setDone(result),
        (error: unknown) => setFailure(errorCode(error)),
      )
      .then(() => refresh('assistant'))
      .catch((error: unknown) => setFailure(errorCode(error)))
      .finally(() => setBusy(false));
  };

  const submit = (event: SyntheticEvent<HTMLFormElement>) => {
    event.preventDefault();
    const field = event.currentTarget.elements.namedItem('key');
    if (!(field instanceof HTMLInputElement) || origin === null || field.value.trim() === '') {
      return;
    }
    const sent = transport.setAiKey(field.value, origin);
    field.value = '';
    run(sent, 'saved');
  };

  if (host === null) {
    return <p className={styles['muted']}>{t('assistant.key.first')}</p>;
  }
  return (
    <>
      <p>{t(local ? 'assistant.key.localHelp' : 'assistant.key.help', { host })}</p>
      {hasKey && <p className={styles['ok']}>{t('assistant.key.stored', { host })}</p>}
      <form className={styles['stack']} onSubmit={submit}>
        <Field
          label={t(hasKey ? 'assistant.key.replace' : 'assistant.key.label')}
          hint={t('assistant.key.hint')}
          name="key"
          type="password"
          required
          maxLength={512}
          autoComplete="off"
          spellCheck={false}
        />
        <div className={styles['actions']}>
          <Button type="submit" disabled={busy}>
            {t('assistant.key.save')}
          </Button>
          {hasKey && (
            <Button variant="danger" disabled={busy} onClick={() => setAsking(true)}>
              {t('assistant.key.delete')}
            </Button>
          )}
        </div>
      </form>
      <p className={styles['muted']} role="status">
        {done && t(`assistant.key.${done}`)}
      </p>
      {failure && <ErrorState code={failure} />}
      {asking && (
        <Dialog title={t('assistant.key.delete')} onClose={() => setAsking(false)}>
          <p>{t('assistant.key.deleteConfirm', { host })}</p>
          <DialogActions>
            <Button onClick={() => setAsking(false)} data-autofocus>
              {t('actions.cancel')}
            </Button>
            <Button
              variant="danger"
              onClick={() => {
                setAsking(false);
                run(transport.deleteAiKey(), 'deleted');
              }}
            >
              {t('assistant.key.delete')}
            </Button>
          </DialogActions>
        </Dialog>
      )}
    </>
  );
}
