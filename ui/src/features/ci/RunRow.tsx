import { useTranslation } from 'react-i18next';
import type { CiRun } from '../../bindings/CiRun';
import type { Job } from '../../bindings/Job';
import { Age } from '../../components/Age';
import { Badge } from '../../components/Badge';
import { RepoName } from '../../components/RepoName';
import { RowButton } from '../../components/RowButton';
import { duration } from '../../format/format';
import { Elapsed } from './Elapsed';
import { describeEvent, describeRun } from './jargon';
import styles from './Run.module.css';
import { runLabel, runTone } from './status';

/** Dónde corre y por qué paso va, según los trabajos en marcha. */
function Where({ jobs }: { jobs: readonly Job[] }) {
  const { t } = useTranslation();
  const running = jobs.filter((job) => job.status.state === 'inProgress');
  const shown = running.length > 0 ? running : jobs;
  if (shown.length === 0) {
    return null;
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

/**
 * Una línea por flujo. `grouped`: va bajo el nombre de su repositorio, que solo se repite para el lector de pantalla.
 * Lo que está en marcha enseña además quién, dónde y cuánto lleva.
 */
export function RunRow({
  item,
  readAt,
  grouped = false,
  selected,
  onOpen,
}: {
  item: CiRun;
  readAt: number;
  grouped?: boolean;
  selected: boolean;
  onOpen: () => void;
}) {
  const { t, i18n } = useTranslation();
  const { run, repo, jobs } = item;
  const finished = run.status.state === 'completed';

  return (
    <div className={styles['run']} data-clickable="" data-selected={selected ? '' : undefined}>
      <div className={styles['summary']} data-live={finished ? undefined : ''}>
        <div className={styles['facts']}>
          <RowButton rowKey={runKey(run.id)} selected={selected} onOpen={onOpen}>
            <span className={styles['head']}>
              <Badge tone={runTone(run.status)}>{t(runLabel(run.status))}</Badge>
              <span className={styles['line']}>
                <span className={styles['title']}>{describeRun(run.workflow, t)}</span>
                {grouped ? (
                  <span className="visually-hidden">{`${repo.owner}/${repo.name}`}</span>
                ) : (
                  <span>
                    <RepoName owner={repo.owner} name={repo.name} />
                  </span>
                )}
              </span>
            </span>
          </RowButton>
          <div className={styles['context']}>
            {run.title !== '' && (
              <p className={styles['commit']} title={run.title}>
                {run.title}
              </p>
            )}
            {!finished && (
              <p className={styles['line']}>
                <span className={styles['mono']}>{run.branch}</span>
                <span className={styles['mono']}>{run.sha.slice(0, 7)}</span>
                <span className={styles['muted']}>
                  {t('ci.by', { actor: run.actor, event: describeEvent(run.event, t) })}
                </span>
              </p>
            )}
          </div>
          {!finished && (
            <div className={styles['context']}>
              {/* En cola no corre en ningún sitio todavía: no hay nada que decir. */}
              {jobs.length === 0 && run.status.state === 'inProgress' && (
                <p className={styles['muted']}>{t('ci.noRunner')}</p>
              )}
              <Where jobs={jobs} />
              <Elapsed run={run} readAt={readAt} />
            </div>
          )}
        </div>
        <div className={styles['meta']}>
          {finished && (
            <>
              <span className={`${styles['mono']} ${styles['branch']}`}>{run.branch}</span>
              {/* Sin una duración creíble no se dice nada: nunca «duró 0 s». */}
              {run.elapsedSecs !== null && run.elapsedSecs > 0 && (
                <span className={`${styles['muted']} ${styles['took']}`}>
                  {t('ci.took', { time: duration(run.elapsedSecs, i18n.language) })}
                </span>
              )}
            </>
          )}
          <span className={styles['when']}>
            <Age at={run.startedAt} />
          </span>
        </div>
      </div>
    </div>
  );
}
