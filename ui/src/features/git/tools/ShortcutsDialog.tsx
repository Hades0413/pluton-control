/** La hoja de atajos de «Git local» (tecla ?). */
import { useTranslation } from 'react-i18next';
import { Button } from '../../../components/Button';
import { Dialog, DialogActions } from '../../../components/Dialog';
import { SHORTCUTS } from './shortcuts';
import styles from './Tools.module.css';

export function ShortcutsDialog({ onClose }: { onClose: () => void }) {
  const { t } = useTranslation();
  return (
    <Dialog title={t('git.shortcuts.title')} onClose={onClose}>
      <dl className={styles['keys']}>
        {SHORTCUTS.map(([action, ...keys]) => (
          <div key={action}>
            <dt>
              {keys.map((key) => (
                <kbd key={key}>{t(`git.shortcuts.key.${key}`, key)}</kbd>
              ))}
            </dt>
            <dd>{t(`git.shortcuts.${action}`)}</dd>
          </div>
        ))}
      </dl>
      <DialogActions>
        <Button data-autofocus="" onClick={onClose}>
          {t('git.close')}
        </Button>
      </DialogActions>
    </Dialog>
  );
}
