import { useQueryClient } from '@tanstack/react-query';
import { useState, type SyntheticEvent } from 'react';
import { useTranslation } from 'react-i18next';
import type { ConnectedAccount } from '../../bindings/ConnectedAccount';
import { Button } from '../../components/Button';
import { Dialog, DialogActions } from '../../components/Dialog';
import { Field } from '../../components/Field';
import { OpenLink } from '../../components/OpenLink';
import { ErrorState, Loading } from '../../components/States';
import { useGithubApp } from '../../app/queries';
import type { GitHubApp } from '../../bindings/GitHubApp';
import { CodeStep } from '../github/CodeStep';
import { Installations } from '../github/Installations';
import { useDeviceFlow } from '../github/useDeviceFlow';
import { TokenOwners } from '../remote/TokenOwners';
import { errorCode, useTransport, type TransportErrorCode } from '../../transport/transport';
import styles from './Accounts.module.css';
import { Permissions } from './Permissions';
import { NEW_TOKEN_URL, RESOURCES } from './permissions';

type State =
  | { status: 'editing' | 'sending' }
  | { status: 'failed'; code: TransportErrorCode }
  | { status: 'connected'; result: ConnectedAccount };

/**
 * El token no pasa por el estado de React, la caché de consultas ni el almacenamiento: el campo no está controlado, se
 * lee al enviar y se vacía en el mismo momento.
 */
const focusOnMount = (button: HTMLButtonElement | null) => button?.focus();

/** La opción avanzada, o la única si «Conectar con GitHub» no está disponible. */
function TokenForm({ notice, onClose }: { notice: boolean; onClose: () => void }) {
  const { t } = useTranslation();
  const transport = useTransport();
  const client = useQueryClient();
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
      (result) => {
        setState({ status: 'connected', result });
        // Con otro token se puede hacer otra cosa.
        void client.invalidateQueries({ queryKey: ['remote', 'powers'] });
      },
      (error: unknown) => setState({ status: 'failed', code: errorCode(error) }),
    );
  };

  if (state.status === 'connected') {
    const missing = RESOURCES.filter((resource) => !state.result.readable.includes(resource));
    return (
      <>
        <p role="status">{t('accounts.connected', { owner: state.result.account.owner })}</p>
        {missing.length > 0 && (
          <p>
            {t('accounts.missing', {
              list: missing.map((resource) => t(`resource.${resource}`)).join(', '),
            })}
          </p>
        )}
        <TokenOwners accountId={state.result.account.id} />
        <DialogActions>
          <Button variant="primary" ref={focusOnMount} onClick={onClose}>
            {t('actions.close')}
          </Button>
        </DialogActions>
      </>
    );
  }

  return (
    <>
      {notice && <p className={styles['aside']}>{t('github.unavailable')}</p>}
      <form className={styles['form']} onSubmit={submit}>
        <Field
          label={t('accounts.owner')}
          hint={t('accounts.ownerHint')}
          name="owner"
          ref={focusInput}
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
    </>
  );
}

/**
 * El formulario aparece cuando ya se sabe qué se puede ofrecer: si llega después de abrirse el diálogo, el foco entra
 * por aquí; si ya estaba, lo pone el diálogo (`data-autofocus`).
 */
const focusInput = (input: HTMLInputElement | null) => input?.focus();

/** Con la aplicación de GitHub configurada se ofrece primero; el token queda como opción avanzada. */
function Choice({ app, onClose }: { app: GitHubApp; onClose: () => void }) {
  const { t } = useTranslation();
  const { flow, start, cancel, expire } = useDeviceFlow();
  const [method, setMethod] = useState<'choose' | 'token' | 'github'>('choose');
  // Lo que había al abrir: que la sesión cambie mientras tanto no cambia de pantalla.
  const [session] = useState(app.session);

  if (method === 'token') {
    return <TokenForm notice={false} onClose={onClose} />;
  }
  const signIn = () => {
    setMethod('github');
    start();
  };
  const token = (
    <Button
      onClick={() => {
        cancel();
        setMethod('token');
      }}
    >
      {t('github.useToken')}
    </Button>
  );

  if (method === 'choose') {
    return (
      <>
        <p>{t('github.intro')}</p>
        {session === 'expired' && (
          <p className={styles['warning']} role="alert">
            {t('github.session.expired')}
          </p>
        )}
        <div className={styles['methods']}>
          <Button
            variant="primary"
            ref={focusOnMount}
            data-autofocus
            onClick={() => (session === 'active' ? setMethod('github') : signIn())}
          >
            {t(session === 'expired' ? 'github.signInAgain' : 'github.connect')}
          </Button>
          {token}
        </div>
        <DialogActions>
          <Button onClick={onClose}>{t('actions.cancel')}</Button>
        </DialogActions>
      </>
    );
  }

  return (
    <>
      {flow.status === 'starting' && <Loading />}
      {flow.status === 'waiting' && (
        <CodeStep code={flow.code} deadline={flow.deadline} onExpire={expire} onCancel={cancel} />
      )}
      {(flow.status === 'signedIn' || (flow.status === 'idle' && session === 'active')) && (
        <Installations installUrl={app.installUrl} onSignIn={start} />
      )}
      {flow.status === 'idle' && session !== 'active' && (
        <>
          <p role="status">{t('errors.githubAppCancelled')}</p>
          <div>
            <Button variant="primary" onClick={start}>
              {t('github.newCode')}
            </Button>
          </div>
        </>
      )}
      {flow.status === 'failed' && (
        <>
          <ErrorState code={flow.code} />
          <div>
            <Button variant="primary" ref={focusOnMount} onClick={start}>
              {t('github.newCode')}
            </Button>
          </div>
        </>
      )}
      {flow.status !== 'waiting' && (
        <DialogActions>
          {token}
          <Button onClick={onClose}>{t('actions.close')}</Button>
        </DialogActions>
      )}
    </>
  );
}

export function ConnectDialog({ onClose }: { onClose: () => void }) {
  const { t } = useTranslation();
  const app = useGithubApp();
  return (
    <Dialog title={t('accounts.connect')} onClose={onClose}>
      {app.isPending ? (
        <Loading />
      ) : app.data?.configured ? (
        <Choice app={app.data} onClose={onClose} />
      ) : (
        <TokenForm notice={app.data !== undefined} onClose={onClose} />
      )}
    </Dialog>
  );
}
