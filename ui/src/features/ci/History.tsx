/** Desde cuándo falla: las últimas ejecuciones del flujo en la misma rama, de la más antigua a la más reciente. */
import { useTranslation } from 'react-i18next';
import type { HistoryRun } from '../../bindings/HistoryRun';
import type { RunHistory } from '../../bindings/RunHistory';
import { Age } from '../../components/Age';
import { Badge } from '../../components/Badge';
import { Icon } from '../../components/Icon';
import { OpenLink } from '../../components/OpenLink';
import { ErrorState, Loading } from '../../components/States';
import { dateTime } from '../../format/format';
import { errorCode } from '../../transport/transport';
import { Facts, Section } from '../detail/parts';
import { useRunHistory } from './queries';
import styles from './RunDetail.module.css';
import { runLabel, runTone } from './status';

function Strip({
  runs,
  runId,
  lastGood,
  firstBad,
}: Pick<RunHistory, 'runs' | 'lastGood' | 'firstBad'> & { runId: string }) {
  const { t, i18n } = useTranslation();
  // Una marca de cada clase, para saber qué significan.
  const kinds = new Map(runs.map((run) => [runLabel(run.status), runTone(run.status)]));
  return (
    <>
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
      <p className={styles['ends']} aria-hidden="true">
        <span>← {t('ci.history.older')}</span>
        <span>{t('ci.history.newer')} →</span>
      </p>
      <ul className={styles['key']} aria-label={t('ci.history.key')}>
        {[...kinds].map(([label, tone]) => (
          <li key={label}>
            <Badge tone={tone}>{t(label)}</Badge>
          </li>
        ))}
      </ul>
    </>
  );
}

const marked = (run: HistoryRun) => (
  <span className={styles['marked']}>
    <span>{run.title}</span>
    <code className={styles['mono']}>{run.sha.slice(0, 7)}</code>
    <Age at={run.startedAt} variant="full" />
  </span>
);

export function History({ repoId, runId }: { repoId: string; runId: string }) {
  const { t } = useTranslation();
  const query = useRunHistory(repoId, runId);
  if (query.isError) {
    return <ErrorState code={errorCode(query.error)} onRetry={() => void query.refetch()} />;
  }
  if (!query.data) {
    return <Loading />;
  }
  const { runs, lastGood, firstBad, compareUrl } = query.data;
  const [only] = runs;
  if (!only) {
    return null;
  }
  return (
    <Section title={t('ci.history.title')}>
      {runs.length === 1 ? (
        <p>
          {t('ci.history.only', { state: t(runLabel(only.status)).toLowerCase() })}{' '}
          <Age at={only.startedAt} variant="full" />
        </p>
      ) : (
        <>
          <Strip runs={runs} runId={runId} lastGood={lastGood} firstBad={firstBad} />
          {(lastGood || firstBad) && (
            <Facts
              items={[
                ...(lastGood ? ([[t('ci.history.lastGood'), marked(lastGood)]] as const) : []),
                ...(firstBad ? ([[t('ci.history.firstBad'), marked(firstBad)]] as const) : []),
              ]}
            />
          )}
        </>
      )}
      {compareUrl && (
        <div className={styles['action']}>
          <OpenLink url={compareUrl} label={t('ci.history.compare')} subject={only.title} />
        </div>
      )}
    </Section>
  );
}
