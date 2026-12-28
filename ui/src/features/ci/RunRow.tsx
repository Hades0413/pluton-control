import { useTranslation } from 'react-i18next';
import type { CiRun } from '../../bindings/CiRun';
import type { Job } from '../../bindings/Job';
import { Age } from '../../components/Age';
import { Badge } from '../../components/Badge';
import { RowButton } from '../../components/RowButton';
import { duration } from '../../format/format';
import { Elapsed } from './Elapsed';
import styles from './Run.module.css';
import { runLabel, runTone } from './status';

/** Dónde corre y por qué paso va, según los trabajos en marcha. */
function Where({ jobs }: { jobs: readonly Job[] }) {
  const { t } = useTranslation();
  const running = jobs.filter((job) => job.status.state === 'inProgress');
  const shown = running.length > 0 ? running : jobs;
  if (shown.length === 0) {
    return <p className={styles['muted']}>{t('ci.noRunner')}</p>;
  }
  return (
    <ul className={styles['where']}>
      {shown.map((job) => {
        const step = job.steps.find((each) => each.number === job.currentStep);
        return (
          <li key={job.id} className={styles['line']}>
            <span>{[t(`runner.${job.origin}`), job.runner].filter(Boolean).join(': ')}</span>
            <span className={styles['muted']}>
              {job.name}
              {step &&
                `, ${t('ci.step', { number: step.number, total: job.steps.length, step: step.name })}`}
            </span>
          </li>
        );
      })}
    </ul>
  );
}

export const runKey = (runId: string) => `run:${runId}`;

export function RunRow({
  item,
  readAt,
  selected,
  onOpen,
}: {
  item: CiRun;
  readAt: number;
  selected: boolean;
  onOpen: () => void;
}) {
  const { t, i18n } = useTranslation();
  const { run, repo, jobs } = item;
  const finished = run.status.state === 'completed';

  return (
    <div className={styles['run']} data-clickable="" data-selected={selected ? '' : undefined}>
      <div className={styles['summary']}>
        <div className={styles['facts']}>
          <RowButton rowKey={runKey(run.id)} selected={selected} onOpen={onOpen}>
            <span className={styles['line']}>
              <Badge tone={runTone(run.status)}>{t(runLabel(run.status))}</Badge>
              <span className={styles['title']}>{run.workflow}</span>
              <span>{`${repo.owner}/${repo.name}`}</span>
            </span>
          </RowButton>
          <p className={styles['line']}>
            <span className={styles['mono']}>{run.branch}</span>
            <span className={styles['mono']}>{run.sha.slice(0, 7)}</span>
            <span className={styles['muted']}>
              {t('ci.by', { actor: run.actor, event: run.event })}
            </span>
          </p>
          {!finished && (
            <>
              <Where jobs={jobs} />
              <Elapsed run={run} readAt={readAt} />
            </>
          )}
        </div>
        <div className={styles['actions']}>
          {finished && (
            <span className={styles['muted']}>
              {run.elapsedSecs !== null &&
                t('ci.took', { time: duration(run.elapsedSecs, i18n.language) })}
            </span>
          )}
          <Age at={run.startedAt} />
        </div>
      </div>
    </div>
  );
}
