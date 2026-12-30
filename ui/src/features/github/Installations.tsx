/** Dónde está instalada la aplicación, para conectar cada propietario con la sesión. */
import { useQuery } from '@tanstack/react-query';
import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useAccounts } from '../../app/queries';
import type { ConnectedAccount } from '../../bindings/ConnectedAccount';
import type { GitHubInstallation } from '../../bindings/GitHubInstallation';
import type { Resource } from '../../bindings/Resource';
import { Badge } from '../../components/Badge';
import { Button } from '../../components/Button';
import { DisclosureButton } from '../../components/Disclosure';
import { OpenLink } from '../../components/OpenLink';
import { ErrorState, Loading } from '../../components/States';
import { errorCode, useTransport, type TransportErrorCode } from '../../transport/transport';
import { RESOURCES } from '../accounts/permissions';
import styles from './GitHub.module.css';

type Connecting =
  | { status: 'idle' | 'sending' }
  | { status: 'connected'; result: ConnectedAccount }
  | { status: 'failed'; code: TransportErrorCode };

function Installation({ found, known }: { found: GitHubInstallation; known: boolean }) {
  const { t } = useTranslation();
  const transport = useTransport();
  const [state, setState] = useState<Connecting>({ status: 'idle' });
  const [open, setOpen] = useState(false);
  const { owner, repos, suspended } = found;
  const missing =
    state.status === 'connected'
      ? RESOURCES.filter((resource: Resource) => !state.result.readable.includes(resource))
      : [];

  const connect = () => {
    if (state.status === 'sending') {
      return;
    }
    setState({ status: 'sending' });
    transport.connectWithGithub(owner).then(
      (result) => setState({ status: 'connected', result }),
      (error: unknown) => setState({ status: 'failed', code: errorCode(error) }),
    );
  };

  return (
    <li className={styles['installation']}>
      <div className={styles['row']}>
        <strong>{owner}</strong>
        <span className={styles['muted']}>{t(`ownerType.${found.ownerType}`)}</span>
        {suspended && <Badge tone="warning">{t('github.installations.suspended')}</Badge>}
        {known && state.status !== 'connected' && (
          <Badge tone="neutral">{t('github.installations.already')}</Badge>
        )}
      </div>
      {suspended ? (
        <p>{t('github.installations.suspendedHelp')}</p>
      ) : (
        <>
          {repos.length === 0 ? (
            <p className={styles['muted']}>{t('github.installations.noRepos')}</p>
          ) : (
            <div>
              <DisclosureButton open={open} onClick={() => setOpen(!open)}>
                {t('github.installations.repos', { count: repos.length })}
                {found.allRepositories && ` ${t('github.installations.all')}`}
              </DisclosureButton>
              {open && (
                <ul className={styles['repos']}>
                  {repos.map((repo) => (
                    <li key={repo}>{repo}</li>
                  ))}
                </ul>
              )}
            </div>
          )}
          {state.status !== 'connected' && (
            <div>
              <Button
                variant={known ? 'secondary' : 'primary'}
                aria-disabled={state.status === 'sending' || undefined}
                aria-label={t(
                  known ? 'github.installations.useOf' : 'github.installations.connectOf',
                  {
                    owner,
                  },
                )}
                onClick={connect}
              >
                {state.status === 'sending'
                  ? t('accounts.connecting')
                  : t(known ? 'github.installations.use' : 'github.installations.connect')}
              </Button>
            </div>
          )}
        </>
      )}
      <div role="status">
        {state.status === 'connected' && (
          <>
            <p className={styles['ok']}>{t('accounts.connected', { owner })}</p>
            {missing.length > 0 && (
              <p>
                {t('accounts.missing', {
                  list: missing.map((resource) => t(`resource.${resource}`)).join(', '),
                })}
              </p>
            )}
          </>
        )}
      </div>
      {state.status === 'failed' && <ErrorState code={state.code} />}
    </li>
  );
}

export function Installations({
  installUrl,
  onSignIn,
}: {
  installUrl: string | null;
  onSignIn: () => void;
}) {
  const { t } = useTranslation();
  const transport = useTransport();
  const accounts = useAccounts().data?.accounts ?? [];
  const query = useQuery({
    queryKey: ['github', 'installations'],
    queryFn: () => transport.githubInstallations(),
    staleTime: 0,
  });
  const code = query.isError ? errorCode(query.error) : null;
  const dead = code === 'missingToken' || code === 'unauthorized' || code === 'githubAppRejected';

  if (query.isPending) {
    return <Loading />;
  }
  if (query.isError) {
    return (
      <>
        <ErrorState code={code!} onRetry={() => void query.refetch()} />
        {dead && (
          <div>
            <Button variant="primary" onClick={onSignIn}>
              {t('github.signInAgain')}
            </Button>
          </div>
        )}
      </>
    );
  }
  return (
    <>
      {query.data.length === 0 ? (
        <p>{t('github.installations.none')}</p>
      ) : (
        <>
          <p>{t('github.installations.help')}</p>
          <ul className={styles['installations']}>
            {query.data.map((found) => (
              <Installation
                key={found.owner}
                found={found}
                known={accounts.some(
                  (account) => account.owner.toLowerCase() === found.owner.toLowerCase(),
                )}
              />
            ))}
          </ul>
        </>
      )}
      <div className={styles['row']}>
        {installUrl !== null && (
          <OpenLink
            url={installUrl}
            subject={t('github.installations.app')}
            label={t('github.installations.install')}
          />
        )}
        <Button onClick={() => void query.refetch()}>{t('github.installations.refresh')}</Button>
      </div>
      {installUrl === null && <p className={styles['muted']}>{t('github.installations.noUrl')}</p>}
    </>
  );
}
