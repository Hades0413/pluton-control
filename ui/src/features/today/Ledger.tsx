import { useTranslation } from 'react-i18next';
import type { PriorityCount } from '../../bindings/PriorityCount';
import { Icon } from '../../components/Icon';
import { PRIORITY_TONES, sectionId } from './sections';
import styles from './Today.module.css';

/** El parte: las siete prioridades en su orden, siempre las mismas y con su recuento a la vista. */
export function Ledger({
  priorities,
  complete,
}: {
  priorities: readonly PriorityCount[];
  complete: boolean;
}) {
  const { t } = useTranslation();
  return (
    <nav className={styles['ledger']} aria-label={t('today.summary')}>
      <ol className={styles['entries']}>
        {priorities.map(({ priority, count }) => (
          <li key={priority}>
            {count > 0 ? (
              <button
                type="button"
                className={`${styles['entry']} ${styles[PRIORITY_TONES[priority]]}`}
                onClick={() => {
                  const heading = document.getElementById(sectionId(priority));
                  heading?.focus();
                  heading?.scrollIntoView?.({ block: 'start' });
                }}
              >
                <span className={styles['count']}>{count}</span>
                <Icon tone={PRIORITY_TONES[priority]} />
                <span>{t(`priority.${priority}`, { count })}</span>
              </button>
            ) : (
              // Sin datos completos, un cero no es un cero.
              <span className={styles['zero']}>
                <span className={styles['count']}>
                  {complete ? (
                    0
                  ) : (
                    <>
                      <span aria-hidden="true">{t('today.noFigure')}</span>
                      <span className="visually-hidden">{t('today.noData')}</span>
                    </>
                  )}
                </span>
                <Icon tone="neutral" />
                <span>{t(`priority.${priority}`, { count: 0 })}</span>
              </span>
            )}
          </li>
        ))}
      </ol>
    </nav>
  );
}
