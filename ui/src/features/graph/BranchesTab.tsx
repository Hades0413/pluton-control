/** La pestaña «Ramas»: se elige un repositorio y solo entonces se pide su grafo. */
import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useRepos } from '../../app/queries';
import { useSession, useSessionState } from '../../app/session';
import type { CiRun } from '../../bindings/CiRun';
import { Badge } from '../../components/Badge';
import { Button } from '../../components/Button';
import { SearchableNames } from '../../components/NameList';
import { QueryView } from '../../components/QueryView';
import { RepoName } from '../../components/RepoName';
import { Empty } from '../../components/States';
import type { RepoReport } from '../../bindings/RepoReport';
import { GRAPH_REPO_KEY } from '../ci/openGraph';
import { runTone } from '../ci/status';
import { useOwner } from '../owner/scope';
import { Graph } from './Graph';
import picker from './BranchesTab.module.css';
import styles from './Graph.module.css';

const fullName = ({ repo }: RepoReport) => `${repo.owner}/${repo.name}`;

function Picker({ repos, runs }: { repos: readonly RepoReport[]; runs: readonly CiRun[] }) {
  const { t } = useTranslation();
  const session = useSession();
  const [chosen, setChosen] = useSessionState<string | null>(GRAPH_REPO_KEY, null);
  const [choosing, setChoosing] = useState(false);
  const broken = new Set(
    runs.filter(({ run }) => runTone(run.status) === 'danger').map(({ repo }) => repo.id),
  );
  const fails = ({ repo, health }: RepoReport) =>
    broken.has(repo.id) ||
    (health.defaultBranchCi.state === 'known' && health.defaultBranchCi.value === 'broken');
  const current = repos.find(({ repo }) => repo.id === chosen);
  const sorted = [...repos].sort(
    (a, b) => Number(fails(b)) - Number(fails(a)) || fullName(a).localeCompare(fullName(b)),
  );

  return (
    <>
      {current && !choosing ? (
        <div className={styles['chosen']}>
          <h2>
            <RepoName owner={current.repo.owner} name={current.repo.name} />
          </h2>
          <Button onClick={() => setChoosing(true)}>{t('ci.graph.change')}</Button>
        </div>
      ) : (
        <>
          <p>{t('ci.graph.choose')}</p>
          {repos.length === 0 ? (
            <Empty>{t('repos.empty')}</Empty>
          ) : (
            <SearchableNames
              id="graph.repos"
              label={t('ci.graph.repos')}
              items={sorted}
              itemKey={({ repo }) => repo.id}
              name={fullName}
            >
              {(report) => (
                <span className={picker['pick']}>
                  <Button
                    aria-pressed={report.repo.id === chosen}
                    onClick={() => {
                      session.forget('detail.graph');
                      setChosen(report.repo.id);
                      setChoosing(false);
                    }}
                  >
                    {fails(report) && (
                      <Badge tone="danger">
                        <span className="visually-hidden">{t('ci.graph.failing')}</span>
                      </Badge>
                    )}
                    <RepoName owner={report.repo.owner} name={report.repo.name} />
                  </Button>
                </span>
              )}
            </SearchableNames>
          )}
        </>
      )}
      {current && !choosing && <Graph key={current.repo.id} repoId={current.repo.id} />}
    </>
  );
}

export function BranchesTab({ runs }: { runs: readonly CiRun[] }) {
  const { shows } = useOwner();
  return (
    <QueryView query={useRepos()}>
      {({ repos }) => <Picker repos={repos.filter(({ repo }) => shows(repo.owner))} runs={runs} />}
    </QueryView>
  );
}
