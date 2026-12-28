import { useDeferredValue } from 'react';
import { useTranslation } from 'react-i18next';
import { DataNotice } from '../../app/DataNotice';
import { useRepos } from '../../app/queries';
import { useSessionState } from '../../app/session';
import type { RepoReport } from '../../bindings/RepoReport';
import { List } from '../../components/List';
import { QueryView } from '../../components/QueryView';
import { Empty } from '../../components/States';
import { FilterBar } from './FilterBar';
import { filterRepos, NO_FILTERS } from './filters';
import { RepoRow, SEVERITIES } from './RepoRow';
import styles from './Repos.module.css';

const itemKey = ({ repo }: RepoReport) => repo.id;

function Repos({ repos }: { repos: readonly RepoReport[] }) {
  const { t } = useTranslation();
  const [filters, setFilters] = useSessionState('repos.filters', NO_FILTERS);
  // Escribir va primero; la lista se rehace después.
  const shown = filterRepos(repos, useDeferredValue(filters));
  const without = repos.filter(({ health }) => health.dependabot.state === 'unavailable').length;
  return (
    <>
      <FilterBar repos={repos} filters={filters} onChange={setFilters}>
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
            {(report) => <RepoRow report={report} />}
          </List>
        </div>
      )}
    </>
  );
}

export function ReposPage() {
  const { t } = useTranslation();
  return (
    <QueryView query={useRepos()}>
      {({ repos, data }) => (
        <>
          <DataNotice data={data} />
          {repos.length === 0 ? <Empty>{t('repos.empty')}</Empty> : <Repos repos={repos} />}
        </>
      )}
    </QueryView>
  );
}
