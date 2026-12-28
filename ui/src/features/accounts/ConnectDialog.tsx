import { useState, type SyntheticEvent } from 'react';
import { useTranslation } from 'react-i18next';
import type { ConnectedAccount } from '../../bindings/ConnectedAccount';
import type { Resource } from '../../bindings/Resource';
import { Button } from '../../components/Button';
import { Dialog, DialogActions } from '../../components/Dialog';
import { Field } from '../../components/Field';
import { OpenLink } from '../../components/OpenLink';
import { ErrorState } from '../../components/States';
import { errorCode, useTransport, type TransportErrorCode } from '../../transport/transport';
import styles from './Accounts.module.css';
import { Permissions } from './Permissions';
import { NEW_TOKEN_URL } from './permissions';

const RESOURCES: Resource[] = [
  'repos',
  'dependabotAlerts',
  'secretAlerts',
  'pullRequests',
  'runs',
  'deployments',
];

type State =
  | { status: 'editing' | 'sending' }
  | { status: 'failed'; code: TransportErrorCode }
  | { status: 'connected'; result: ConnectedAccount };

/**
 * El token no pasa por el estado de React, la caché de consultas ni el almacenamiento: el campo no está controlado, se
 * lee al enviar y se vacía en el mismo momento.
 */
const focusOnMount = (button: HTMLButtonElement | null) => button?.focus();

export function ConnectDialog({ onClose }: { onClose: () => void }) {
  const { t } = useTranslation();
  const transport = useTransport();
  const [state, setState] = useState<State>({ status: 'editing' });

  const submit = (event: SyntheticEvent<HTMLFormElement>) => {
    event.preventDefault();
    const form = event.currentTarget;
    const owner = form.elements.namedItem('owner');
    const token = form.elements.namedItem('token');
    if (!(owner instanceof HTMLInputElement) || !(token instanceof HTMLInputElement)) {
      return;
    }
    const sent = transport.connectAccount(owner.value.trim(), token.value);
    token.value = '';
    setState({ status: 'sending' });
    sent.then(
      (result) => setState({ status: 'connected', result }),
      (error: unknown) => setState({ status: 'failed', code: errorCode(error) }),
    );
  };

  if (state.status === 'connected') {
    const missing = RESOURCES.filter((resource) => !state.result.readable.includes(resource));
    return (
      <Dialog title={t('accounts.connect')} onClose={onClose}>
        <p role="status">{t('accounts.connected', { owner: state.result.account.owner })}</p>
        {missing.length > 0 && (
          <p>
            {t('accounts.missing', {
              list: missing.map((resource) => t(`resource.${resource}`)).join(', '),
            })}
          </p>
        )}
        <DialogActions>
          <Button variant="primary" ref={focusOnMount} onClick={onClose}>
            {t('actions.close')}
          </Button>
        </DialogActions>
      </Dialog>
    );
  }

  return (
    <Dialog title={t('accounts.connect')} onClose={onClose}>
      <form className={styles['form']} onSubmit={submit}>
        <Field
          label={t('accounts.owner')}
          hint={t('accounts.ownerHint')}
          name="owner"
          data-autofocus
          required
          maxLength={39}
          autoComplete="off"
          spellCheck={false}
        />
        <Field
          label={t('accounts.token')}
          hint={t('accounts.tokenHint')}
          name="token"
          type="password"
          required
          autoComplete="off"
          spellCheck={false}
        />
        <div className={styles['help']}>
          <p>{t('accounts.permissions')}</p>
          <Permissions />
          <OpenLink
            url={NEW_TOKEN_URL}
            label={t('accounts.createToken')}
            subject={t('accounts.token')}
          />
        </div>
        {state.status === 'failed' && <ErrorState code={state.code} />}
        <DialogActions>
          <Button onClick={onClose}>{t('actions.cancel')}</Button>
          <Button type="submit" variant="primary" disabled={state.status === 'sending'}>
            {state.status === 'sending' ? t('accounts.connecting') : t('accounts.submit')}
          </Button>
        </DialogActions>
      </form>
    </Dialog>
  );
}
