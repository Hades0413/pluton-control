import { useTranslation } from 'react-i18next';
import { Button } from '../../components/Button';
import { OpenLink } from '../../components/OpenLink';
import styles from './Accounts.module.css';
import { Permissions } from './Permissions';
import { NEW_TOKEN_URL } from './permissions';

/** Primer uso: los tres pasos hasta ver datos. */
export function Onboarding({ onConnect }: { onConnect: () => void }) {
  const { t } = useTranslation();
  return (
    <section className={styles['guide']} aria-labelledby="onboarding">
      <h2 id="onboarding">{t('onboarding.title')}</h2>
      <p>{t('onboarding.intro')}</p>
      <ol className={styles['steps']}>
        <li>
          <p>{t('onboarding.create')}</p>
          <OpenLink
            url={NEW_TOKEN_URL}
            label={t('accounts.createToken')}
            subject={t('accounts.token')}
          />
        </li>
        <li>
          <p>{t('onboarding.permissions')}</p>
          <Permissions />
        </li>
        <li>
          <p>{t('onboarding.paste')}</p>
          <Button variant="primary" onClick={onConnect}>
            {t('accounts.connect')}
          </Button>
        </li>
      </ol>
    </section>
  );
}
