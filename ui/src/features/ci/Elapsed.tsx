/** Lo único de la pantalla que avanza solo: se vuelve a dibujar cada segundo, y nada más. */
import { useTranslation } from 'react-i18next';
import type { Run } from '../../bindings/Run';
import { Badge } from '../../components/Badge';
import { duration } from '../../format/format';
import { useNow } from '../../format/now';
import { STUCK_SECS } from './groups';
import styles from './Run.module.css';

const TICK_MS = 1000;

/** `readAt`: cuándo calculó el núcleo `elapsedSecs`. */
export function Elapsed({ run, readAt }: { run: Run; readAt: number }) {
  const { t, i18n } = useTranslation();
  const now = Math.floor(useNow(TICK_MS) / 1000);
  if (run.elapsedSecs === null) {
    return null;
  }
  const elapsed = run.elapsedSecs + Math.max(0, now - readAt);
  const long = run.longRunningAfter !== null && now >= run.longRunningAfter;
  const estimate = run.estimatedSecs;
  const { state } = run.status;
  // En cola no avanza nada: ni barra ni estimación, sino lo que puede estar pasando.
  if ((state === 'queued' || state === 'waiting') && elapsed >= STUCK_SECS) {
    return (
      <p className={styles['timing']}>
        <Badge tone="warning">
          {t(`ci.stuck.${state}`, { time: duration(elapsed, i18n.language) })}
        </Badge>
      </p>
    );
  }
  return (
    <p className={styles['timing']}>
      <span className={styles['figures']}>
        {t('ci.elapsed', { time: duration(elapsed, i18n.language) })}
        {', '}
        {estimate === null
          ? t('ci.noEstimate')
          : t(elapsed > estimate ? 'ci.pastEstimate' : 'ci.estimated', {
              time: duration(estimate, i18n.language),
            })}
      </span>
      {/* Pasado lo estimado, una barra llena parecería «casi hecho». */}
      {state === 'inProgress' && estimate !== null && elapsed < estimate && (
        <progress
          className={styles['progress']}
          max={estimate}
          value={elapsed}
          aria-label={t('ci.progress', { name: run.workflow })}
        />
      )}
      {(long || run.longRunning) && <Badge tone="warning">{t('ci.longRunning')}</Badge>}
    </p>
  );
}

/** Lo que lleva o lo que duró un paso o un trabajo. */
export function Took({ from, to }: { from: number | null; to: number | null }) {
  if (from === null) {
    return null;
  }
  return to === null ? <Running from={from} /> : <Duration secs={to - from} />;
}

function Running({ from }: { from: number }) {
  const now = Math.floor(useNow(TICK_MS) / 1000);
  return <Duration secs={now - from} />;
}

function Duration({ secs }: { secs: number }) {
  const { i18n } = useTranslation();
  return <span className={styles['muted']}>{duration(secs, i18n.language)}</span>;
}
