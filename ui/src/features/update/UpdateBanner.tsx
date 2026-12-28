import { useTranslation } from 'react-i18next';
import { useUpdate } from '../../app/queries';
import { useSessionState } from '../../app/session';
import { Button } from '../../components/Button';
import { Release } from './Release';
import styles from './Update.module.css';

/** Aviso discreto de versión nueva; descartado, no vuelve en esta sesión. */
export function UpdateBanner() {
  const { t } = useTranslation();
  const result = useUpdate().data?.result;
  const [dismissed, setDismissed] = useSessionState('update.dismissed', '');
  if (result?.state !== 'available' || result.version === dismissed) {
    return null;
  }
  return (
    <div className={styles['banner']}>
      <p role="status">{t('update.available', { version: result.version })}</p>
      <Release release={result} />
      <div className={styles['actions']}>
        <Button
          onClick={() => {
            setDismissed(result.version);
            // El aviso desaparece: el foco va al título de la página.
            document.querySelector('h1')?.focus();
          }}
        >
          {t('update.dismiss')}
        </Button>
      </div>
    </div>
  );
}
