/**
 * La historia del repositorio con sus carriles. Una sola parada de tabulador: dentro se va con las flechas. La primera
 * fila, si hay cambios sin guardar, son ellos.
 */
import {
  memo,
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
import type { LocalCommit } from '../../bindings/LocalCommit';
import { Empty, Loading } from '../../components/States';
import { dateTime, shortDate } from '../../format/format';
import { useNowText } from '../../format/now';
import { fold } from '../../format/text';
import { errorCode } from '../../transport/transport';
import { CommitSearch } from '../graph/CommitSearch';
import { GraphDrawing, laneClass } from '../graph/GraphDrawing';
import { assignLanes, type LaneRow } from '../graph/lanes';
import { initials } from '../graph/refs';
import { GitError } from './Problem';
import { useGit } from './context';
import { GitIcon } from './GitIcon';
import styles from './History.module.css';
import { HISTORY_LIMIT, useHistory } from './queries';
import { gap, useVirtual } from './useVirtual';

/** La fila de los cambios sin guardar. */
export const CHANGES = '';

const SHOWN_REFS = 2;

function Refs({ commit, lane }: { commit: LocalCommit; lane: number }) {
  const { t } = useTranslation();
  const { state } = useGit();
  const refs = [
    ...commit.branches.map((name) => ({ name, kind: 'branch' as const })),
    ...commit.remoteBranches.map((name) => ({ name, kind: 'remote' as const })),
    ...commit.tags.map((name) => ({ name, kind: 'tag' as const })),
  ];
  if (refs.length === 0) {
    return null;
  }
  return (
    <span className={styles['refs']}>
      {refs.slice(0, SHOWN_REFS).map(({ name, kind }) => {
        const current = kind === 'branch' && name === state.repo.branch;
        return (
          <span
            key={`${kind}${name}`}
            className={`${styles['ref']} ${laneClass(lane)}`}
            data-kind={kind}
            data-current={current || undefined}
            title={name}
          >
            {kind === 'tag' && <GitIcon name="tag" />}
            {current && <span aria-hidden="true">✓</span>}
            <span className="visually-hidden">
              {t(current ? 'git.history.current' : `git.history.${kind}`)}{' '}
            </span>
            <span className={styles['refName']}>{name}</span>
          </span>
        );
      })}
      {/* En estrecho solo cabe la primera: el número dice cuántas faltan en cada caso. */}
      {(['wide', 'narrow'] as const).map((fit) => {
        const hidden = refs.slice(fit === 'wide' ? SHOWN_REFS : 1);
        const names = hidden.map(({ name }) => name).join(', ');
        return (
          hidden.length > 0 && (
            <span key={fit} className={styles['more']} data-fit={fit} title={names}>
              <span aria-hidden="true">+{hidden.length}</span>
              <span className="visually-hidden">{names}</span>
            </span>
          )
        );
      })}
    </span>
  );
}

function Day({ at }: { at: number }) {
  const { i18n } = useTranslation();
  const text = useNowText((now) => shortDate(at, now, i18n.language));
  return (
    <time className={styles['date']} title={dateTime(at, i18n.language)}>
      {text}
    </time>
  );
}

const Row = memo(function Row({
  commit,
  row,
  width,
  index,
  total,
  selected,
  focusable,
  match,
  onSelect,
}: {
  commit: LocalCommit;
  row: LaneRow;
  width: number;
  index: number;
  total: number;
  selected: boolean;
  focusable: boolean;
  match: boolean;
  onSelect: (sha: string) => void;
}) {
  const { t } = useTranslation();
  return (
    <li data-vrow="" aria-posinset={index + 1} aria-setsize={total}>
      <button
        type="button"
        className={styles['row']}
        data-sha={commit.sha}
        data-match={match || undefined}
        aria-current={selected ? 'true' : undefined}
        tabIndex={focusable ? 0 : -1}
        title={commit.message}
        onClick={() => onSelect(commit.sha)}
      >
        <GraphDrawing row={row} width={width} />
        <span className={styles['subject']}>
          <Refs commit={commit} lane={row.lane} />
          <span className={styles['message']}>{commit.message}</span>
        </span>
        {commit.parents.length > 1 && (
          <span className="visually-hidden">{t('git.history.merge')}</span>
        )}
        <span className={styles['author']} title={commit.author}>
          <span aria-hidden="true">{initials(commit.author)}</span>
          <span className="visually-hidden">{t('git.history.by', { author: commit.author })}</span>
        </span>
        <code className={styles['sha']}>{commit.sha.slice(0, 7)}</code>
        <Day at={commit.date} />
      </button>
    </li>
  );
});

export interface Reveal {
  sha: string;
}

export const History = memo(function History({
  selected,
  reveal,
  onSelect,
}: {
  /** El sha elegido, `CHANGES` o `null`. */
  selected: string | null;
  /** Lo que hay que poner a la vista; cambia de objeto cada vez que se pide. */
  reveal: Reveal | null;
  onSelect: (sha: string) => void;
}) {
  const { t } = useTranslation();
  const { state } = useGit();
  const query = useHistory(state);
  const commits = query.data?.commits;
  const { branches, remoteBranches, repo } = state;

  const graph = useMemo(() => {
    const tips = [...branches, ...remoteBranches].map(({ name, sha }) => ({
      name,
      sha,
      isDefault: name === 'main' || name === 'master',
    }));
    const lanes = assignLanes(commits ?? [], tips);
    return {
      lanes,
      index: new Map((commits ?? []).map((commit, at) => [commit.sha, at])),
    };
  }, [commits, branches, remoteBranches]);

  const changes = repo.changed > 0 ? 1 : 0;
  const count = (commits?.length ?? 0) + changes;
  const virtual = useVirtual(count);
  const { scroller } = virtual;
  const [search, setSearch] = useState('');
  const wanted = fold(useDeferredValue(search).trim());
  const [at, setAt] = useState(0);
  const found = useMemo(
    () =>
      wanted === ''
        ? []
        : (commits ?? []).flatMap(({ message, author, sha }, index) =>
            fold(message).includes(wanted) ||
            fold(author).includes(wanted) ||
            sha.startsWith(wanted)
              ? [index]
              : [],
          ),
    [commits, wanted],
  );
  const matches = useMemo(() => new Set(found), [found]);
  const step = Math.min(at, Math.max(0, found.length - 1));

  const keyAt = (row: number) =>
    changes === 1 && row === 0 ? CHANGES : commits?.[row - changes]?.sha;
  const rowOf = (sha: string) =>
    sha === CHANGES ? 0 : (graph.index.get(sha) ?? -changes) + changes;
  // La parada de tabulador: la elegida si está dibujada; si no, la primera a la vista.
  const chosen = selected === null ? -1 : rowOf(selected);
  const stop = chosen >= virtual.first && chosen < virtual.last ? chosen : virtual.first;

  const element = (sha: string) =>
    [...(scroller.current?.querySelectorAll<HTMLElement>('[data-sha]') ?? [])].find(
      (each) => each.dataset['sha'] === sha,
    );

  const select = useRef(onSelect);
  useEffect(() => {
    select.current = onSelect;
  });
  const choose = useCallback((sha: string) => select.current(sha), []);

  const { reveal: show } = virtual;
  const shown = useRef<Reveal | null>(null);
  useEffect(() => {
    // Una vez por petición, en cuanto la historia está.
    const index = reveal ? graph.index.get(reveal.sha) : undefined;
    if (reveal && index !== undefined && shown.current !== reveal) {
      shown.current = reveal;
      show(index + changes, true);
    }
  }, [reveal, graph, changes, show]);

  const goTo = (next: number) => {
    setAt(next);
    const index = found[next];
    if (index !== undefined) {
      virtual.reveal(index + changes, true);
    }
  };

  const onKeyDown = (event: KeyboardEvent) => {
    const sha = (event.target as HTMLElement).dataset['sha'];
    if (sha === undefined) {
      return;
    }
    const from = rowOf(sha);
    const page = 10;
    const next = {
      ArrowDown: from + 1,
      ArrowUp: from - 1,
      PageDown: from + page,
      PageUp: from - page,
      Home: 0,
      End: count - 1,
    }[event.key];
    if (next === undefined) {
      return;
    }
    event.preventDefault();
    const target = Math.max(0, Math.min(count - 1, next));
    const key = keyAt(target);
    if (key !== undefined) {
      flushSync(() => virtual.reveal(target));
      element(key)?.focus();
    }
  };

  if (query.isError) {
    return <GitError code={errorCode(query.error)} onRetry={() => void query.refetch()} />;
  }
  if (!commits) {
    return <Loading />;
  }

  const rows = [];
  for (let index = virtual.first; index < virtual.last; index += 1) {
    if (changes === 1 && index === 0) {
      rows.push(
        <li key="changes" data-vrow="" aria-posinset={1} aria-setsize={count}>
          <button
            type="button"
            className={`${styles['row']} ${styles['uncommitted']}`}
            data-sha={CHANGES}
            aria-current={selected === CHANGES ? 'true' : undefined}
            tabIndex={stop === 0 ? 0 : -1}
            onClick={() => choose(CHANGES)}
          >
            <span className={styles['pending']} aria-hidden="true" />
            <span className={styles['message']}>
              {t('git.history.changes', { count: repo.changed })}
            </span>
          </button>
        </li>,
      );
      continue;
    }
    const at = index - changes;
    const commit = commits[at];
    const row = graph.lanes.rows[at];
    if (commit && row) {
      rows.push(
        <Row
          key={commit.sha}
          commit={commit}
          row={row}
          width={graph.lanes.width}
          index={index}
          total={count}
          selected={selected === commit.sha}
          focusable={stop === index}
          match={matches.has(at)}
          onSelect={choose}
        />,
      );
    }
  }

  return (
    <div className={styles['history']}>
      <CommitSearch
        hideLabel
        value={search}
        at={step}
        total={found.length}
        onChange={(value) => {
          setSearch(value);
          setAt(0);
          const text = fold(value.trim());
          const index = commits.findIndex(
            ({ message, author, sha }) =>
              fold(message).includes(text) || fold(author).includes(text) || sha.startsWith(text),
          );
          if (text !== '' && index >= 0) {
            virtual.reveal(index + changes, true);
          }
        }}
        onStep={(delta) => {
          if (found.length > 0) {
            goTo((step + delta + found.length) % found.length);
          }
        }}
      />
      <div ref={scroller} className={styles['scroll']}>
        {count === 0 ? (
          <Empty glyph="branch">{t('git.history.empty')}</Empty>
        ) : (
          <>
            <div ref={gap(virtual.before)} />
            <ul
              className={styles['list']}
              aria-label={t('git.history.label')}
              onKeyDown={onKeyDown}
            >
              {rows}
            </ul>
            <div ref={gap(virtual.after)} />
          </>
        )}
        {query.data?.truncated && (
          <p className={styles['note']}>{t('git.history.truncated', { count: HISTORY_LIMIT })}</p>
        )}
      </div>
    </div>
  );
});
