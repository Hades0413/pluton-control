import { useTranslation } from 'react-i18next';
import { DataNotice } from '../../app/DataNotice';
import { useCi } from '../../app/queries';
import { useSession, useSessionState } from '../../app/session';
import type { CiRun } from '../../bindings/CiRun';
import type { RunStatus } from '../../bindings/RunStatus';
import { List } from '../../components/List';
import { showIndex } from '../../components/pages';
import { QueryView } from '../../components/QueryView';
import { Empty } from '../../components/States';
import type { RepoDeployments } from '../../bindings/RepoDeployments';
import { GonePanel } from '../detail/DetailPanel';
import { useSelection } from '../detail/selection';
import { AllHidden } from '../owner/OwnerSelect';
import { useOwner } from '../owner/scope';
import { DeploymentDetail, RunDetail } from './CiDetail';
import { Deployments, useDeploymentRows } from './Deployments';
import styles from './Run.module.css';
import { runKey, RunRow } from './RunRow';
import { runTone } from './status';

const PENDING_ORDER: Record<RunStatus['state'], number> = {
  inProgress: 0,
  waiting: 1,
  queued: 2,
  completed: 3,
};

const newest = (a: CiRun, b: CiRun) => (b.run.startedAt ?? 0) - (a.run.startedAt ?? 0);
const broken = ({ run }: CiRun) => runTone(run.status) === 'danger';

function Ci({
  runs,
  deployments,
  readAt,
}: {
  runs: readonly CiRun[];
  deployments: readonly RepoDeployments[];
  readAt: number;
}) {
  const { t } = useTranslation();
  const session = useSession();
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

  const deploymentRows = useDeploymentRows(deployments);
  const key = ({ run }: CiRun) => run.id;
  const lists = [
    { id: 'ci.running', items: pending },
    { id: 'ci.latest', items: latest },
  ];
  // Un detalle abierto cada vez: el núcleo mira pocas ejecuciones a la vez.
  const selection = useSelection(
    'ci',
    [
      ...pending.map((item) => runKey(item.run.id)),
      ...latest.map((item) => runKey(item.run.id)),
      ...deploymentRows.rows.map((row) => row.key),
    ],
    (selected) => {
      for (const { id, items } of lists) {
        const index = items.findIndex((item) => runKey(item.run.id) === selected);
        if (index >= 0) {
          showIndex(session, id, index);
          return;
        }
      }
      deploymentRows.reveal(selected);
    },
  );
  const shownRun = [...pending, ...latest].find(
    (item) => runKey(item.run.id) === selection.selected,
  );
  const shownDeployment = deploymentRows.rows.find((row) => row.key === selection.selected);

  const row = (item: CiRun) => (
    <RunRow
      item={item}
      readAt={readAt}
      selected={selection.selected === runKey(item.run.id)}
      onOpen={() => selection.open(runKey(item.run.id))}
    />
  );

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
              onChange={(event) => {
                session.set('page.ci.latest', 0);
                setOnlyBroken(event.target.checked);
              }}
            />
            {t('ci.onlyBroken')}
          </label>
        </div>
        {latest.length === 0 ? (
          <Empty>{onlyBroken ? t('ci.noFailures') : t('ci.empty')}</Empty>
        ) : (
          <List id="ci.latest" label={t('ci.latest')} items={latest} itemKey={key}>
            {row}
          </List>
        )}
      </section>
      <Deployments deployments={deployments} selection={selection} />
      {shownRun && <RunDetail item={shownRun} selection={selection} />}
      {shownDeployment && <DeploymentDetail {...shownDeployment} selection={selection} />}
      {selection.selected !== null && !shownRun && !shownDeployment && (
        <GonePanel selection={selection} />
      )}
    </>
  );
}

export function CiPage() {
  const { shows } = useOwner();
  return (
    <QueryView query={useCi()}>
      {({ runs, deployments, data }) =>
        data.sources.length === 0 && data.hiddenOwners > 0 ? (
          <AllHidden />
        ) : (
          <>
            <DataNotice data={data} />
            <Ci
              runs={runs.filter(({ repo }) => shows(repo.owner))}
              deployments={deployments.filter(({ repo }) => shows(repo.owner))}
              readAt={data.generatedAt}
            />
          </>
        )
      }
    </QueryView>
  );
}
