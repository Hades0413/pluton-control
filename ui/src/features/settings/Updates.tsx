import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import {
  useAppInfo,
  useSettings,
  useStoreSettings,
  useStoreUpdate,
  useUpdate,
} from '../../app/queries';
import { Age } from '../../components/Age';
import { Button } from '../../components/Button';
import { Checkbox } from '../../components/Checkbox';
import { ErrorState } from '../../components/States';
import { errorCode, useTransport, type TransportErrorCode } from '../../transport/transport';
import { Release } from '../update/Release';
import styles from './Settings.module.css';

/** Versión instalada y si hay otra publicada. Solo avisa: instalar lo hace la persona. */
export function Updates() {
  const { t } = useTranslation();
  const transport = useTransport();
  const version = useAppInfo().data?.version;
  const update = useUpdate().data;
  const settings = useSettings().data;
  const storeSettings = useStoreSettings();
  const storeUpdate = useStoreUpdate();
  const [checking, setChecking] = useState(false);
  const [failure, setFailure] = useState<TransportErrorCode | null>(null);
  const result = update?.result;

  const run = (work: Promise<void>) => {
    setFailure(null);
    work.catch((error: unknown) => setFailure(errorCode(error)));
  };

  return (
    <section className={styles['section']} aria-labelledby="version">
      <h2 id="version">{t('update.title')}</h2>
      {version !== undefined && <p>{t('app.version', { version })}</p>}
      {settings && (
        <Checkbox
          label={t('update.daily')}
          checked={settings.preferences.checkUpdates}
          onChange={(value) =>
            run(transport.setPreference({ key: 'checkUpdates', value }).then(storeSettings))
          }
        />
      )}
      <p className={styles['muted']}>{t('update.about')}</p>
      <div className={styles['actions']}>
        <Button
          disabled={checking}
          onClick={() => {
            setChecking(true);
            run(
              transport
                .checkUpdate(true)
                .then(storeUpdate)
                .finally(() => setChecking(false)),
            );
          }}
        >
          {t('update.check')}
        </Button>
      </div>
      <div role="status">
        {checking && <p>{t('update.checking')}</p>}
        {!checking && !failure && result && (
          <p>
            {result.state === 'available'
              ? t('update.available', { version: result.version })
              : t(`update.result.${result.state}`)}
            {update.checkedAt !== null && (
              <>
                {' '}
                <span className={styles['muted']}>
                  {t('update.checkedAt')} <Age at={update.checkedAt} />
                </span>
              </>
            )}
          </p>
        )}
      </div>
      {result?.state === 'available' && <Release release={result} />}
      {failure && <ErrorState code={failure} />}
    </section>
  );
}
