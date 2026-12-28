import { useTranslation } from 'react-i18next';
import { Age } from '../../components/Age';
import { Badge } from '../../components/Badge';
import { ErrorState, Loading } from '../../components/States';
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
  const { jobs, jobsUpdatedAt, error } = update.detail;
  return (
    <div className={styles['panel']}>
      <p className={styles['muted']}>
        {t('data.updated')} <Age at={jobsUpdatedAt} />
      </p>
      {error && <Badge tone="danger">{t(`syncError.${error}`)}</Badge>}
      {jobs.map((job) => (
        <section key={job.id} className={styles['job']} aria-label={job.name}>
          <h3>{job.name}</h3>
          <p className={styles['line']}>
            <Badge tone={runTone(job.status)}>{t(runLabel(job.status))}</Badge>
            <span className={styles['muted']}>
              {[t(`runner.${job.origin}`), job.runner].filter(Boolean).join(' · ')}
            </span>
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
                {step.status.state === 'completed' && (
                  <StepLog
                    step={{ repoId, runId, jobId: job.id, step: step.number }}
                    name={step.name}
                  />
                )}
              </li>
            ))}
          </ol>
        </section>
      ))}
    </div>
  );
}
