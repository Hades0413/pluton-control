/** Por qué no se puede actuar en un repositorio y qué hacer; nada si se puede. */
import { useTranslation } from 'react-i18next';
import { href } from '../../app/router';
import type { RemotePowers } from '../../bindings/RemotePowers';
import styles from './Remote.module.css';

export function Limits({ powers }: { powers: RemotePowers }) {
  const { t } = useTranslation();
  if (powers.labelLocked) {
    return (
      <p className={styles['note']}>
        {t('remote.labelLocked')} <a href={href('settings')}>{t('remote.changeToken')}</a>
      </p>
    );
  }
  if (powers.token === 'no') {
    return (
      <p className={styles['note']}>
        {t('remote.readOnlyToken')} <a href={href('settings')}>{t('remote.changeToken')}</a>
      </p>
    );
  }
  return powers.push ? null : <p className={styles['note']}>{t('remote.noPush')}</p>;
}
