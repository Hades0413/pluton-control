import { useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useAccounts, useAppInfo, useDataStatus } from '../../app/queries';
import type { AccessState } from '../../bindings/AccessState';
import type { Account } from '../../bindings/Account';
import { Age } from '../../components/Age';
import { Badge, type Tone } from '../../components/Badge';
import { Button } from '../../components/Button';
import { List } from '../../components/List';
import { OpenLink } from '../../components/OpenLink';
import { QueryView } from '../../components/QueryView';
import { Row } from '../../components/Row';
import { Empty, ErrorState } from '../../components/States';
import { errorCode, useTransport, type TransportErrorCode } from '../../transport/transport';
import { ConnectDialog } from '../accounts/ConnectDialog';
import { NEW_TOKEN_URL } from '../accounts/permissions';
import { DisconnectDialog } from './DisconnectDialog';
import styles from './Settings.module.css';
import { Sources } from './Sources';

const ACCESS_TONES: Record<AccessState, Tone> = {
  granted: 'ok',
  pendingApproval: 'warning',
  unauthorized: 'danger',
  keyringLocked: 'warning',
};

function AccountRow({
  account,
  onDisconnect,
}: {
  account: Account;
  onDisconnect: (account: Account) => void;
}) {
  const { t } = useTranslation();
  return (
    <Row
      aside={
        <>
          <Badge tone={ACCESS_TONES[account.access]}>{t(`access.${account.access}`)}</Badge>
          {account.expiresAt !== null && (
            <span className={styles['muted']}>
              {t('accounts.expires')} <Age at={account.expiresAt} />
            </span>
          )}
          {(account.access === 'pendingApproval' || account.access === 'unauthorized') && (
            <OpenLink
              url={NEW_TOKEN_URL}
              label={t('accounts.createToken')}
              subject={account.owner}
            />
          )}
          <Button
            variant="danger"
            aria-label={t('accounts.disconnectOf', { owner: account.owner })}
            onClick={() => onDisconnect(account)}
          >
            {t('accounts.disconnect')}
          </Button>
        </>
      }
    >
      <span className={styles['name']}>{account.owner}</span>
      <span className={styles['muted']}>{t(`ownerType.${account.ownerType}`)}</span>
      {account.access !== 'granted' && <span>{t(`accessAdvice.${account.access}`)}</span>}
    </Row>
  );
}

function SyncNow() {
  const { t } = useTranslation();
  const transport = useTransport();
  const [state, setState] = useState<'idle' | 'requested' | TransportErrorCode>('idle');
  return (
    <div className={styles['actions']}>
      <Button
        onClick={() => {
          transport.syncNow().then(
            () => setState('requested'),
            (error: unknown) => setState(errorCode(error)),
          );
        }}
      >
        {t('sync.now')}
      </Button>
      {state === 'requested' && <p role="status">{t('sync.requested')}</p>}
      {state !== 'idle' && state !== 'requested' && <ErrorState code={state} />}
    </div>
  );
}

export function SettingsPage() {
  const { t } = useTranslation();
  const [connecting, setConnecting] = useState(false);
  const [disconnecting, setDisconnecting] = useState<Account | null>(null);
  const heading = useRef<HTMLHeadingElement>(null);
  const info = useAppInfo();
  const accounts = useAccounts();
  const status = useDataStatus();

  return (
    <>
      <section className={styles['section']} aria-labelledby="accounts">
        <h2 id="accounts" ref={heading} tabIndex={-1}>
          {t('accounts.title')}
        </h2>
        <QueryView query={accounts}>
          {({ accounts: all }) =>
            all.length === 0 ? (
              <Empty>{t('accounts.none')}</Empty>
            ) : (
              <List
                id="accounts"
                label={t('accounts.title')}
                items={all}
                itemKey={(account) => account.id}
              >
                {(account) => <AccountRow account={account} onDisconnect={setDisconnecting} />}
              </List>
            )
          }
        </QueryView>
        <div className={styles['actions']}>
          <Button variant="primary" onClick={() => setConnecting(true)}>
            {t('accounts.connect')}
          </Button>
        </div>
      </section>
      {/* Aquí entre cuentas y datos irán las preferencias de apariencia y arranque. */}
      <section className={styles['section']} aria-labelledby="sync">
        <h2 id="sync">{t('sync.title')}</h2>
        <QueryView query={status}>
          {(data) => <Sources data={data} accounts={accounts.data?.accounts ?? []} />}
        </QueryView>
        <SyncNow />
      </section>
      {info.data && (
        <p className={styles['muted']}>{t('app.version', { version: info.data.version })}</p>
      )}
      {connecting && <ConnectDialog onClose={() => setConnecting(false)} />}
      {disconnecting && (
        <DisconnectDialog
          account={disconnecting}
          onClose={(removed) => {
            setDisconnecting(null);
            // La fila de la cuenta desaparece: el foco va al título de la sección.
            if (removed) {
              requestAnimationFrame(() => heading.current?.focus());
            }
          }}
        />
      )}
    </>
  );
}
