/** El grafo de un repositorio: ramas y versiones a un lado, y los cambios guardados en filas de una línea. */
import {
  useCallback,
  useDeferredValue,
  useEffect,
  useMemo,
  useRef,
  useState,
  type KeyboardEvent,
} from 'react';
import { flushSync } from 'react-dom';
import { useTranslation } from 'react-i18next';
import { useInterface } from '../../app/remember';
import { useSession, useSessionState } from '../../app/session';
import type { BranchGraph } from '../../bindings/BranchGraph';
import type { GraphCommit } from '../../bindings/GraphCommit';
import { Icon } from '../../components/Icon';
import { Pager } from '../../components/Pager';
import { showIndex, usePage } from '../../components/pages';
import { Empty, ErrorState } from '../../components/States';
import { fold } from '../../format/text';
import { errorCode } from '../../transport/transport';
import { GRAPH_FOCUS_KEY } from '../ci/openGraph';
import { useBranchGraph } from '../ci/queries';
import { GonePanel } from '../detail/DetailPanel';
import { rowElement, useSelection } from '../detail/selection';
import { BranchPanel } from './BranchPanel';
import { CommitDetail } from './CommitDetail';
import { CommitRow } from './CommitRow';
import { CommitSearch } from './CommitSearch';
import styles from './Graph.module.css';
import { shownLanes } from './GraphDrawing';
import { assignLanes, type LaneRow } from './lanes';
import { failureStarts, mergedBranch } from './summary';

/** La única frase: dónde empezó el fallo. Si fallan varias ramas, manda la principal. */
function useFailure(graph: BranchGraph) {
  return useMemo(() => {
    const starts = failureStarts(graph);
    const main = graph.branches.find((branch) => branch.isDefault)?.name;
    return {
      first: starts.find(({ branch }) => branch === main) ?? starts[0],
      broken: new Set(starts.map(({ commit }) => commit.sha)),
    };
  }, [graph]);
}

/** En qué filas está lo buscado: mensaje, autor o sha. */
function findCommits(commits: readonly GraphCommit[], query: string): number[] {
  const wanted = fold(query.trim());
  return wanted === ''
    ? []
    : commits.flatMap(({ message, author, sha }, index) =>
        fold(message).includes(wanted) ||
        fold(author ?? '').includes(wanted) ||
        sha.startsWith(wanted)
          ? [index]
          : [],
      );
}

function Drawn({ graph }: { graph: BranchGraph }) {
  const { t } = useTranslation();
  const session = useSession();
  const { pageSize } = useInterface();
  const { repo, commits, branches } = graph;
  const [highlight, setHighlight] = useSessionState(`graph.highlight.${repo.id}`, '');
  const [search, setSearch] = useSessionState(`graph.search.${repo.id}`, '');
  const [at, setAt] = useState(0);
  const query = useDeferredValue(search);
  const list = useRef<HTMLUListElement>(null);
  // Los carriles salen del grafo: escribir o elegir una rama no los vuelve a calcular.
  const lanes = useMemo(() => assignLanes(commits, branches), [commits, branches]);
  const { byRow, tips, order, shas } = useMemo(() => {
    const byRow = new Map(lanes.rows.map((row) => [row.sha, row]));
    return {
      byRow,
      tips: new Map(
        branches.flatMap(({ sha }) => {
          const row = byRow.get(sha);
          return row ? [[sha, row.lane] as const] : [];
        }),
      ),
      order: commits.map((commit) => commit.sha),
      shas: new Map(commits.map((commit, index) => [commit.sha, index])),
    };
  }, [lanes, commits, branches]);
  /** Lo que no se atenúa; `null` si no hay rama elegida (o ya no existe). */
  const lit = useMemo(() => {
    const chosen = branches.find((branch) => branch.name === highlight);
    if (!chosen) {
      return null;
    }
    const own = lanes.rows.filter((row) => row.branch === highlight).map((row) => row.sha);
    const line = new Set(own);
    // Si comparte punta con otra, sus cambios se atribuyen a esa: se sigue su historia desde la punta.
    let next: string | undefined = own.length === 0 ? chosen.sha : undefined;
    while (next !== undefined && !line.has(next)) {
      line.add(next);
      next = commits[shas.get(next) ?? -1]?.parents[0];
    }
    return line;
  }, [branches, commits, highlight, lanes, shas]);
  const found = useMemo(() => findCommits(commits, query), [commits, query]);
  const matches = useMemo(() => new Set(found), [found]);
  const failure = useFailure(graph);
  const listId = `graph.${repo.id}`;
  const { page, size, setPage, setSize } = usePage(listId, commits.length);
  const first = page * size;
  const shown = lanes.rows.slice(first, first + size);
  const selection = useSelection('graph', order, (sha) =>
    showIndex(session, listId, shas.get(sha) ?? 0, pageSize),
  );
  const open = commits[shas.get(selection.selected ?? '') ?? -1];
  const step = Math.min(at, Math.max(0, found.length - 1));

  // La fila se crea una vez y no depende de quién esté elegido.
  const select = useRef(selection.open);
  useEffect(() => {
    select.current = selection.open;
  });
  const onOpen = useCallback((sha: string) => select.current(sha), []);

  /** Pone a la vista la fila de un cambio, con su página. */
  const reveal = (sha: string, focus: boolean) => {
    const index = shas.get(sha);
    if (index === undefined) {
      return;
    }
    flushSync(() => showIndex(session, listId, index, size));
    const row = rowElement(sha);
    if (focus) {
      row?.focus();
    }
    row?.scrollIntoView?.({ block: focus ? 'center' : 'nearest' });
  };

  const goTo = (index: number) => {
    setAt(index);
    const commit = commits[found[index]!];
    if (commit) {
      reveal(commit.sha, false);
    }
  };

  // Al venir de una ejecución, se va a su commit y allí se queda el foco.
  useEffect(() => {
    const wanted = session.get(GRAPH_FOCUS_KEY);
    if (typeof wanted !== 'string') {
      return;
    }
    session.set(GRAPH_FOCUS_KEY, null);
    const index = shas.get(wanted);
    if (index !== undefined) {
      flushSync(() => showIndex(session, listId, index, pageSize));
      const row = rowElement(wanted);
      row?.focus();
      row?.scrollIntoView?.({ block: 'center' });
    }
  }, [session, shas, listId, pageSize]);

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
    const delta = event.key === 'ArrowDown' ? 1 : event.key === 'ArrowUp' ? -1 : 0;
    const sha = (event.target as HTMLElement).dataset['row'];
    if (delta === 0 || selection.selected !== null || sha === undefined) {
      return;
    }
    const next = order[(shas.get(sha) ?? 0) + delta];
    event.preventDefault();
    if (next !== undefined) {
      reveal(next, false);
      rowElement(next)?.focus();
    }
  };

  return (
    <>
      {failure.first && (
        <button
          type="button"
          className={styles['failure']}
          onClick={() => reveal(failure.first!.commit.sha, true)}
        >
          <Icon tone="danger" />
          <span>
            {t('ci.graph.failedSince', {
              commit: failure.first.commit.message,
              branch: failure.first.branch,
            })}
          </span>
        </button>
      )}
      <CommitSearch
        value={search}
        at={step}
        total={found.length}
        onChange={(value) => {
          setSearch(value);
          setAt(0);
          const index = findCommits(commits, value)[0];
          if (index !== undefined) {
            flushSync(() => showIndex(session, listId, index, size));
          }
        }}
        onStep={(delta) => {
          if (found.length > 0) {
            goTo((step + delta + found.length) % found.length);
          }
        }}
      />
      {graph.truncated && <p className={styles['note']}>{t('ci.graph.truncated')}</p>}
      <div className={styles['workspace']}>
        <div className={styles['columns']}>
          <BranchPanel
            graph={graph}
            lanes={tips}
            highlight={highlight}
            onHighlight={(name) => {
              setHighlight(name);
              const tip = branches.find((branch) => branch.name === name)?.sha;
              if (tip !== undefined) {
                reveal(tip, false);
              }
            }}
            onTag={(sha) => reveal(sha, true)}
          />
          <div className={styles['history']}>
            <div className={styles['graph']}>
              <div className={styles['header']} aria-hidden="true">
                <span className={styles['refs']}>{t('ci.graph.column.refs')}</span>
                <span className={styles['drawing']} data-lanes={shownLanes(lanes.width)} />
                <span className={styles['headMessage']}>{t('ci.graph.column.message')}</span>
                <span className={styles['ci']}>{t('ci.graph.column.ci')}</span>
                <span className={styles['author']}>{t('ci.graph.column.author')}</span>
                <span className={styles['sha']}>{t('ci.graph.column.sha')}</span>
                <span className={styles['date']}>{t('ci.graph.column.date')}</span>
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
                      width={lanes.width}
                      merges={merges(row, commit)}
                      dimmed={lit !== null && !lit.has(row.sha)}
                      selected={selection.selected === row.sha}
                      match={matches.has(first + index)}
                      current={found[step] === first + index}
                      broke={failure.broken.has(row.sha)}
                      onOpen={onOpen}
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
          </div>
        </div>
      </div>
      {open && (
        <CommitDetail
          commit={open}
          repo={repo}
          branch={byRow.get(open.sha)?.branch ?? null}
          parents={open.parents.flatMap((sha) => commits[shas.get(sha) ?? -1] ?? [])}
          selection={selection}
          onParent={(sha) => {
            flushSync(() => showIndex(session, listId, shas.get(sha)!, size));
            selection.open(sha);
            rowElement(sha)?.scrollIntoView?.({ block: 'nearest' });
          }}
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
