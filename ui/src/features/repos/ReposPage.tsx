import { useDeferredValue } from 'react';
import { useTranslation } from 'react-i18next';
import { DataNotice } from '../../app/DataNotice';
import { useRepos } from '../../app/queries';
import { useSession, useSessionState } from '../../app/session';
import type { RepoReport } from '../../bindings/RepoReport';
import { List } from '../../components/List';
import { showIndex } from '../../components/pages';
import { QueryView } from '../../components/QueryView';
import { Empty } from '../../components/States';
import { useSelection } from '../detail/selection';
import { AllHidden } from '../owner/OwnerSelect';
import { useOwner } from '../owner/scope';
import { RepoDetail } from './RepoDetail';
import { FilterBar } from './FilterBar';
import { filterRepos, NO_FILTERS } from './filters';
import { RepoRow, SEVERITIES } from './RepoRow';
import styles from './Repos.module.css';

const itemKey = ({ repo }: RepoReport) => repo.id;

function Repos({ repos }: { repos: readonly RepoReport[] }) {
  const { t } = useTranslation();
  const session = useSession();
  const [filters, setFilters] = useSessionState('repos.filters', NO_FILTERS);
  // Escribir va primero; la lista se rehace después.
  const shown = filterRepos(repos, useDeferredValue(filters));
  const selection = useSelection('repos', shown.map(itemKey), (key) =>
    showIndex(
      session,
      'repos',
      shown.findIndex((report) => itemKey(report) === key),
    ),
  );
  const without = repos.filter(({ health }) => health.dependabot.state === 'unavailable').length;
  return (
    <>
      <FilterBar
        filters={filters}
        onChange={(next) => {
          // Filtrar u ordenar vuelve a la primera página.
          session.set('page.repos', 0);
          setFilters(next);
        }}
      >
        <p role="status">{t('repos.shown', { shown: shown.length, count: repos.length })}</p>
        {without > 0 && (
          <p className={styles['meta']}>{t('repos.withoutDependabot', { count: without })}</p>
        )}
      </FilterBar>
      {shown.length === 0 ? (
        <Empty>{t('filters.noMatch')}</Empty>
      ) : (
        <div className={styles['table']}>
          {/* Cada celda lleva su nombre: esta cabecera es solo para la vista. */}
          <div className={styles['head']} aria-hidden="true">
            <span>{t('repos.repo')}</span>
            {SEVERITIES.map((severity) => (
              <span key={severity} className={styles['cell']}>
                {t(`repos.severity.${severity}`)}
              </span>
            ))}
            <span className={styles['cell']}>{t('repos.secrets')}</span>
            <span className={styles['cell']}>{t('repos.pullRequests')}</span>
            <span className={styles['cell']}>{t('repos.ci')}</span>
            <span />
          </div>
          <List id="repos" label={t('nav.repos')} items={shown} itemKey={itemKey}>
            {(report) => (
              <RepoRow
                report={report}
                selected={selection.selected === report.repo.id}
                onOpen={() => selection.open(report.repo.id)}
              />
            )}
          </List>
        </div>
      )}
      {selection.selected !== null && (
        <RepoDetail
          report={repos.find((report) => itemKey(report) === selection.selected)}
          selection={selection}
        />
      )}
    </>
  );
}

export function ReposPage() {
  const { t } = useTranslation();
  const { shows } = useOwner();
  return (
    <QueryView query={useRepos()}>
      {({ repos, data }) => (
        <>
          <DataNotice data={data} />
          {data.sources.length === 0 && data.hiddenOwners > 0 ? (
            <AllHidden />
          ) : repos.length === 0 ? (
            <Empty>{t('repos.empty')}</Empty>
          ) : (
            <Repos repos={repos.filter(({ repo }) => shows(repo.owner))} />
          )}
        </>
      )}
    </QueryView>
  );
}
