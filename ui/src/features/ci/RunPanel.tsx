/**
 * Una ejecución, de lo que importa a lo que casi nunca hace falta: qué ha pasado, dónde, sus trabajos, desde cuándo,
 * el archivo del flujo y los datos técnicos. Se actualiza sola.
 */
import { ready } from '../../app/ready';
import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useSession } from '../../app/session';
import type { RunDetail } from '../../bindings/RunDetail';
import { Age } from '../../components/Age';
import { Badge } from '../../components/Badge';
import { Button } from '../../components/Button';
import { DisclosureButton } from '../../components/Disclosure';
import { ErrorState, Loading } from '../../components/States';
import { shortDate, workflowName } from '../../format/format';
import { useNow } from '../../format/now';
import { AskSlot } from '../assistant/AskSlot';
import { Facts, Section, Status, Todo } from '../detail/parts';
import { describeEvent } from './jargon';
import { Took } from './Elapsed';
import { useRunHistory } from './queries';
import { History } from './History';
import { Jobs } from './Jobs';
import { openGraph } from './openGraph';
import { describeOutcome, stillReading } from './outcome';
import styles from './RunDetail.module.css';
import { runLabel, runTone } from './status';
import { useLiveRun } from './useLiveRun';
import { FailureCause } from './Why';
import { WorkflowSource } from './WorkflowSource';

const RunActions = ready(async () => (await import('../remote/RunActions')).RunActions);
// Se pide a la vez que la ejecución, no después.
void RunActions.preload();

function Technical({ detail }: { detail: RunDetail }) {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  const { run, info } = detail;
  const path = info?.workflowPath ?? null;
  return (
    <div className={styles['fold']}>
      <DisclosureButton open={open} onClick={() => setOpen(!open)}>
        {t('detail.technical')}
      </DisclosureButton>
      {open && (
        <Facts
          items={[
            // Sin `name`, GitHub llama al flujo como a su archivo: se dice una sola vez.
            ...(path === run.workflow
              ? []
              : ([[t('detail.ci.workflow'), workflowName(run.workflow)]] as const)),
            ...(path === null ? [] : ([[t('detail.ci.file'), mono(path)]] as const)),
            [t('detail.ci.event'), run.event],
            [t('detail.ci.commit'), mono(run.sha.slice(0, 7))],
            ...(info
              ? ([
                  [t('detail.ci.number'), t('detail.ci.numberValue', info)],
                  [t('detail.ci.author'), info.author ?? t('detail.unknown')],
                ] as const)
              : []),
          ]}
        />
      )}
    </div>
  );
}

const mono = (text: string) => <code className={styles['mono']}>{text}</code>;

/** El veredicto de la ejecución con lo que hace falta para situarla. */
function Band({ detail, since }: { detail: RunDetail; since?: number | null }) {
  const { t, i18n } = useTranslation();
  const now = useNow();
  const { run, info } = detail;
  const { what } = describeOutcome(detail, t);
  const ended = run.status.state === 'completed';
  return (
    <Status
      tone={runTone(run.status)}
      title={
        since
          ? t('ci.history.since', { date: shortDate(since, now, i18n.language) })
          : t(runLabel(run.status))
      }
      figures={[
        ...(run.startedAt === null || (ended && run.endedAt === null)
          ? []
          : ([
              [
                t('detail.ci.duration'),
                <span key="took" className={styles['took']}>
                  <Took from={run.startedAt} to={ended ? run.endedAt : null} />
                </span>,
              ],
            ] as const)),
        ...(run.branch === '' ? [] : ([[t('detail.ci.branch'), mono(run.branch)]] as const)),
        ...(info ? ([[t('detail.ci.attemptLabel'), info.attempt]] as const) : []),
        [t('detail.ci.started'), <Age key="age" at={run.startedAt} variant="full" />],
      ]}
    >
      {/* En marcha ya lo dice el título. */}
      {run.status.state !== 'inProgress' && <p className={styles['what']}>{what}</p>}
      {info && (
        <p>
          {info.title}
          {info.pullRequest && ` (PR #${info.pullRequest.number})`}
        </p>
      )}
      <p className={styles['muted']}>
        {t('ci.by', { actor: run.actor, event: describeEvent(run.event, t) })}
      </p>
    </Status>
  );
}

/** La fecha de la primera que falló sale del historial: solo se pide si falla. */
function FailedBand({ detail }: { detail: RunDetail }) {
  const history = useRunHistory(detail.repo.id, detail.run.id);
  return <Band detail={detail} since={history.data?.firstBad?.startedAt ?? null} />;
}

function Loaded({
  detail,
  onGraph,
  onActed,
}: {
  detail: RunDetail;
  onGraph: () => void;
  onActed: () => void;
}) {
  const { t } = useTranslation();
  const { run, repo, jobs, jobsUpdatedAt, error, finished, info, diagnosis } = detail;
  const failedSteps = jobs.flatMap((job) =>
    job.steps
      .filter((step) => step.status.state === 'completed' && runTone(step.status) === 'danger')
      .map((step) => ({ jobId: job.id, step: step.number, name: `${job.name}: ${step.name}` })),
  );
  const { todo } = describeOutcome(detail, t);
  const failed = runTone(run.status) === 'danger';
  return (
    <>
      {failed ? <FailedBand detail={detail} /> : <Band detail={detail} />}
      <RunActions detail={detail} onDone={onActed} />
      {todo && <Todo steps={[todo]} />}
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
        <div className={styles['action']}>
          <Button onClick={onGraph}>{t('ci.showInGraph')}</Button>
        </div>
      )}
      <Technical detail={detail} />
    </>
  );
}

export function RunPanel({ repoId, runId }: { repoId: string; runId: string }) {
  const session = useSession();
  const [round, setRound] = useState(0);
  const { update, failure } = useLiveRun(repoId, runId, round);
  if (!update) {
    return failure ? <ErrorState code={failure} /> : <Loading />;
  }
  if (update.kind === 'failed') {
    return <ErrorState code={update.error} />;
  }
  const { detail } = update;
  const again = () => setRound((before) => before + 1);
  return (
    <>
      {failure && <ErrorState code={failure} onRetry={again} />}
      <Loaded
        detail={detail}
        onGraph={() => openGraph(session, repoId, detail.run.sha)}
        onActed={again}
      />
    </>
  );
}
