/** Desde cuándo falla: las últimas ejecuciones del flujo en la misma rama, de la más antigua a la más reciente. */
import { useTranslation } from 'react-i18next';
import type { HistoryRun } from '../../bindings/HistoryRun';
import { Age } from '../../components/Age';
import { Badge } from '../../components/Badge';
import { Icon } from '../../components/Icon';
import { OpenLink } from '../../components/OpenLink';
import { ErrorState, Loading } from '../../components/States';
import { dateTime } from '../../format/format';
import { errorCode } from '../../transport/transport';
import { Section } from '../detail/parts';
import { useRunHistory } from './queries';
import styles from './Run.module.css';
import { runLabel, runTone } from './status';

function Marked({ label, run }: { label: string; run: HistoryRun }) {
  return (
    <p className={styles['line']}>
      <strong>{label}</strong>
      <Badge tone={runTone(run.status)}>{run.title}</Badge>
      <span className={styles['mono']}>{run.sha.slice(0, 7)}</span>
      <Age at={run.startedAt} />
    </p>
  );
}

export function History({ repoId, runId }: { repoId: string; runId: string }) {
  const { t, i18n } = useTranslation();
  const query = useRunHistory(repoId, runId);
  if (query.isError) {
    return <ErrorState code={errorCode(query.error)} onRetry={() => void query.refetch()} />;
  }
  if (!query.data) {
    return <Loading />;
  }
  const { runs, lastGood, firstBad, compareUrl } = query.data;
  if (runs.length === 0) {
    return null;
  }
  return (
    <Section title={t('ci.history.title')}>
      <ol className={styles['strip']} aria-label={t('ci.history.label', { count: runs.length })}>
        {[...runs].reverse().map((run) => {
          const state = t(runLabel(run.status));
          const when = run.startedAt === null ? '' : dateTime(run.startedAt, i18n.language);
          const mark =
            run.runId === firstBad?.runId
              ? t('ci.history.firstBad')
              : run.runId === lastGood?.runId
                ? t('ci.history.lastGood')
                : '';
          const text = [state, when, run.title, mark].filter(Boolean).join(', ');
          return (
            <li
              key={run.runId}
              className={styles['tick']}
              data-tone={runTone(run.status)}
              data-current={run.runId === runId || undefined}
              data-marked={mark || undefined}
              title={text}
            >
              <Icon tone={runTone(run.status)} />
              <span className="visually-hidden">{text}</span>
            </li>
          );
        })}
      </ol>
      {lastGood && <Marked label={t('ci.history.lastGood')} run={lastGood} />}
      {firstBad && <Marked label={t('ci.history.firstBad')} run={firstBad} />}
      {compareUrl && (
        <div>
          <OpenLink
            url={compareUrl}
            label={t('ci.history.compare')}
            subject={runs[0]?.title ?? ''}
          />
        </div>
      )}
    </Section>
  );
}
