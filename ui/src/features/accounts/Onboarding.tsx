import { useTranslation } from 'react-i18next';
import { useGithubApp } from '../../app/queries';
import { Planet } from '../../components/Icon';
import { Explain } from '../help/Help';
import { Button } from '../../components/Button';
import { OpenLink } from '../../components/OpenLink';
import styles from './Accounts.module.css';
import { Permissions } from './Permissions';
import { NEW_TOKEN_URL } from './permissions';

/** Primer uso: los tres pasos hasta ver datos. */
export function Onboarding({ onConnect }: { onConnect: () => void }) {
  const { t } = useTranslation();
  const app = useGithubApp().data;
  return app?.configured ? (
    <section className={styles['guide']} aria-labelledby="onboarding">
      <div className={styles['welcome']}>
        <Planet />
        <h2 id="onboarding">{t('onboarding.title')}</h2>
      </div>
      <p>{t('github.onboarding')}</p>
      <div>
        <Button variant="primary" onClick={onConnect}>
          {t('accounts.connect')}
        </Button>
      </div>
    </section>
  ) : (
    <section className={styles['guide']} aria-labelledby="onboarding">
      <div className={styles['welcome']}>
        <Planet />
        <h2 id="onboarding">{t('onboarding.title')}</h2>
      </div>
      <p>{t('onboarding.intro')}</p>
      <Explain term="token" />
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
