/** El grafo de un repositorio: resumen, cómo se lee y una fila por cambio guardado. */
import { useEffect, useRef, type KeyboardEvent } from 'react';
import { flushSync } from 'react-dom';
import { useTranslation } from 'react-i18next';
import { useInterface } from '../../app/remember';
import { useSession, useSessionState } from '../../app/session';
import type { BranchGraph } from '../../bindings/BranchGraph';
import type { GraphCommit } from '../../bindings/GraphCommit';
import { Age } from '../../components/Age';
import { Badge } from '../../components/Badge';
import { Pager } from '../../components/Pager';
import { showIndex, usePage } from '../../components/pages';
import { RowButton } from '../../components/RowButton';
import { Select } from '../../components/Select';
import { Empty, ErrorState } from '../../components/States';
import { errorCode } from '../../transport/transport';
import { GRAPH_FOCUS_KEY } from '../ci/openGraph';
import { useBranchGraph } from '../ci/queries';
import { GonePanel } from '../detail/DetailPanel';
import { rowElement, useSelection } from '../detail/selection';
import { CiState } from './CiState';
import { CommitDetail } from './CommitDetail';
import styles from './Graph.module.css';
import { GraphDrawing } from './GraphDrawing';
import { assignLanes, type LaneRow } from './lanes';
import { failureStarts, mergedBranch } from './summary';

function Summary({ graph }: { graph: BranchGraph }) {
  const { t } = useTranslation();
  const main = graph.branches.find((branch) => branch.isDefault)?.name;
  const distances = graph.branches.flatMap(({ name, isDefault, ahead, behind }) => {
    if (isDefault || main === undefined || ahead === null) {
      return [];
    }
    if (ahead === 0) {
      return behind ? [t('ci.graph.onlyBehind', { count: behind, branch: name, main })] : [];
    }
    const front = t('ci.graph.ahead', { count: ahead, branch: name, main });
    return [behind ? `${front} ${t('ci.graph.behind', { count: behind })}` : `${front}.`];
  });
  const failures = failureStarts(graph).map(({ commit, branch }) =>
    t('ci.graph.failedSince', { commit: commit.message, branch }),
  );
  const sentences = [...failures, ...distances];
  if (sentences.length === 0) {
    return null;
  }
  return (
    <ul className={styles['summary']} aria-label={t('ci.graph.summary')}>
      {sentences.map((each) => (
        <li key={each}>{each}</li>
      ))}
    </ul>
  );
}

function Legend() {
  const { t } = useTranslation();
  return (
    <ul className={styles['legend']} aria-label={t('ci.graph.legend.label')}>
      {(['dot', 'line', 'join'] as const).map((each) => (
        <li key={each}>
          <svg viewBox="0 0 16 16" aria-hidden="true" focusable="false">
            {each === 'dot' && <circle cx="8" cy="8" r="4" />}
            {each === 'line' && <path d="M8 1v14" />}
            {each === 'join' && <path d="M5 1v14M12 2C12 8 5 6 5 11" />}
          </svg>
          {t(`ci.graph.legend.${each}`)}
        </li>
      ))}
    </ul>
  );
}

function CommitRow({
  commit,
  row,
  merges,
  dimmed,
  selected,
  month,
  broke,
  onOpen,
}: {
  commit: GraphCommit;
  row: LaneRow;
  /** El mes que empieza en esta fila. */
  month: string | null;
  /** En este cambio empezó a fallar una rama. */
  broke: boolean;
  /** Qué une, si es una fusión. */
  merges: string | null;
  dimmed: boolean;
  selected: boolean;
  onOpen: () => void;
}) {
  const { t } = useTranslation();
  return (
    <li className={styles['commit']} data-dimmed={dimmed || undefined}>
      {month && <p className={styles['month']}>{month}</p>}
      <div
        className={styles['row']}
        data-clickable=""
        data-selected={selected ? '' : undefined}
        data-broke={broke || undefined}
      >
        <RowButton rowKey={row.sha} selected={selected} onOpen={onOpen}>
          <span className={styles['message']}>{commit.message}</span>
        </RowButton>
        <span className={styles['meta']}>
          {/* El estado va primero: en estrecho se recorta el final de la línea. */}
          {broke && <Badge tone="danger">{t('ci.graph.broke')}</Badge>}
          {commit.ci && commit.ci.status !== 'noRuns' && <CiState status={commit.ci.status} />}
          {commit.branches.map((name) => (
            <span key={name} className={styles['branch']}>
              <span className="visually-hidden">{t('ci.graph.branch')} </span>
              {name}
            </span>
          ))}
          {commit.pullRequest && (
            <span>{t('ci.graph.pr', { number: commit.pullRequest.number })}</span>
          )}
          {merges && <span>{merges}</span>}
          {commit.author && <span>{commit.author}</span>}
        </span>
        <span className={styles['date']}>
          <Age at={commit.date} />
        </span>
      </div>
    </li>
  );
}

/** El nombre del mes en las filas donde se pasa a uno anterior. */
function monthStarts(commits: readonly GraphCommit[], locale: string): (string | null)[] {
  const format = new Intl.DateTimeFormat(locale, { month: 'long', year: 'numeric' });
  let shown = Infinity;
  return commits.map(({ date }) => {
    if (date === null) {
      return null;
    }
    const day = new Date(date * 1000);
    const month = day.getFullYear() * 12 + day.getMonth();
    // El orden es el del grafo, no el de las fechas: un mes ya puesto no se repite.
    if (month >= shown) {
      return null;
    }
    shown = month;
    return format.format(day);
  });
}

function Drawn({ graph }: { graph: BranchGraph }) {
  const { t, i18n } = useTranslation();
  const session = useSession();
  const { pageSize } = useInterface();
  const { repo, commits, branches } = graph;
  const [highlight, setHighlight] = useSessionState(`graph.highlight.${repo.id}`, '');
  const list = useRef<HTMLUListElement>(null);
  const lanes = assignLanes(commits, branches);
  const byRow = new Map(lanes.rows.map((row) => [row.sha, row]));
  const listId = `graph.${repo.id}`;
  const { page, size, setPage, setSize } = usePage(listId, commits.length);
  const first = page * size;
  const shown = lanes.rows.slice(first, first + size);
  const order = commits.map((commit) => commit.sha);
  const months = monthStarts(commits.slice(first, first + size), i18n.language);
  const broken = new Set(failureStarts(graph).map(({ commit }) => commit.sha));
  const selection = useSelection('graph', order, (sha) =>
    showIndex(session, listId, order.indexOf(sha), pageSize),
  );
  const current = commits.findIndex((commit) => commit.sha === selection.selected);
  const open = commits[current];
  const dimmed = (row: LaneRow) => highlight !== '' && row.branch !== highlight;

  // Al venir de una ejecución, se va a su commit y allí se queda el foco.
  useEffect(() => {
    const wanted = session.get(GRAPH_FOCUS_KEY);
    if (typeof wanted !== 'string') {
      return;
    }
    session.set(GRAPH_FOCUS_KEY, null);
    const index = commits.findIndex((commit) => commit.sha === wanted);
    if (index >= 0) {
      flushSync(() => showIndex(session, listId, index, pageSize));
      const row = rowElement(wanted);
      row?.focus();
      row?.scrollIntoView?.({ block: 'center' });
    }
  }, [session, commits, listId, pageSize]);

  const merges = (row: LaneRow, commit: GraphCommit) => {
    const others = commit.parents.slice(1);
    if (others.length === 0) {
      return null;
    }
    const from = [
      ...new Set(
        others.flatMap((sha) => {
          const name = byRow.get(sha)?.branch;
          return name && name !== row.branch ? [name] : [];
        }),
      ),
    ];
    const named = from.length > 0 ? from.join(', ') : mergedBranch(commit.message);
    return named && row.branch
      ? t('ci.graph.joins', { from: named, into: row.branch })
      : t('ci.graph.joinsUnknown');
  };

  // Con el detalle abierto las flechas las mueve el panel; sin él, pasan de fila en fila.
  const onKeyDown = (event: KeyboardEvent) => {
    const step = event.key === 'ArrowDown' ? 1 : event.key === 'ArrowUp' ? -1 : 0;
    const sha = (event.target as HTMLElement).dataset['row'];
    if (step === 0 || selection.selected !== null || sha === undefined) {
      return;
    }
    const next = order[order.indexOf(sha) + step];
    event.preventDefault();
    if (next === undefined) {
      return;
    }
    flushSync(() => showIndex(session, listId, order.indexOf(next), size));
    rowElement(next)?.focus();
  };

  return (
    <>
      <Summary graph={graph} />
      <Legend />
      <div className={styles['controls']}>
        <Select
          label={t('ci.graph.highlight')}
          value={highlight}
          options={[
            ['', t('ci.graph.allBranches')] as const,
            ...branches.map((branch) => [branch.name, branch.name] as const),
          ]}
          onChange={setHighlight}
        />
      </div>
      {graph.truncated && <p className={styles['note']}>{t('ci.graph.truncated')}</p>}
      {graph.moreBranches && <p className={styles['note']}>{t('ci.graph.moreBranches')}</p>}
      <div className={styles['graph']}>
        {/* Con más carriles de los que caben, se desplaza solo el dibujo. */}
        <div className={styles['lanes']}>
          <GraphDrawing
            rows={shown}
            width={lanes.width}
            dimmed={dimmed}
            gaps={months.map((month) => month !== null)}
          />
        </div>
        <ul
          ref={list}
          className={styles['commits']}
          aria-label={t('ci.graph.list')}
          onKeyDown={onKeyDown}
        >
          {shown.map((row, index) => {
            const commit = commits[first + index]!;
            return (
              <CommitRow
                key={row.sha}
                commit={commit}
                row={row}
                merges={merges(row, commit)}
                dimmed={dimmed(row)}
                selected={selection.selected === row.sha}
                month={months[index]!}
                broke={broken.has(row.sha)}
                onOpen={() => selection.open(row.sha)}
              />
            );
          })}
        </ul>
      </div>
      {commits.length > 25 && (
        <Pager
          label={t('ci.graph.list')}
          total={commits.length}
          page={page}
          size={size}
          onSize={setSize}
          onPage={(next) => {
            flushSync(() => setPage(next));
            const row = list.current?.querySelector<HTMLElement>('[data-row]');
            row?.scrollIntoView?.({ block: 'start' });
            row?.focus({ preventScroll: true });
          }}
        />
      )}
      {open && (
        <CommitDetail
          commit={open}
          repo={repo}
          branch={byRow.get(open.sha)?.branch ?? null}
          selection={selection}
        />
      )}
      {selection.selected !== null && !open && <GonePanel selection={selection} />}
    </>
  );
}

export function Graph({ repoId }: { repoId: string }) {
  const { t } = useTranslation();
  const query = useBranchGraph(repoId);
  if (query.isError) {
    const code = errorCode(query.error);
    return code === 'forbidden' ? (
      <Empty>{t('ci.graph.noPermission')}</Empty>
    ) : (
      <ErrorState code={code} onRetry={() => void query.refetch()} />
    );
  }
  if (!query.data) {
    return (
      <p className={styles['note']} role="status">
        {t('ci.graph.loading')}
      </p>
    );
  }
  return query.data.commits.length === 0 ? (
    <Empty>{t('ci.graph.empty')}</Empty>
  ) : (
    <Drawn graph={query.data} />
  );
}
