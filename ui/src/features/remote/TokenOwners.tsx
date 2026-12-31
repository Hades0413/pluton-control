/** Un solo token clásico llega a la persona y a sus organizaciones: se conectan de aquí, sin volver a pegarlo. */
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Button } from '../../components/Button';
import { ErrorState } from '../../components/States';
import { errorCode, useTransport, type TransportErrorCode } from '../../transport/transport';
import { POWERS_KEY } from './remote';
import styles from './Remote.module.css';

export function TokenOwners({ accountId }: { accountId: string }) {
  const { t } = useTranslation();
  const transport = useTransport();
  const client = useQueryClient();
  const [connected, setConnected] = useState<readonly string[]>([]);
  const [sending, setSending] = useState<string | null>(null);
  const [failure, setFailure] = useState<TransportErrorCode | null>(null);
  const owners = useQuery({
    queryKey: ['remote', 'owners', accountId],
    queryFn: () => transport.tokenOwners(accountId),
    gcTime: 0,
  });
  if (!owners.data || owners.data.length === 0) {
    return null;
  }
  const connect = (owner: string) => {
    setSending(owner);
    setFailure(null);
    transport
      .connectSameToken(accountId, owner)
      .then(
        () => {
          setConnected((before) => [...before, owner]);
          void client.invalidateQueries({ queryKey: ['core', 'accounts'] });
          void client.invalidateQueries({ queryKey: POWERS_KEY });
        },
        (error: unknown) => setFailure(errorCode(error)),
      )
      .finally(() => setSending(null));
  };
  return (
    <div className={styles['box']}>
      <p>{t('remote.owners.about')}</p>
      <div className={styles['buttons']}>
        {owners.data.map((owner) => (
          <Button
            key={owner}
            disabled={sending !== null || connected.includes(owner)}
            onClick={() => connect(owner)}
          >
            {t(connected.includes(owner) ? 'remote.owners.done' : 'remote.owners.connect', {
              owner,
            })}
          </Button>
        ))}
      </div>
      {failure && <ErrorState code={failure} />}
    </div>
  );
}
