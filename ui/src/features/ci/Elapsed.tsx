/** Lo único de la pantalla que avanza solo: se vuelve a dibujar cada segundo, y nada más. */
import { useTranslation } from 'react-i18next';
import type { Run } from '../../bindings/Run';
import { Badge } from '../../components/Badge';
import { duration } from '../../format/format';
import { useNow } from '../../format/now';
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
      {estimate !== null && estimate > 0 && (
        <progress
          className={styles['progress']}
          max={estimate}
          value={Math.min(elapsed, estimate)}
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
