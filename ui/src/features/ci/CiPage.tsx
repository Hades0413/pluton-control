import { useTranslation } from 'react-i18next';
import { DataNotice } from '../../app/DataNotice';
import { useCi } from '../../app/queries';
import { useSessionState } from '../../app/session';
import type { CiRun } from '../../bindings/CiRun';
import type { RunStatus } from '../../bindings/RunStatus';
import { List } from '../../components/List';
import { QueryView } from '../../components/QueryView';
import { Empty } from '../../components/States';
import { Deployments } from './Deployments';
import styles from './Run.module.css';
import { RunRow } from './RunRow';
import { runTone } from './status';

const PENDING_ORDER: Record<RunStatus['state'], number> = {
  inProgress: 0,
  waiting: 1,
  queued: 2,
  completed: 3,
};

const newest = (a: CiRun, b: CiRun) => (b.run.startedAt ?? 0) - (a.run.startedAt ?? 0);
const broken = ({ run }: CiRun) => runTone(run.status) === 'danger';

function Runs({ runs, readAt }: { runs: readonly CiRun[]; readAt: number }) {
  const { t } = useTranslation();
  // Un detalle abierto cada vez: el núcleo mira pocas ejecuciones a la vez.
  const [open, setOpen] = useSessionState<string | null>('ci.open', null);
  const [onlyBroken, setOnlyBroken] = useSessionState('ci.onlyBroken', false);
  const pending = runs
    .filter(({ run }) => run.status.state !== 'completed')
    .sort(
      (a, b) =>
        PENDING_ORDER[a.run.status.state] - PENDING_ORDER[b.run.status.state] || newest(a, b),
    );
  const finished = runs.filter(({ run }) => run.status.state === 'completed');
  const failures = finished.filter(broken).length;
  const latest = finished
    .filter((item) => !onlyBroken || broken(item))
    .sort((a, b) => Number(broken(b)) - Number(broken(a)) || newest(a, b));

  const row = (item: CiRun) => (
    <RunRow
      item={item}
      readAt={readAt}
      open={open === item.run.id}
      onToggle={(next) => setOpen(next ? item.run.id : null)}
    />
  );
  const key = ({ run }: CiRun) => run.id;

  return (
    <>
      <section className={styles['section']} aria-labelledby="running">
        <h2 id="running">
          {t('ci.running')} <span className={styles['total']}>{pending.length}</span>
        </h2>
        {pending.length === 0 ? (
          <Empty>{t('ci.nothingRunning')}</Empty>
        ) : (
          <List id="ci.running" label={t('ci.running')} items={pending} itemKey={key}>
            {row}
          </List>
        )}
      </section>
      <section className={styles['section']} aria-labelledby="latest">
        <div className={styles['line']}>
          <h2 id="latest">{t('ci.latest')}</h2>
          <span className={styles['muted']}>{t('ci.failures', { count: failures })}</span>
          <label className={styles['check']}>
            <input
              type="checkbox"
              checked={onlyBroken}
              onChange={(event) => setOnlyBroken(event.target.checked)}
            />
            {t('ci.onlyBroken')}
          </label>
        </div>
        {latest.length === 0 ? (
          <Empty>{onlyBroken ? t('ci.noFailures') : t('ci.empty')}</Empty>
        ) : (
          <List id="ci.latest" label={t('ci.latest')} items={latest} itemKey={key} pageSize={20}>
            {row}
          </List>
        )}
      </section>
    </>
  );
}

export function CiPage() {
  return (
    <QueryView query={useCi()}>
      {({ runs, deployments, data }) => (
        <>
          <DataNotice data={data} />
          <Runs runs={runs} readAt={data.generatedAt} />
          <Deployments deployments={deployments} />
        </>
      )}
    </QueryView>
  );
}
