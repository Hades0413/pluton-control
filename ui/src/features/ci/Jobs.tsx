/**
 * Los trabajos de una ejecución: dibujados como flujo si se sabe de qué depende cada uno y hay sitio; si no, en lista.
 * Pulsar uno abre sus pasos y su registro.
 */
import { useId, useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { Job } from '../../bindings/Job';
import { Badge } from '../../components/Badge';
import { duration } from '../../format/format';
import { Took } from './Elapsed';
import { placeJobs } from './flow';
import styles from './Jobs.module.css';
import runStyles from './RunDetail.module.css';
import { runLabel, runTone } from './status';
import { StepLog } from './StepLog';

/** Las medidas del dibujo, en las mismas unidades que el CSS (rem × 16). */
const BOX = { width: 176, height: 72, gapX: 32, gapY: 12 };

const worthOpening = (job: Job) =>
  job.status.state === 'inProgress' || runTone(job.status) === 'danger';

function Steps({ job, repoId, runId }: { job: Job; repoId: string; runId: string }) {
  const { t } = useTranslation();
  return (
    <section className={runStyles['job']} aria-label={job.name}>
      <h4>{job.name}</h4>
      <p className={runStyles['line']}>
        <Badge tone={runTone(job.status)}>{t(runLabel(job.status))}</Badge>
        <span className={runStyles['muted']}>
          {[t(`runner.${job.origin}`), job.runner].filter(Boolean).join(': ')}
        </span>
      </p>
      <ol className={runStyles['steps']}>
        {job.steps.map((step) => (
          <li
            key={step.number}
            className={runStyles['step']}
            aria-current={job.currentStep === step.number ? 'step' : undefined}
          >
            <Badge tone={runTone(step.status)}>{t(runLabel(step.status))}</Badge>
            <span className={runStyles['stepName']}>{step.name}</span>
            <span className={runStyles['stepTime']}>
              <Took
                from={step.status.state === 'queued' ? null : step.startedAt}
                to={step.endedAt}
              />
            </span>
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
  );
}

export function Jobs({
  jobs,
  graph,
  repoId,
  runId,
}: {
  jobs: readonly Job[];
  /** Si `needs` vale para dibujar el flujo. */
  graph: boolean;
  repoId: string;
  runId: string;
}) {
  const { t, i18n } = useTranslation();
  const detail = useId();
  // `undefined`: nadie ha elegido; se abre el que falla, el que está en marcha o el único.
  const [chosen, setChosen] = useState<string | null | undefined>(undefined);
  const first = jobs.find(worthOpening) ?? (jobs.length === 1 ? jobs[0] : undefined);
  const openId = chosen === undefined ? first?.id : chosen;
  const open = jobs.find((job) => job.id === openId);
  const drawn = graph && jobs.some((job) => job.needs.length > 0);
  const placed = placeJobs(jobs);
  const at = new Map(placed.map((each) => [each.job.id, each]));
  const left = (column: number) => column * (BOX.width + BOX.gapX);
  const top = (row: number) => row * (BOX.height + BOX.gapY);
  const width = left(Math.max(...placed.map((each) => each.column))) + BOX.width;
  const height = top(Math.max(...placed.map((each) => each.row))) + BOX.height;
  const names = new Map(jobs.map((job) => [job.id, job.name]));
  // Sin dibujo, una sola columna en el orden en que llegan.
  const columns = drawn
    ? Array.from({ length: Math.max(...placed.map((each) => each.column)) + 1 }, (_, column) =>
        placed.filter((each) => each.column === column).map((each) => each.job),
      )
    : [[...jobs]];

  const box = (job: Job) => (
    <li key={job.id} className={styles['box']}>
      <button
        type="button"
        className={styles['open']}
        data-tone={runTone(job.status)}
        aria-expanded={job.id === openId}
        aria-controls={job.id === openId ? detail : undefined}
        onClick={() => setChosen(job.id === openId ? null : job.id)}
      >
        <span className={styles['name']}>{job.name}</span>
        <span className={styles['facts']}>
          <Badge tone={runTone(job.status)}>{t(runLabel(job.status))}</Badge>
          {job.status.state === 'completed' ? (
            job.durationSecs !== null &&
            job.durationSecs > 0 && <span>{duration(job.durationSecs, i18n.language)}</span>
          ) : (
            <Took from={job.startedAt} to={job.endedAt} />
          )}
        </span>
        {job.needs.length > 0 && (
          <span className="visually-hidden">
            {t('ci.needs', { jobs: job.needs.map((id) => names.get(id) ?? id).join(', ') })}
          </span>
        )}
      </button>
    </li>
  );

  return (
    <div className={styles['jobs']}>
      {/* El dibujo se desplaza si no cabe; en estrecho es una lista y no hay líneas. */}
      <div className={drawn ? styles['scroll'] : undefined}>
        <div className={drawn ? styles['flow'] : undefined}>
          {drawn && (
            <svg
              className={styles['links']}
              width={`${width / 16}rem`}
              height={`${height / 16}rem`}
              viewBox={`0 0 ${width} ${height}`}
              aria-hidden="true"
              focusable="false"
            >
              {placed.flatMap(({ job, column, row }) =>
                job.needs.map((need) => {
                  const from = at.get(need);
                  if (!from) {
                    return null;
                  }
                  const x1 = left(from.column) + BOX.width;
                  const y1 = top(from.row) + BOX.height / 2;
                  const x2 = left(column);
                  const y2 = top(row) + BOX.height / 2;
                  const mid = x2 - BOX.gapX / 2;
                  const turn = Math.sign(y2 - y1) * 4;
                  return (
                    <path
                      key={`${need}-${job.id}`}
                      d={`M${x1} ${y1}H${mid - 4}Q${mid} ${y1} ${mid} ${y1 + turn}V${y2 - turn}Q${mid} ${y2} ${mid + 4} ${y2}H${x2}`}
                    />
                  );
                }),
              )}
            </svg>
          )}
          {columns.map((column, index) => (
            <ul
              key={index}
              className={styles['boxes']}
              aria-label={columns.length > 1 ? t('ci.stage', { number: index + 1 }) : t('ci.jobs')}
            >
              {column.map(box)}
            </ul>
          ))}
        </div>
      </div>
      {open && (
        <div id={detail}>
          <Steps job={open} repoId={repoId} runId={runId} />
        </div>
      )}
    </div>
  );
}
