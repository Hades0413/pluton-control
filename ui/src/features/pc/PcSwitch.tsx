/** Activar y desactivar «Mi PC», diciendo antes qué va a leer. */
import { useQueryClient } from '@tanstack/react-query';
import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useStoreSettings } from '../../app/queries';
import type { Settings } from '../../bindings/Settings';
import { Button } from '../../components/Button';
import { ErrorState } from '../../components/States';
import { errorCode, useTransport, type TransportErrorCode } from '../../transport/transport';
import styles from './Pc.module.css';

const READS = ['disks', 'memory', 'uptime', 'reboot', 'updates'] as const;

export function PcSwitch({ settings }: { settings: Settings }) {
  const { t } = useTranslation();
  const transport = useTransport();
  const store = useStoreSettings();
  const client = useQueryClient();
  const [failure, setFailure] = useState<TransportErrorCode | null>(null);
  const enabled = settings.preferences.myPc;
  return (
    <div className={styles['switch']}>
      <p>{t(enabled ? 'pc.on' : 'pc.off')}</p>
      <ul className={styles['reads']}>
        {READS.map((what) => (
          <li key={what}>{t(`pc.reads.${what}`)}</li>
        ))}
      </ul>
      <p className={styles['muted']}>{t('pc.privacy')}</p>
      <div>
        <Button
          variant={enabled ? 'secondary' : 'primary'}
          onClick={() => {
            setFailure(null);
            transport.setPreference({ key: 'myPc', value: !enabled }).then(
              (next) => {
                store(next);
                // Lo leído antes de apagarlo no se conserva.
                client.removeQueries({ queryKey: ['pc'] });
              },
              (error: unknown) => setFailure(errorCode(error)),
            );
          }}
        >
          {t(enabled ? 'pc.disable' : 'pc.enable')}
        </Button>
      </div>
      {failure && <ErrorState code={failure} />}
    </div>
  );
}
