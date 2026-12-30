/** La sesión de «Conectar con GitHub» en Ajustes: cerrarla, o volver a entrar si caducó. */
import { useQueryClient } from '@tanstack/react-query';
import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useGithubApp } from '../../app/queries';
import { Button } from '../../components/Button';
import { Dialog, DialogActions } from '../../components/Dialog';
import { OpenLink } from '../../components/OpenLink';
import { ErrorState } from '../../components/States';
import { errorCode, useTransport, type TransportErrorCode } from '../../transport/transport';
import styles from './GitHub.module.css';

export const AUTHORIZATIONS_URL = 'https://github.com/settings/apps/authorizations';

export function GitHubSession({ onSignIn }: { onSignIn: () => void }) {
  const { t } = useTranslation();
  const transport = useTransport();
  const client = useQueryClient();
  const app = useGithubApp().data;
  const [asking, setAsking] = useState(false);
  const [signedOut, setSignedOut] = useState(false);
  const [failure, setFailure] = useState<TransportErrorCode | null>(null);

  if (!app?.configured || (app.session === 'none' && !signedOut)) {
    return null;
  }

  const signOut = () => {
    setAsking(false);
    setFailure(null);
    transport.signOutGithub().then(
      () => {
        setSignedOut(true);
        return client.invalidateQueries({ queryKey: ['github'] });
      },
      (error: unknown) => setFailure(errorCode(error)),
    );
  };

  return (
    <div className={styles['session']}>
      {app.session === 'active' && (
        <>
          <p>{t('github.session.active')}</p>
          <div className={styles['row']}>
            <Button onClick={() => setAsking(true)}>{t('github.session.signOut')}</Button>
          </div>
        </>
      )}
      {app.session === 'expired' && (
        <>
          <p className={styles['warning']} role="alert">
            {t('github.session.expired')}
          </p>
          <div className={styles['row']}>
            <Button variant="primary" onClick={onSignIn}>
              {t('github.signInAgain')}
            </Button>
            <Button onClick={() => setAsking(true)}>{t('github.session.signOut')}</Button>
          </div>
        </>
      )}
      {app.session === 'none' && signedOut && (
        <>
          <p role="status">{t('github.session.signedOut')}</p>
          <div className={styles['row']}>
            <OpenLink
              url={AUTHORIZATIONS_URL}
              subject="GitHub"
              label={t('github.session.manage')}
            />
          </div>
        </>
      )}
      {failure && <ErrorState code={failure} />}
      {asking && (
        <Dialog title={t('github.session.signOut')} onClose={() => setAsking(false)}>
          <p>{t('github.session.confirm')}</p>
          <p>{t('github.session.remains')}</p>
          <DialogActions>
            <Button onClick={() => setAsking(false)} data-autofocus>
              {t('actions.cancel')}
            </Button>
            <Button variant="danger" onClick={signOut}>
              {t('github.session.signOut')}
            </Button>
          </DialogActions>
        </Dialog>
      )}
    </div>
  );
}
