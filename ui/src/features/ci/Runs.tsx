/** La pestaña «Ejecuciones»: buscar, quedarse con un tipo y ver primero lo que falla. */
import { useDeferredValue, type ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import { useSessionState } from '../../app/session';
import type { CiRun } from '../../bindings/CiRun';
import { Button } from '../../components/Button';
import { DisclosureButton } from '../../components/Disclosure';
import { Glyph } from '../../components/Icon';
import { List } from '../../components/List';
import { SearchField } from '../../components/SearchField';
import { Empty } from '../../components/States';
import { Toolbar } from '../../components/Toolbar';
import { fold } from '../../format/text';
import { Explain, Why } from '../help/Help';
import { countRuns, groupRuns, type RepoRuns } from './groups';
import { describeRun } from './jargon';
import { RepoRunGroups } from './RepoRunGroups';
import styles from './Run.module.css';
import { runKey } from './RunRow';
import { runTone } from './status';

export const RUN_FILTERS = ['all', 'failing', 'running', 'dependabot', 'passing'] as const;
export type RunFilter = (typeof RUN_FILTERS)[number];

/** Las tarjetas de arriba: cuentan y filtran. */
export const SUMMARY_CARDS = [
  { filter: 'failing', glyph: 'danger' },
  { filter: 'running', glyph: 'running' },
  { filter: 'dependabot', glyph: 'package' },
  { filter: 'passing', glyph: 'ok' },
] as const;

const shows = (filter: RunFilter, ...wanted: RunFilter[]) =>
  filter === 'all' || wanted.includes(filter);

const succeeded = (repos: readonly RepoRuns[]) =>
  repos
    .map(({ repo, runs }) => ({
      repo,
      runs: runs.filter(({ run }) => runTone(run.status) === 'ok'),
    }))
    .filter(({ runs }) => runs.length > 0);

export function useRunGroups(runs: readonly CiRun[]) {
  const { t } = useTranslation();
  const [search, setSearch] = useSessionState('ci.search', '');
  const [filter, setFilter] = useSessionState<RunFilter>('ci.filter', 'all');
  const wanted = fold(useDeferredValue(search).trim());
  const found = !wanted
    ? runs
    : runs.filter(({ run, repo }) =>
        fold(
          [
            `${repo.owner}/${repo.name}`,
            run.workflow,
            describeRun(run.workflow, t),
            run.branch,
          ].join(' '),
        ).includes(wanted),
      );
  const groups = groupRuns(found);
  // «Correctas» deja fuera lo cancelado y lo omitido, que sin filtro va con lo que no falla.
  const passing = succeeded(groups.rest);
  const lists = [
    ['failing', shows(filter, 'failing') ? groups.failing : []],
    ['dependabot', shows(filter, 'dependabot') ? groups.dependabot : []],
    ['rest', filter === 'passing' ? passing : filter === 'all' ? groups.rest : []],
  ] as const;
  const pending = shows(filter, 'running') ? groups.pending : [];
  const order = [
    ...pending.map((item) => runKey(item.run.id)),
    ...lists.flatMap(([, each]) =>
      each.flatMap(({ runs: group }) => group.map(({ run }) => runKey(run.id))),
    ),
  ];
  const counts: Record<RunFilter, number> = {
    all: found.length,
    failing: countRuns(groups.failing),
    running: groups.pending.length,
    dependabot: countRuns(groups.dependabot),
    passing: countRuns(passing),
  };
  return { search, setSearch, filter, setFilter, groups, pending, lists, order, counts };
}

export function Runs({
  total,
  view,
  row,
}: {
  /** Cuántas ejecuciones hay sin filtrar. */
  total: number;
  view: ReturnType<typeof useRunGroups>;
  row: (item: CiRun, grouped: boolean) => ReactNode;
}) {
  const { t } = useTranslation();
  const { search, setSearch, filter, setFilter, groups, pending, counts } = view;
  // Si nada falla ni está en marcha, lo que va bien es lo único que hay que ver.
  const calm = counts.failing === 0 && pending.length === 0;
  const [showRest, setShowRest] = useSessionState('ci.showRest', calm);
  // Lo que se enseña de «sin fallos» según el filtro, ya en `lists`.
  const rest = view.lists[2][1];
  const rested = countRuns(rest);
  const nothing = (filter !== 'all' || search.trim() !== '') && view.order.length === 0;

  return (
    <>
      <Toolbar>
        <SearchField
          hideLabel
          label={t('ci.search')}
          placeholder={t('ci.searchHint')}
          value={search}
          onChange={setSearch}
        />
        {filter !== 'all' && (
          <Button onClick={() => setFilter('all')}>
            {t('ci.filter.all')} {counts.all}
          </Button>
        )}
      </Toolbar>
      {nothing && (
        <Empty
          action={
            <Button
              onClick={() => {
                setSearch('');
                setFilter('all');
              }}
            >
              {t('filters.clear')}
            </Button>
          }
        >
          {t('ci.noMatch')}
        </Empty>
      )}
      {shows(filter, 'running') &&
        !nothing &&
        (pending.length === 0 ? (
          <p className={styles['muted']}>{t('ci.nothingRunning')}</p>
        ) : (
          <section className={styles['section']} aria-labelledby="running">
            <div className={styles['heading']}>
              <h2 id="running">
                {t('ci.running')} <span className={styles['total']}>{pending.length}</span>
              </h2>
              <Explain term="runner" />
            </div>
            <List
              id="ci.running"
              label={t('ci.running')}
              items={pending}
              itemKey={({ run }) => run.id}
            >
              {(item) => row(item, false)}
            </List>
          </section>
        ))}
      {shows(filter, 'failing') && !nothing && (
        <section className={styles['section']} aria-labelledby="failing">
          <div className={styles['heading']}>
            <h2 id="failing">
              {t('ci.failing')} <span className={styles['total']}>{counts.failing}</span>
            </h2>
            <Explain term="ci" />
          </div>
          {counts.failing > 0 && <Why>{t('why.ciFailing')}</Why>}
          {total === 0 ? (
            <Empty>{t('ci.empty')}</Empty>
          ) : counts.failing === 0 ? (
            <p className={styles['fine']}>
              <Glyph name="ok" /> {t('ci.noFailures')}
            </p>
          ) : (
            <RepoRunGroups
              list="failing"
              label={t('ci.failing')}
              groups={groups.failing}
              row={row}
            />
          )}
        </section>
      )}
      {shows(filter, 'dependabot') && counts.dependabot > 0 && (
        <section className={styles['section']} aria-labelledby="updates">
          <div className={styles['heading']}>
            <h2 id="updates">
              {t('ci.updates')} <span className={styles['total']}>{counts.dependabot}</span>
            </h2>
            <Explain term="dependabot" />
          </div>
          <Why>{t('why.ciUpdates')}</Why>
          <RepoRunGroups
            list="dependabot"
            label={t('ci.updates')}
            groups={groups.dependabot}
            collapsed={filter !== 'dependabot'}
            row={row}
          />
        </section>
      )}
      {filter === 'passing' && !nothing && (
        <section className={styles['section']} aria-label={t('ci.filter.passing')}>
          <RepoRunGroups list="rest" label={t('ci.filter.passing')} groups={rest} row={row} />
        </section>
      )}
      {filter === 'all' && rested > 0 && (
        <section className={styles['section']} aria-label={t('ci.rest')}>
          <DisclosureButton open={showRest} onClick={() => setShowRest(!showRest)}>
            {t('ci.restCount', { count: rested })}
          </DisclosureButton>
          {showRest && <RepoRunGroups list="rest" label={t('ci.rest')} groups={rest} row={row} />}
        </section>
      )}
    </>
  );
}
