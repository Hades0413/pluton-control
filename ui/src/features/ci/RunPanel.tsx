/**
 * Una ejecución, de lo que importa a lo que casi nunca hace falta: qué ha pasado, dónde, sus trabajos, desde cuándo,
 * el archivo del flujo y los datos técnicos. Se actualiza sola.
 */
import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useSession } from '../../app/session';
import type { RunDetail } from '../../bindings/RunDetail';
import { Age } from '../../components/Age';
import { Badge } from '../../components/Badge';
import { Button } from '../../components/Button';
import { DisclosureButton } from '../../components/Disclosure';
import { ErrorState, Loading } from '../../components/States';
import { AskSlot } from '../assistant/AskSlot';
import { Facts, Section } from '../detail/parts';
import { History } from './History';
import { Jobs } from './Jobs';
import { openGraph } from './openGraph';
import { describeOutcome, stillReading } from './outcome';
import styles from './Run.module.css';
import { runLabel, runTone } from './status';
import { useLiveRun } from './useLiveRun';
import { FailureCause } from './Why';
import { WorkflowSource } from './WorkflowSource';

function Technical({ detail }: { detail: RunDetail }) {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  const { run, info } = detail;
  return (
    <div className={styles['fold']}>
      <DisclosureButton open={open} onClick={() => setOpen(!open)}>
        {t('detail.technical')}
      </DisclosureButton>
      {open && (
        <Facts
          items={[
            [t('detail.ci.workflow'), run.workflow],
            [t('detail.ci.event'), run.event],
            [t('detail.ci.branch'), run.branch],
            [t('detail.ci.commit'), run.sha.slice(0, 7)],
            [t('detail.ci.started'), <Age key="age" at={run.startedAt} />],
            ...(info
              ? ([
                  [t('detail.ci.number'), t('detail.ci.attempt', info)],
                  [t('detail.ci.file'), info.workflowPath ?? t('detail.unknown')],
                  [t('detail.ci.author'), info.author ?? t('detail.unknown')],
                ] as const)
              : []),
          ]}
        />
      )}
    </div>
  );
}

function Loaded({ detail, onGraph }: { detail: RunDetail; onGraph: () => void }) {
  const { t } = useTranslation();
  const { run, repo, jobs, jobsUpdatedAt, error, finished, info, diagnosis } = detail;
  const failedSteps = jobs.flatMap((job) =>
    job.steps
      .filter((step) => step.status.state === 'completed' && runTone(step.status) === 'danger')
      .map((step) => ({ jobId: job.id, step: step.number, name: `${job.name}: ${step.name}` })),
  );
  const { what, todo } = describeOutcome(detail, t);
  const failed = runTone(run.status) === 'danger';
  return (
    <>
      <div className={styles['outcome']}>
        <p className={styles['what']}>{what}</p>
        {todo && <p>{todo}</p>}
        {info && (
          <p className={styles['muted']}>
            {info.title}
            {info.pullRequest && ` (PR #${info.pullRequest.number})`}
          </p>
        )}
      </div>
      {info === null ? (
        <p className={styles['muted']} role="status">
          {t(stillReading(detail) ? 'ci.reading' : 'ci.unread')}
        </p>
      ) : (
        <FailureCause
          diagnosis={diagnosis}
          annotations={detail.annotations}
          available={detail.annotationsAvailable}
          failed={failed}
          jobs={new Map(jobs.map((job) => [job.id, job.name]))}
        />
      )}
      <AskSlot subject={{ kind: 'ci', repoId: repo.id, runId: run.id }} logSteps={failedSteps} />
      <p className={styles['muted']}>
        {t('data.updated')} <Age at={jobsUpdatedAt} />
        {!finished && `. ${t('ci.live')}`}
      </p>
      {/* Se anuncia solo cuando cambia el estado de un trabajo, no en cada refresco. */}
      <p className="visually-hidden" role="status">
        {jobs.map((job) => `${job.name}: ${t(runLabel(job.status))}`).join('. ')}
      </p>
      {error && <Badge tone="danger">{t(`syncError.${error}`)}</Badge>}
      {/* De una ejecución terminada no se dice «todavía»: lo que hay que saber va arriba. */}
      {jobs.length === 0 && !finished && <p className={styles['muted']}>{t('ci.noJobs')}</p>}
      {jobs.length > 0 && (
        <Section title={t('ci.jobs')}>
          <Jobs jobs={jobs} graph={detail.graphAvailable} repoId={repo.id} runId={run.id} />
        </Section>
      )}
      {failed && <History repoId={repo.id} runId={run.id} />}
      {info?.workflowPath && (
        <WorkflowSource
          repoId={repo.id}
          runId={run.id}
          message={diagnosis?.kind === 'invalidWorkflow' ? diagnosis.message : null}
        />
      )}
      {run.branch !== '' && (
        <div>
          <Button onClick={onGraph}>{t('ci.showInGraph')}</Button>
        </div>
      )}
      <Technical detail={detail} />
    </>
  );
}

export function RunPanel({ repoId, runId }: { repoId: string; runId: string }) {
  const session = useSession();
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
  const { detail } = update;
  return <Loaded detail={detail} onGraph={() => openGraph(session, repoId, detail.run.sha)} />;
}
