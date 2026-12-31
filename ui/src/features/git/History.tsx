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
import { useQuery } from '@tanstack/react-query';
import { flushSync } from 'react-dom';
import { useTranslation } from 'react-i18next';
import type { LocalCommit } from '../../bindings/LocalCommit';
import { Button } from '../../components/Button';
import { Empty, Loading } from '../../components/States';
import { dateTime, shortDate } from '../../format/format';
import { useNowText } from '../../format/now';
import { useSessionState } from '../../app/session';
import { fold } from '../../format/text';
import { errorCode, useTransport } from '../../transport/transport';
import { CommitSearch } from '../graph/CommitSearch';
import { GraphDrawing, laneClass } from '../graph/GraphDrawing';
import { assignLanes, type LaneRow } from '../graph/lanes';
import { initials } from '../graph/refs';
import { ActionButton } from './Action';
import { GitError } from './Problem';
import { useGit } from './context';
import { GitIcon } from './GitIcon';
import styles from './History.module.css';
import { FloatingMenu, Menu } from './Menu';
import { useCommitItems } from './tools/commitItems';
import { firstParentRun } from './tools/range';
import { hiddenNames, lineOf, narrowed, visibleCommits } from './tools/graph';
import { useHighlightedTip } from './tools/highlight';
import { COLUMNS, useBranchView, useColumns } from './tools/view';
import { focusedKey, HISTORY_LIMIT, signature, useHistory } from './queries';
import { gap, useVirtual } from './useVirtual';

const searchBox = () => document.querySelector<HTMLElement>('input[aria-keyshortcuts="/"]');

/** La fila de los cambios sin guardar. */
export const CHANGES = '';

const SHOWN_REFS = 2;

function Refs({
  commit,
  lane,
  hidden,
}: {
  commit: LocalCommit;
  lane: number;
  hidden: ReadonlySet<string>;
}) {
  const { t } = useTranslation();
  const { state } = useGit();
  // La rama en la que se está, siempre a la vista aunque no quepan todas.
  const isCurrent = (name: string) => name === state.repo.branch;
  const refs = [
    ...[
      ...commit.branches.filter(isCurrent),
      ...commit.branches.filter((name) => !isCurrent(name)),
    ].map((name) => ({ name, kind: 'branch' as const })),
    ...commit.remoteBranches.map((name) => ({ name, kind: 'remote' as const })),
    ...commit.tags.map((name) => ({ name, kind: 'tag' as const })),
  ].filter(({ name, kind }) => kind === 'tag' || !hidden.has(name));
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
            data-branch={kind === 'tag' ? undefined : name}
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

/** Por lo que dice, quién o el identificador; `autor:` busca solo por quién. */
function matching({ message, author, sha }: LocalCommit, wanted: string): boolean {
  if (AUTHOR_FILTER.test(wanted)) {
    return fold(author).includes(wanted.replace(AUTHOR_FILTER, ''));
  }
  return fold(message).includes(wanted) || fold(author).includes(wanted) || sha.startsWith(wanted);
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
  marked,
  dim,
  hidden,
  quiet,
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
  /** Marcado para copiar varios a la vez. */
  marked: boolean;
  /** Fuera de la rama que se señala o del autor que se busca. */
  dim: boolean;
  hidden: ReadonlySet<string>;
  /** Con el menú abierto, sin la etiqueta emergente: lo taparía. */
  quiet: boolean;
  onSelect: (sha: string, modifiers: Modifiers) => void;
}) {
  const { t } = useTranslation();
  // En la fila, la primera línea; el resto del mensaje, atenuado si sobra sitio. Entero está en el panel del commit.
  const [subject = '', ...rest] = commit.message.split('\n').filter((line) => line.trim() !== '');
  return (
    <li data-vrow="" aria-posinset={index + 1} aria-setsize={total}>
      <button
        type="button"
        className={styles['row']}
        data-sha={commit.sha}
        data-match={match || undefined}
        data-marked={marked || undefined}
        data-dim={dim || undefined}
        aria-current={selected ? 'true' : undefined}
        tabIndex={focusable ? 0 : -1}
        title={quiet ? undefined : [subject, ...rest.slice(0, 2)].join('\n')}
        onClick={(event) => onSelect(commit.sha, event)}
      >
        <GraphDrawing row={row} width={width} />
        <span className={styles['subject']}>
          <Refs commit={commit} lane={row.lane} hidden={hidden} />
          <span className={styles['message']}>
            {subject}
            {rest.length > 0 && <span className={styles['rest']}> {rest.join(' ')}</span>}
          </span>
        </span>
        {marked && <span className="visually-hidden">{t('git.history.marked')}</span>}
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

interface Modifiers {
  shiftKey: boolean;
  ctrlKey: boolean;
  metaKey: boolean;
}

const NONE: ReadonlySet<string> = new Set();
const AUTHOR_FILTER = /^(?:autor|author):\s*/;
/** Lo que no cabe en una fila de git de una vez: el núcleo no copia más. */
const MAX_MARKED = 200;

export const History = memo(function History({
  selected,
  reveal,
  comparing,
  onStopComparing,
  onSelect,
}: {
  /** El sha elegido como primer lado de una comparación; el siguiente clic es el otro. */
  comparing: string | null;
  onStopComparing: () => void;
  /** El sha elegido, `CHANGES` o `null`. */
  selected: string | null;
  /** Lo que hay que poner a la vista; cambia de objeto cada vez que se pide. */
  reveal: Reveal | null;
  onSelect: (sha: string) => void;
}) {
  const { t } = useTranslation();
  const { state, running, act, openCompare } = useGit();
  const transport = useTransport();
  const query = useHistory(state);
  const [focused, setFocused] = useSessionState(focusedKey(state.repo.id), false);
  const all = query.data?.commits;
  const { branches, remoteBranches, repo } = state;
  const { view, showAll } = useBranchView(repo.id);
  const { shown: columns, toggle: toggleColumn } = useColumns();
  const commits = useMemo(() => all && visibleCommits(all, state, view), [all, state, view]);
  const hidden = useMemo(() => hiddenNames(state, view), [state, view]);
  const tip = useHighlightedTip();
  const line = useMemo(() => (tip === null ? null : lineOf(commits ?? [], tip)), [commits, tip]);
  const commitItems = useCommitItems();
  const [marked, setMarked] = useState<ReadonlySet<string>>(NONE);
  const [menu, setMenu] = useState<{ sha: string; x: number; y: number } | null>(null);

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
  const byAuthor = AUTHOR_FILTER.test(wanted);
  // El texto que se ha pedido buscar en el código; al escribir otra cosa, se vuelve a buscar por mensaje.
  const [code, setCode] = useState<string | null>(null);
  const coded = useQuery({
    queryKey: ['git', 'code', repo.id, signature(state), code],
    queryFn: () => transport.searchLocalCode(repo.id, code!),
    enabled: code !== null,
    staleTime: 60_000,
  });
  const inCode = useMemo(
    () => (code === null ? null : new Set(coded.data?.shas)),
    [code, coded.data],
  );
  const found = useMemo(
    () =>
      wanted === ''
        ? []
        : inCode !== null
          ? (commits ?? []).flatMap((commit, index) => (inCode.has(commit.sha) ? [index] : []))
          : (commits ?? []).flatMap((commit, index) => (matching(commit, wanted) ? [index] : [])),
    [commits, wanted, inCode],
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

  /** Clic: elegir. Con Mayús, comparar con el elegido; con Ctrl, marcar para copiar varios. */
  const click = (sha: string, { shiftKey, ctrlKey, metaKey }: Modifiers) => {
    if ((ctrlKey || metaKey) && sha !== CHANGES) {
      const next = new Set(marked);
      if (next.has(sha)) {
        next.delete(sha);
      } else {
        next.add(sha);
      }
      setMarked(next);
    } else if (shiftKey && selected !== null && selected !== sha && !comparing) {
      const [one, other] = [selected, sha];
      if (one === CHANGES || other === CHANGES) {
        openCompare(one === CHANGES ? other : one, null);
      } else {
        // La más antigua primero: así «añadido» y «quitado» se leen hacia delante.
        const older = rowOf(one) > rowOf(other) ? one : other;
        openCompare(older, older === one ? other : one);
      }
    } else {
      setMarked(NONE);
      onSelect(sha);
    }
  };
  const select = useRef(click);
  useEffect(() => {
    select.current = click;
  });
  const choose = useCallback(
    (sha: string, modifiers: Modifiers) => select.current(sha, modifiers),
    [],
  );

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
    if (event.ctrlKey || event.metaKey || event.altKey) {
      return;
    }
    const next = {
      // Como en GitKraken y en el correo: J baja, K sube.
      j: from + 1,
      k: from - 1,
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
      flushSync(() => {
        virtual.reveal(target);
        if (event.shiftKey && key !== CHANGES) {
          setMarked(new Set([...marked, ...(sha === CHANGES ? [] : [sha]), key]));
        }
      });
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
            onClick={(event) => choose(CHANGES, event)}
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
          marked={marked.has(commit.sha)}
          dim={line ? !line.has(commit.sha) : (byAuthor || code !== null) && !matches.has(at)}
          hidden={hidden}
          quiet={menu !== null}
          onSelect={choose}
        />,
      );
    }
  }

  // Del más antiguo al más nuevo, que es como se copian.
  const picks = (commits ?? []).filter(({ sha }) => marked.has(sha)).reverse();
  const together = picks.length > 1 ? firstParentRun(picks) : null;
  const menuCommit = menu && commits?.find(({ sha }) => sha === menu.sha);
  const searchable = search.trim().length >= 2 && !byAuthor;
  const banner =
    searchable || comparing !== null || picks.length > 0 || focused || narrowed(view) ? (
      <div className={styles['banners']}>
        {searchable && code === null && (
          <p className={styles['offer']}>
            <Button
              title={t('git.history.code.hint')}
              onClick={() => {
                setCode(search.trim());
                setAt(0);
                // Este botón desaparece: desde la caja, Intro recorre lo encontrado.
                searchBox()?.focus();
              }}
            >
              {t('git.history.code.go', { text: search.trim() })}
            </Button>
          </p>
        )}
        {searchable && code !== null && (
          <p className={styles['banner']} role="status">
            {coded.isFetching ? (
              t('git.history.code.looking')
            ) : coded.isError ? (
              t('git.history.code.failed')
            ) : (
              <>
                <span>
                  {t('git.history.code.found', { count: coded.data?.shas.length ?? 0, text: code })}
                  {(coded.data?.shas.length ?? 0) > found.length &&
                    ` ${t('git.history.code.unseen', { count: coded.data!.shas.length - found.length })}`}
                  {coded.data?.complete === false &&
                    ` ${t('git.history.code.partial', { count: coded.data.searched })}`}
                </span>
                <Button
                  onClick={() => {
                    setCode(null);
                    searchBox()?.focus();
                  }}
                >
                  {t('git.history.code.back')}
                </Button>
              </>
            )}
          </p>
        )}
        {comparing !== null && (
          <p className={styles['banner']}>
            <span>{t('git.compare.picking', { sha: comparing.slice(0, 7) })}</span>
            <Button onClick={onStopComparing}>{t('git.confirm.cancel')}</Button>
          </p>
        )}
        {picks.length > 0 && (
          <p className={styles['banner']}>
            <span>{t('git.history.picked', { count: picks.length })}</span>
            <ActionButton
              blocked={running !== null || picks.length > MAX_MARKED || state.operation !== null}
              onClick={() => {
                setMarked(NONE);
                void act({ kind: 'cherryPickMany', shas: picks.map(({ sha }) => sha) });
              }}
            >
              {t('git.history.pickAll', { branch: repo.branch ?? t('git.commit.thisBranch') })}
            </ActionButton>
            {together !== null &&
              (typeof together === 'string' ? (
                <span>{t(`git.history.together.${together}`)}</span>
              ) : (
                <Button onClick={() => openCompare(together.from, together.to)}>
                  {t('git.history.together.go', { count: picks.length })}
                </Button>
              ))}
            <Button onClick={() => setMarked(NONE)}>{t('git.history.unmark')}</Button>
          </p>
        )}
        {focused && (
          <p className={styles['banner']}>
            <span>{t('git.history.nearWhy')}</span>
            <Button onClick={() => setFocused(false)}>{t('git.history.allBranches')}</Button>
          </p>
        )}
        {narrowed(view) && (
          <p className={styles['banner']}>
            <span>
              {view.solo === null
                ? t('git.history.hiddenBranches', { count: view.hidden.length })
                : t('git.history.soloBranch', { name: view.solo })}
            </span>
            <Button onClick={showAll}>{t('git.history.showAll')}</Button>
          </p>
        )}
      </div>
    ) : null;

  return (
    <div
      className={styles['history']}
      data-hide={COLUMNS.filter((column) => !columns.includes(column)).join(' ') || undefined}
    >
      <div className={styles['searchRow']}>
        <CommitSearch
          hideLabel
          placeholder={t('git.history.searchHint')}
          value={search}
          at={step}
          total={found.length}
          onChange={(value) => {
            setSearch(value);
            setCode(null);
            setAt(0);
            const text = fold(value.trim());
            const index = commits.findIndex((commit) => matching(commit, text));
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
        <Button
          aria-pressed={focused}
          title={t('git.history.nearWhy')}
          onClick={() => setFocused(!focused)}
        >
          <GitIcon name="branch" />
          <span className={styles['nearLabel']}>{t('git.history.near')}</span>
        </Button>
        <Menu
          label={t('git.history.columns')}
          items={COLUMNS.map((column) => ({
            label: t(`git.history.column.${column}`),
            checked: columns.includes(column),
            run: () => toggleColumn(column),
          }))}
        >
          <GitIcon name="columns" />
        </Menu>
      </div>
      {banner}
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
              onContextMenu={(event) => {
                const row = (event.target as HTMLElement).closest<HTMLElement>('[data-sha]');
                const sha = row?.dataset['sha'];
                if (row && sha) {
                  event.preventDefault();
                  // Con la tecla de menú no hay punto del ratón: junto a la fila.
                  const at = row.getBoundingClientRect();
                  setMenu({ sha, x: event.clientX || at.left, y: event.clientY || at.bottom });
                }
              }}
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
      {menu && menuCommit && (
        <FloatingMenu
          label={t('git.history.commitMenu', { sha: menu.sha.slice(0, 7) })}
          items={commitItems(menuCommit)}
          x={menu.x}
          y={menu.y}
          onClose={() => setMenu(null)}
        />
      )}
    </div>
  );
});
