import { useDeferredValue } from 'react';
import { useTranslation } from 'react-i18next';
import { href } from '../../app/router';
import { useRepos } from '../../app/queries';
import { useSession, useSessionState } from '../../app/session';
import type { RepoReport } from '../../bindings/RepoReport';
import { List } from '../../components/List';
import { useInterface } from '../../app/remember';
import { showIndex } from '../../components/pages';
import { QueryView } from '../../components/QueryView';
import { Empty } from '../../components/States';
import { useSelection } from '../detail/selection';
import { AllHidden } from '../owner/OwnerSelect';
import { useOwner } from '../owner/scope';
import { RepoDetail } from './RepoDetail';
import { FilterBar } from './FilterBar';
import { SavedViews } from '../views/SavedViews';
import { changed, restore, type FilterValues } from '../views/views';
import { filterRepos, NO_FILTERS, REPO_RULES, REPO_VIEWS, type Filters } from './filters';
import { Button } from '../../components/Button';
import { Glyph } from '../../components/Icon';
import { Explain } from '../help/Help';
import { RepoRow } from './RepoRow';
import { matchesQuick, QUICK_FILTERS, type Quick } from './verdict';
import styles from './Repos.module.css';

const itemKey = ({ repo }: RepoReport) => repo.id;

const BASE: Filters = NO_FILTERS;

/** Una vista que solo pone un filtro rápido ya está en la fila de filtros, con su recuento. */
const isQuick = (values: FilterValues) =>
  Object.keys(values).length === 1 && values['quick'] !== undefined;
const OWN_VIEWS = REPO_VIEWS.filter(({ filters }) => !isQuick(filters));

function Repos({ repos }: { repos: readonly RepoReport[] }) {
  const { t } = useTranslation();
  const session = useSession();
  const { pageSize } = useInterface();
  const [filters, setFilters] = useSessionState('repos.filters', NO_FILTERS);
  // Cerrado hasta que se vuelva a abrir la aplicación.
  const [noticeClosed, setNoticeClosed] = useSessionState('repos.noticeClosed', false);
  // Escribir va primero; la lista se rehace después.
  const shown = filterRepos(repos, useDeferredValue(filters));
  const selection = useSelection('repos', shown.map(itemKey), (key) =>
    showIndex(
      session,
      'repos',
      shown.findIndex((report) => itemKey(report) === key),
      pageSize,
    ),
  );
  const counts = Object.fromEntries(
    QUICK_FILTERS.map((quick) => [
      quick,
      repos.filter((report) => matchesQuick(report, quick)).length,
    ]),
  ) as Record<Quick, number>;
  return (
    <div className={styles['repos']}>
      {counts.unwatched > 0 && !noticeClosed && (
        <div className={styles['notice']}>
          <Glyph name="warning" />
          <p>{t('repos.unwatched', { count: counts.unwatched })}</p>
          <Button
            onClick={() => {
              session.set('page.repos', 0);
              setFilters({ ...NO_FILTERS, order: filters.order, quick: 'unwatched' });
            }}
          >
            {t('repos.showUnwatched', { count: counts.unwatched })}
          </Button>
          {/* El porqué va dentro de la explicación: el aviso cabe en una línea. */}
          <Explain term="dependabot" more={t('why.dependabotOff')} />
          <button
            type="button"
            className={styles['dismiss']}
            aria-label={t('repos.dismissNotice')}
            onClick={() => setNoticeClosed(true)}
          >
            <Glyph name="danger" />
          </button>
        </div>
      )}
      <FilterBar
        filters={filters}
        counts={counts}
        onChange={(next) => {
          // Filtrar u ordenar vuelve a la primera página.
          session.set('page.repos', 0);
          setFilters(next);
        }}
        views={
          <SavedViews
            screen="repos"
            factory={OWN_VIEWS}
            covered={isQuick}
            current={changed(filters, BASE)}
            onApply={(values) => {
              session.set('page.repos', 0);
              setFilters(restore(values, BASE, REPO_RULES));
            }}
          />
        }
      >
        <p role="status">{t('repos.shown', { shown: shown.length, count: repos.length })}</p>
      </FilterBar>
      {shown.length === 0 ? (
        <Empty
          action={
            <Button
              onClick={() => {
                session.set('page.repos', 0);
                setFilters({ ...NO_FILTERS, order: filters.order });
              }}
            >
              {t('filters.clear')}
            </Button>
          }
        >
          {t('filters.noMatch')}
        </Empty>
      ) : (
        <div className={styles['list']}>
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
    </div>
  );
}

export function ReposPage() {
  const { t } = useTranslation();
  const { shows } = useOwner();
  return (
    <QueryView query={useRepos()}>
      {({ repos, data }) => (
        <>
          {data.sources.length === 0 && data.hiddenOwners > 0 ? (
            <AllHidden />
          ) : repos.length === 0 ? (
            <Empty action={<a href={href('settings')}>{t('accounts.goToSettings')}</a>}>
              {t('repos.empty')}
            </Empty>
          ) : (
            <Repos repos={repos.filter(({ repo }) => shows(repo.owner))} />
          )}
        </>
      )}
    </QueryView>
  );
}
