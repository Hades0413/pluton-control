import { useTranslation } from 'react-i18next';
import { Age } from '../../components/Age';
import { Badge } from '../../components/Badge';
import { ErrorState, Loading } from '../../components/States';
import { AskSlot } from '../assistant/AskSlot';
import { Took } from './Elapsed';
import styles from './Run.module.css';
import { runLabel, runTone } from './status';
import { StepLog } from './StepLog';
import { useLiveRun } from './useLiveRun';

/** Trabajos y pasos de la ejecución que se mira; se actualizan solos. */
export function RunPanel({ repoId, runId }: { repoId: string; runId: string }) {
  const { t } = useTranslation();
  const { update, failure } = useLiveRun(repoId, runId);

  if (failure) {
    return <ErrorState code={failure} />;
  }
  if (!update) {
    return <Loading />;
  }
  if (update.kind === 'failed') {
    return <ErrorState code={update.error} />;
  }
  const { jobs, jobsUpdatedAt, error, finished } = update.detail;
  const failed = jobs.flatMap((job) =>
    job.steps
      .filter((step) => step.status.state === 'completed' && runTone(step.status) === 'danger')
      .map((step) => ({ jobId: job.id, step: step.number, name: `${job.name}: ${step.name}` })),
  );
  return (
    <>
      <AskSlot subject={{ kind: 'ci', repoId, runId }} logSteps={failed} />
      <p className={styles['muted']}>
        {t('data.updated')} <Age at={jobsUpdatedAt} />
        {!finished && `. ${t('ci.live')}`}
      </p>
      {/* Se anuncia solo cuando cambia el estado de un trabajo, no en cada refresco. */}
      <p className="visually-hidden" role="status">
        {jobs.map((job) => `${job.name}: ${t(runLabel(job.status))}`).join('. ')}
      </p>
      {error && <Badge tone="danger">{t(`syncError.${error}`)}</Badge>}
      {jobs.length === 0 && <p className={styles['muted']}>{t('ci.noJobs')}</p>}
      {jobs.map((job) => (
        <section key={job.id} className={styles['job']} aria-label={job.name}>
          <h3>{job.name}</h3>
          <p className={styles['line']}>
            <Badge tone={runTone(job.status)}>{t(runLabel(job.status))}</Badge>
            <span className={styles['muted']}>
              {[t(`runner.${job.origin}`), job.runner].filter(Boolean).join(': ')}
            </span>
            <Took from={job.startedAt} to={job.endedAt} />
          </p>
          <ol className={styles['steps']}>
            {job.steps.map((step) => (
              <li
                key={step.number}
                className={styles['line']}
                aria-current={job.currentStep === step.number ? 'step' : undefined}
              >
                <Badge tone={runTone(step.status)}>{t(runLabel(step.status))}</Badge>
                <span>{step.name}</span>
                <Took
                  from={step.status.state === 'queued' ? null : step.startedAt}
                  to={step.endedAt}
                />
                {(step.status.state === 'completed' || step.status.state === 'inProgress') && (
                  <StepLog
                    // Al terminar el paso se cierra: lo leído a medias ya no vale.
                    key={step.status.state}
                    step={{ repoId, runId, jobId: job.id, step: step.number }}
                    name={step.name}
                  />
                )}
              </li>
            ))}
          </ol>
        </section>
      ))}
    </>
  );
}
