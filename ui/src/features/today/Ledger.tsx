import { useTranslation } from 'react-i18next';
import type { PriorityCount } from '../../bindings/PriorityCount';
import { Glyph } from '../../components/Icon';
import { PRIORITY_GLYPHS, PRIORITY_TONES, sectionId } from './sections';
import styles from './Today.module.css';

/** Atajos a cada prioridad, en su orden. Un cero no se enseña; sin datos completos, se dice que no se sabe. */
export function Ledger({
  priorities,
  complete,
}: {
  priorities: readonly PriorityCount[];
  complete: boolean;
}) {
  const { t } = useTranslation();
  return (
    <nav aria-label={t('today.summary')}>
      <ol className={styles['entries']}>
        {priorities.map(({ priority, count }) =>
          count > 0 ? (
            <li key={priority}>
              <button
                type="button"
                className={`${styles['entry']} ${styles[PRIORITY_TONES[priority]]}`}
                onClick={() => {
                  const heading = document.getElementById(sectionId(priority));
                  heading?.focus();
                  heading?.scrollIntoView?.({ block: 'start' });
                }}
              >
                <Glyph name={PRIORITY_GLYPHS[priority]} />
                <span className={styles['count']}>{count}</span>
                <span>{t(`priority.${priority}`, { count })}</span>
              </button>
            </li>
          ) : complete ? null : (
            <li key={priority} className={styles['zero']}>
              <Glyph name="unknown" />
              <span>{t(`priority.${priority}`, { count: 0 })}</span>
              <span>{t('today.noData')}</span>
            </li>
          ),
        )}
      </ol>
    </nav>
  );
}
