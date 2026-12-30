import { useTranslation } from 'react-i18next';
import { useCi } from '../../app/queries';
import { useSession, useSessionState } from '../../app/session';
import type { CiRun } from '../../bindings/CiRun';
import type { RepoDeployments } from '../../bindings/RepoDeployments';
import { DisclosureButton } from '../../components/Disclosure';
import { List } from '../../components/List';
import { useInterface } from '../../app/remember';
import { showIndex } from '../../components/pages';
import { QueryView } from '../../components/QueryView';
import { Empty } from '../../components/States';
import { GonePanel } from '../detail/DetailPanel';
import { useSelection } from '../detail/selection';
import { Explain, Why } from '../help/Help';
import { AllHidden } from '../owner/OwnerSelect';
import { useOwner } from '../owner/scope';
import { DeploymentDetail, RunDetail } from './CiDetail';
import { Deployments, useDeploymentRows } from './Deployments';
import { countRuns, groupRuns, type RepoRuns } from './groups';
import { openKey, RepoRunGroups } from './RepoRunGroups';
import styles from './Run.module.css';
import { runKey, RunRow } from './RunRow';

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
  const { pageSize } = useInterface();
  const [showRest, setShowRest] = useSessionState('ci.showRest', false);
  const { pending, failing, dependabot, rest } = groupRuns(runs);
  const failures = countRuns(failing);
  const updates = countRuns(dependabot);
  const passed = countRuns(rest);

  const deploymentRows = useDeploymentRows(deployments);
  const lists = [
    ['failing', failing],
    ['dependabot', dependabot],
    ['rest', rest],
  ] as const;
  const inOrder = (groups: readonly RepoRuns[]) =>
    groups.flatMap(({ runs: each }) => each.map(({ run }) => runKey(run.id)));
  // Un detalle abierto cada vez: el núcleo mira pocas ejecuciones a la vez.
  const selection = useSelection(
    'ci',
    [
      ...pending.map((item) => runKey(item.run.id)),
      ...lists.flatMap(([, groups]) => inOrder(groups)),
      ...deploymentRows.rows.map((row) => row.key),
    ],
    (selected) => {
      const running = pending.findIndex((item) => runKey(item.run.id) === selected);
      if (running >= 0) {
        showIndex(session, 'ci.running', running, pageSize);
        return;
      }
      for (const [list, groups] of lists) {
        for (const [index, { repo, runs: each }] of groups.entries()) {
          const at = each.findIndex(({ run }) => runKey(run.id) === selected);
          if (at < 0) {
            continue;
          }
          // Se abre lo que haga falta para que la fila esté a la vista.
          showIndex(session, `ci.${list}`, index, pageSize);
          session.set(openKey(list, repo.id), true);
          showIndex(session, `ci.${list}.${repo.id}`, at, pageSize);
          if (list === 'rest') {
            session.set('ci.showRest', true);
          }
          return;
        }
      }
      deploymentRows.reveal(selected);
    },
  );
  const shownRun = runs.find((item) => runKey(item.run.id) === selection.selected);
  const shownDeployment = deploymentRows.rows.find((row) => row.key === selection.selected);

  const row = (item: CiRun, grouped: boolean) => (
    <RunRow
      item={item}
      readAt={readAt}
      grouped={grouped}
      selected={selection.selected === runKey(item.run.id)}
      onOpen={() => selection.open(runKey(item.run.id))}
    />
  );

  return (
    <>
      <div className={styles['headline']}>
        {/* Primero lo propio; lo de Dependabot no es una alarma del mismo tamaño. */}
        <p className={styles['verdict']}>
          {failures === 0 ? t('ci.summary.fine') : t('ci.summary.failing', { count: failures })}
        </p>
        {(updates > 0 || pending.length > 0) && (
          <p>
            {updates > 0 && t('ci.summary.dependabot', { count: updates })}{' '}
            {pending.length > 0 && t('ci.summary.pending', { count: pending.length })}
          </p>
        )}
        <p className={styles['terms']}>
          <Explain term="ci" />
          <Explain term="runner" />
          <Explain term="dependabot" />
        </p>
      </div>
      <section className={styles['section']} aria-labelledby="running">
        <h2 id="running">
          {t('ci.running')} <span className={styles['total']}>{pending.length}</span>
        </h2>
        {pending.length === 0 ? (
          <Empty>{t('ci.nothingRunning')}</Empty>
        ) : (
          <List
            id="ci.running"
            label={t('ci.running')}
            items={pending}
            itemKey={({ run }) => run.id}
          >
            {(item) => row(item, false)}
          </List>
        )}
      </section>
      <section className={styles['section']} aria-labelledby="failing">
        <h2 id="failing">
          {t('ci.failing')} <span className={styles['total']}>{failures}</span>
        </h2>
        <Why>{t('why.ciFailing')}</Why>
        {failures === 0 ? (
          <Empty>{runs.length === 0 ? t('ci.empty') : t('ci.noFailures')}</Empty>
        ) : (
          <RepoRunGroups list="failing" label={t('ci.failing')} groups={failing} row={row} />
        )}
      </section>
      {updates > 0 && (
        <section className={styles['section']} aria-labelledby="updates">
          <h2 id="updates">
            {t('ci.updates')} <span className={styles['total']}>{updates}</span>
          </h2>
          <Why>{t('why.ciUpdates')}</Why>
          <RepoRunGroups
            list="dependabot"
            label={t('ci.updates')}
            groups={dependabot}
            collapsed
            row={row}
          />
        </section>
      )}
      {passed > 0 && (
        <section className={styles['section']} aria-label={t('ci.rest')}>
          <DisclosureButton open={showRest} onClick={() => setShowRest(!showRest)}>
            {t('ci.restCount', { count: passed })}
          </DisclosureButton>
          {showRest && <RepoRunGroups list="rest" label={t('ci.rest')} groups={rest} row={row} />}
        </section>
      )}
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
          <Ci
            runs={runs.filter(({ repo }) => shows(repo.owner))}
            deployments={deployments.filter(({ repo }) => shows(repo.owner))}
            readAt={data.generatedAt}
          />
        )
      }
    </QueryView>
  );
}
