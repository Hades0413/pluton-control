import { lazy, Suspense } from 'react';
import { useTranslation } from 'react-i18next';
import { useCi } from '../../app/queries';
import { useInterface } from '../../app/remember';
import { useSession, useSessionState } from '../../app/session';
import type { CiRun } from '../../bindings/CiRun';
import type { RepoDeployments } from '../../bindings/RepoDeployments';
import { showIndex } from '../../components/pages';
import { QueryView } from '../../components/QueryView';
import { Loading } from '../../components/States';
import { Glyph } from '../../components/Icon';
import { Tabs } from '../../components/Tabs';
import { GonePanel } from '../detail/DetailPanel';
import { useSelection } from '../detail/selection';
import { AllHidden } from '../owner/OwnerSelect';
import { useOwner } from '../owner/scope';
import { DeploymentDetail, RunDetail } from './CiDetail';
import { Deployments, useDeploymentRows } from './Deployments';
import { countRuns, groupRuns } from './groups';
import { openKey } from './RepoRunGroups';
import styles from './Run.module.css';
import { runKey, RunRow } from './RunRow';
import { Runs, SUMMARY_CARDS, useRunGroups } from './Runs';
import { CI_VIEW_KEY, CI_VIEWS, type CiView } from './views';

// El grafo solo se carga si se abre su pestaña.
const BranchesTab = lazy(async () => ({
  default: (await import('../graph/BranchesTab')).BranchesTab,
}));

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
  const [view, setView] = useSessionState<CiView>(CI_VIEW_KEY, 'runs');
  const groups = useRunGroups(runs);
  const deploymentRows = useDeploymentRows(deployments);
  // La frase de arriba cuenta todo, se esté filtrando o no.
  const all = groupRuns(runs);
  const failures = countRuns(all.failing);
  const updates = countRuns(all.dependabot);

  // Un detalle abierto cada vez: el núcleo mira pocas ejecuciones a la vez.
  const selection = useSelection(
    'ci',
    view === 'deployments' ? deploymentRows.rows.map((row) => row.key) : groups.order,
    (selected) => {
      if (view === 'deployments') {
        deploymentRows.reveal(selected);
        return;
      }
      const running = groups.pending.findIndex((item) => runKey(item.run.id) === selected);
      if (running >= 0) {
        showIndex(session, 'ci.running', running, pageSize);
        return;
      }
      for (const [list, repos] of groups.lists) {
        for (const [index, { repo, runs: each }] of repos.entries()) {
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
      {/* Primero lo propio; lo de Dependabot no es una alarma del mismo tamaño. */}
      <p className="visually-hidden">
        {failures === 0 ? t('ci.summary.fine') : t('ci.summary.failing', { count: failures })}
        {updates > 0 && `, ${t('ci.summary.dependabot', { count: updates })}`}
      </p>
      {/* El resumen con cifras es también el filtro: pulsar la puesta lo quita. */}
      <div className={styles['cards']} role="group" aria-label={t('filters.quickLabel')}>
        {SUMMARY_CARDS.map(({ filter, glyph }) => {
          const pressed = view === 'runs' && groups.filter === filter;
          return (
            <button
              key={filter}
              type="button"
              className={styles['card']}
              data-tone={groups.counts[filter] > 0 ? filter : undefined}
              aria-pressed={pressed}
              onClick={() => {
                if (view !== 'runs') {
                  session.forget('detail.ci');
                  setView('runs');
                }
                groups.setFilter(pressed ? 'all' : filter);
              }}
            >
              <Glyph name={glyph} />
              <span>{t(`ci.filter.${filter}`)}</span>
              <span className={styles['figure']}>{groups.counts[filter]}</span>
            </button>
          );
        })}
      </div>
      <Tabs
        label={t('ci.views.label')}
        value={view}
        options={CI_VIEWS.map((each) => [each, t(`ci.views.${each}`)] as const)}
        onChange={(next) => {
          session.forget('detail.ci');
          setView(next);
        }}
      />
      {view === 'runs' && <Runs total={runs.length} view={groups} row={row} />}
      {view === 'deployments' && <Deployments deployments={deployments} selection={selection} />}
      {view === 'branches' && (
        <Suspense fallback={<Loading />}>
          <BranchesTab runs={runs} />
        </Suspense>
      )}
      {shownRun && <RunDetail item={shownRun} selection={selection} />}
      {shownDeployment && <DeploymentDetail {...shownDeployment} selection={selection} />}
      {view !== 'branches' && selection.selected !== null && !shownRun && !shownDeployment && (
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
