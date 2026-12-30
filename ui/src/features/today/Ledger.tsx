import { useTranslation } from 'react-i18next';
import { currentFailures } from '../../app/dataState';
import { href } from '../../app/router';
import type { DataStatus } from '../../bindings/DataStatus';
import type { Priority } from '../../bindings/Priority';
import type { PriorityCount } from '../../bindings/PriorityCount';
import type { Resource } from '../../bindings/Resource';
import { Glyph } from '../../components/Icon';
import { PRIORITY_GLYPHS, PRIORITY_TONES } from './sections';
import styles from './Today.module.css';

/** De qué fuente sale cada prioridad. Los avisos de token son datos locales: nunca les faltan. */
const RESOURCE_OF: Record<Exclude<Priority, 'token'>, Resource> = {
  leakedSecret: 'secretAlerts',
  criticalAlert: 'dependabotAlerts',
  highAlert: 'dependabotAlerts',
  brokenDefaultBranch: 'runs',
  failedDeployment: 'deployments',
  greenPullRequest: 'pullRequests',
};

interface Missing {
  reason: 'noPermission' | 'failed' | 'reading' | 'unavailable';
  repos: number;
}

/** Por qué no se sabe cuántos hay; `null` si el cero es un cero. */
function missing(priority: Priority, data: DataStatus): Missing | null {
  if (priority === 'token') {
    return null;
  }
  const resource = RESOURCE_OF[priority];
  const gap = (reason: DataStatus['gaps'][number]['reason']) =>
    data.gaps.find((each) => each.resource === resource && each.reason === reason);
  const failures = currentFailures(data.sources).filter((each) =>
    each.resources.includes(resource),
  );
  const forbidden = gap('noPermission');
  if (forbidden || failures.some(({ error }) => error === 'forbidden')) {
    return { reason: 'noPermission', repos: forbidden?.repos ?? 0 };
  }
  if (failures.length > 0) {
    return { reason: 'failed', repos: 0 };
  }
  if (gap('notSynced')) {
    return { reason: 'reading', repos: 0 };
  }
  const unavailable = gap('unavailable');
  return unavailable ? { reason: 'unavailable', repos: unavailable.repos } : null;
}

/**
 * Los contadores son el filtro por prioridad, en su orden. Un cero no se enseña; si no se sabe cuántos hay, se dice por
 * qué.
 */
export function Ledger({
  totals,
  shown,
  data,
  selected,
  onSelect,
}: {
  /** Lo que hay sin filtrar. */
  totals: readonly PriorityCount[];
  /** Lo que pasa la búsqueda y la etiqueta. */
  shown: readonly PriorityCount[];
  data: DataStatus;
  selected: Priority | '';
  onSelect: (priority: Priority | '') => void;
}) {
  const { t } = useTranslation();
  return (
    <div role="group" aria-label={t('today.byPriority')}>
      <ul className={styles['entries']}>
        {totals.map(({ priority, count: total }) => {
          const count = shown.find((each) => each.priority === priority)?.count ?? 0;
          const pressed = selected === priority;
          if (count > 0 || pressed) {
            return (
              <li key={priority}>
                <button
                  type="button"
                  className={`${styles['entry']} ${styles[PRIORITY_TONES[priority]]}`}
                  aria-pressed={pressed}
                  onClick={() => onSelect(pressed ? '' : priority)}
                >
                  <Glyph name={PRIORITY_GLYPHS[priority]} />
                  <span className={styles['count']}>{count}</span>
                  <span>{t(`priority.${priority}`, { count })}</span>
                </button>
              </li>
            );
          }
          const why = total === 0 ? missing(priority, data) : null;
          if (!why) {
            return null;
          }
          return (
            <li key={priority} className={styles['zero']}>
              <Glyph name="unknown" />
              <span>{t(`priority.${priority}`, { count: 0 })}</span>
              <span>
                {why.repos > 0
                  ? t(`today.missingIn.${why.reason}`, { count: why.repos })
                  : t(`today.missing.${why.reason}`)}
              </span>
              {why.reason === 'noPermission' && (
                <a className={styles['fix']} href={href('settings')}>
                  {t('today.howToFix')}
                </a>
              )}
            </li>
          );
        })}
      </ul>
    </div>
  );
}
