import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useAccounts, useAppInfo, useDataStatus } from '../../app/queries';
import type { AccessState } from '../../bindings/AccessState';
import type { Account } from '../../bindings/Account';
import { Age } from '../../components/Age';
import { Badge, type Tone } from '../../components/Badge';
import { Button } from '../../components/Button';
import { List } from '../../components/List';
import { QueryView } from '../../components/QueryView';
import { Row } from '../../components/Row';
import styles from '../../components/Row.module.css';
import { DataNotice, Empty, ErrorState } from '../../components/States';
import { errorCode, useTransport, type TransportErrorCode } from '../../transport/transport';
import { ConnectDialog } from './ConnectDialog';
import { DisconnectDialog } from './DisconnectDialog';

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
      <span>{account.owner}</span>
      <span className={styles['muted']}>{t(`ownerType.${account.ownerType}`)}</span>
    </Row>
  );
}

function SyncNow() {
  const { t } = useTranslation();
  const transport = useTransport();
  const [state, setState] = useState<'idle' | 'requested' | TransportErrorCode>('idle');
  return (
    <>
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
    </>
  );
}

export function SettingsPage() {
  const { t } = useTranslation();
  const [connecting, setConnecting] = useState(false);
  const [disconnecting, setDisconnecting] = useState<Account | null>(null);
  const info = useAppInfo();
  const status = useDataStatus();

  return (
    <>
      <section className={styles['section']} aria-labelledby="accounts">
        <h2 id="accounts">{t('accounts.title')}</h2>
        <QueryView query={useAccounts()}>
          {({ accounts }) =>
            accounts.length === 0 ? (
              <Empty>{t('accounts.none')}</Empty>
            ) : (
              <List label={t('accounts.title')} items={accounts} itemKey={(account) => account.id}>
                {(account) => <AccountRow account={account} onDisconnect={setDisconnecting} />}
              </List>
            )
          }
        </QueryView>
        <div className={styles['aside']}>
          <Button variant="primary" onClick={() => setConnecting(true)}>
            {t('accounts.connect')}
          </Button>
        </div>
      </section>
      <section className={styles['section']} aria-labelledby="sync">
        <h2 id="sync">{t('sync.title')}</h2>
        <QueryView query={status}>{(data) => <DataNotice data={data} />}</QueryView>
        <div className={styles['aside']}>
          <SyncNow />
        </div>
      </section>
      {info.data && (
        <p className={styles['muted']}>{t('app.version', { version: info.data.version })}</p>
      )}
      {connecting && <ConnectDialog onClose={() => setConnecting(false)} />}
      {disconnecting && (
        <DisconnectDialog account={disconnecting} onClose={() => setDisconnecting(null)} />
      )}
    </>
  );
}
