import { useRef } from 'react';
import { useTranslation } from 'react-i18next';
import type { CiRun } from '../../bindings/CiRun';
import type { Job } from '../../bindings/Job';
import { Age } from '../../components/Age';
import { Badge } from '../../components/Badge';
import { Button } from '../../components/Button';
import { OpenLink } from '../../components/OpenLink';
import { duration } from '../../format/format';
import { Elapsed } from './Elapsed';
import styles from './Run.module.css';
import { RunPanel } from './RunPanel';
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

export function RunRow({
  item,
  readAt,
  open,
  onToggle,
}: {
  item: CiRun;
  readAt: number;
  open: boolean;
  onToggle: (open: boolean) => void;
}) {
  const { t, i18n } = useTranslation();
  const toggle = useRef<HTMLButtonElement>(null);
  // El foco entra al detalle cuando se abre a mano, no al volver a la pantalla con él abierto.
  const enter = useRef(false);
  const { run, repo, jobs } = item;
  const name = `${repo.owner}/${repo.name} ${run.workflow}`;
  const finished = run.status.state === 'completed';

  const close = () => {
    onToggle(false);
    toggle.current?.focus();
  };

  return (
    <div className={styles['run']}>
      <div className={styles['summary']}>
        <div className={styles['facts']}>
          <p className={styles['line']}>
            <Badge tone={runTone(run.status)}>{t(runLabel(run.status))}</Badge>
            <span className={styles['title']}>{run.workflow}</span>
            <span>{`${repo.owner}/${repo.name}`}</span>
          </p>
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
          <Button
            ref={toggle}
            aria-expanded={open}
            aria-label={t('ci.detailOf', { name })}
            onClick={() => {
              enter.current = !open;
              onToggle(!open);
            }}
          >
            {t('ci.detail')}
          </Button>
          <OpenLink url={run.url} subject={name} />
        </div>
      </div>
      {open && (
        <div
          ref={(panel) => {
            if (panel && enter.current) {
              enter.current = false;
              panel.focus();
            }
          }}
          className={styles['panel']}
          tabIndex={-1}
          role="group"
          aria-label={t('ci.detailOf', { name })}
          onKeyDown={(event) => {
            if (event.key === 'Escape') {
              close();
            }
          }}
        >
          <RunPanel key={run.id} repoId={repo.id} runId={run.id} />
          <div>
            <Button onClick={close}>{t('ci.closeDetail')}</Button>
          </div>
        </div>
      )}
    </div>
  );
}
