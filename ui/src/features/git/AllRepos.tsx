/**
 * «Todos»: los repositorios por grupos (los de un mismo proyecto juntos), en qué rama está cada uno y qué le queda por
 * guardar, subir o traer.
 */
import { lazy, Suspense, useId, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useSession, useSessionState } from '../../app/session';
import type { LocalRepo } from '../../bindings/LocalRepo';
import { Badge } from '../../components/Badge';
import { Button } from '../../components/Button';
import { Dialog, DialogActions } from '../../components/Dialog';
import { Field } from '../../components/Field';
import { Icon } from '../../components/Icon';
import { SearchField } from '../../components/SearchField';
import { fold } from '../../format/text';
import { errorCode, useTransport, type TransportErrorCode } from '../../transport/transport';
import { ActionButton } from './Action';
import styles from './AllRepos.module.css';
import { EVERY, useFetchGroup, type Fetching } from './fetchGroup';
import { GitIcon } from './GitIcon';
import { groupKey, groupRepos, totals, type Group, type Member } from './groups';
import { FloatingMenu, Menu, type MenuItem } from './Menu';
import { GitError, ProblemText } from './Problem';
import { useStoreRepos } from './queries';
import { useRowDrag } from './rowDrag';
import { REVIEW_NOW, useReviewAll, type Reviewed } from './tools/reviewAll';

const OpenInMenu = lazy(async () => ({
  default: (await import('./tools/OpenInMenu')).OpenInMenu,
}));

const ReviewAll = lazy(async () => ({
  default: (await import('./tools/ReviewAll')).ReviewAll,
}));

const NAME_LENGTH = 40;
const FILTERS = ['all', 'changed', 'ahead', 'behind'] as const;
type Filter = (typeof FILTERS)[number];

const passes = (repo: LocalRepo, filter: Filter) => filter === 'all' || repo[filter] > 0;

function NameDialog({
  initial,
  onClose,
  onSubmit,
}: {
  /** Vacío: un grupo nuevo. */
  initial: string;
  onClose: () => void;
  onSubmit: (name: string) => void;
}) {
  const { t } = useTranslation();
  const [name, setName] = useState(initial);
  return (
    <Dialog title={t(initial ? 'git.group.rename' : 'git.group.newTitle')} onClose={onClose}>
      <form
        className={styles['form']}
        onSubmit={(event) => {
          event.preventDefault();
          if (name.trim()) {
            onClose();
            onSubmit(name.trim());
          }
        }}
      >
        <Field
          label={t('git.group.name')}
          hint={t('git.group.nameHint')}
          value={name}
          maxLength={NAME_LENGTH}
          data-autofocus=""
          autoComplete="off"
          onChange={(event) => setName(event.target.value)}
        />
        <DialogActions>
          <Button onClick={onClose}>{t('git.confirm.cancel')}</Button>
          <Button type="submit" variant="primary" disabled={!name.trim()}>
            {t(initial ? 'git.group.renameGo' : 'git.group.create')}
          </Button>
        </DialogActions>
      </form>
    </Dialog>
  );
}

function Row({
  member: { repo, role },
  reviewed,
  onReview,
  onOpen,
  onRemove,
  onMove,
  onOpenIn,
}: {
  member: Member;
  /** Lo que se vio en la última revisión de seguridad de esta sesión. */
  reviewed: Reviewed | undefined;
  onReview: () => void;
  onOpenIn: () => void;
  onOpen: () => void;
  onRemove: () => void;
  onMove: () => void;
}) {
  const { t } = useTranslation();
  const transport = useTransport();
  const serious = reviewed ? reviewed.critical + reviewed.high : 0;
  const count = (side: 'ahead' | 'behind') => (
    <span className={styles[side]} data-zero={repo[side] === 0 || undefined}>
      {repo[side] > 0 && (
        <span title={t(`git.refs.${side}`, { count: repo[side] })}>
          <span aria-hidden="true">
            {side === 'ahead' ? '↑' : '↓'}
            {repo[side]}
          </span>
          <span className="visually-hidden">{t(`git.refs.${side}`, { count: repo[side] })}</span>
        </span>
      )}
    </span>
  );
  return (
    <li className={styles['row']} data-repo={repo.id} data-label={repo.name}>
      <span className={styles['role']}>
        <GitIcon name={role} />
        <span className={role === 'other' ? 'visually-hidden' : undefined}>
          {t(`git.role.${role}`)}
        </span>
      </span>
      <span className={styles['title']}>
        <button
          type="button"
          className={styles['name']}
          // Toda la fila es este botón: lo que se corte en ella se lee aquí.
          title={[repo.folder, repo.branch].filter(Boolean).join('\n')}
          onClick={onOpen}
        >
          {repo.name}
        </button>
        {reviewed && serious > 0 && (
          <button
            type="button"
            className={styles['risk']}
            title={t('git.reviewAll.lastSeen')}
            aria-label={`${t('git.reviewAll.risks', { count: serious })} ${t('git.reviewAll.riskOf', { name: repo.name })}`}
            onClick={onReview}
          >
            <Badge tone={reviewed.critical > 0 ? 'danger' : 'warning'}>
              {t('git.reviewAll.risks', { count: serious })}
            </Badge>
          </button>
        )}
      </span>
      <span className={styles['folder']} title={repo.folder}>
        <bdi>{repo.folder}</bdi>
      </span>
      {repo.problem ? (
        <span className={styles['problem']}>
          <Icon tone="warning" />
          {t(`git.repo.problem.${repo.problem}`)}
        </span>
      ) : (
        <>
          <span className={styles['branch']} title={repo.branch ?? undefined}>
            <GitIcon name="branch" />
            <span>{repo.branch ?? t('git.repo.noBranch')}</span>
          </span>
          <span className={styles['state']}>
            <span
              className={styles['changes']}
              data-tone={repo.conflicts > 0 ? 'danger' : repo.changed > 0 ? 'warning' : undefined}
            >
              {repo.conflicts > 0
                ? t('git.group.conflicts', { count: repo.conflicts })
                : repo.changed > 0
                  ? t('git.repo.changes', { count: repo.changed })
                  : t('git.repo.clean')}
            </span>
            {count('ahead')}
            {count('behind')}
          </span>
        </>
      )}
      <span className={styles['menu']}>
        <Menu
          label={t('git.refs.actions', { name: repo.name })}
          items={[
            { label: t('git.all.open', { name: repo.name }), run: onOpen },
            {
              label: t('git.bar.folder'),
              disabled: repo.problem === 'missing',
              run: () => void transport.openLocalFolder(repo.id).catch(() => undefined),
            },
            { label: t('git.openIn.button'), disabled: repo.problem !== null, run: onOpenIn },
            { label: t('git.group.move'), run: onMove },
            { label: t('git.all.remove', { name: repo.name }), danger: true, run: onRemove },
          ]}
        />
      </span>
    </li>
  );
}

function Progress({
  fetching,
  onCancel,
  onClose,
  onOpen,
}: {
  fetching: Fetching;
  onOpen: (id: string) => void;
  onCancel: () => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const { current, done, total, failures, stopped, advance, advanced, left } = fetching;
  return (
    <div className={styles['progress']} data-failed={failures.length > 0 || undefined}>
      <div className={styles['progressLine']}>
        <p role="status">
          {current
            ? t('git.group.fetching', { index: current.index, total, name: current.name })
            : t('git.group.fetched', { done, count: total })}
          {!current && advance && ` ${t('git.group.advanced', { count: advanced })}`}
          {stopped === 'key' && ` ${t('git.group.stoppedKey')}`}
          {stopped === 'cancelled' && ` ${t('git.group.stopped')}`}
        </p>
        <Button onClick={current ? onCancel : onClose}>
          {t(current ? 'git.group.cancel' : 'git.problem.close')}
        </Button>
      </div>
      {!current && left.length > 0 && (
        <div className={styles['left']}>
          <p>{t('git.group.leftTitle')}</p>
          <ul>
            {left.map(({ id, name, why }) => (
              <li key={id}>
                <button type="button" onClick={() => onOpen(id)}>
                  {name}
                </button>{' '}
                {t(`git.group.left.${why}`)}
              </li>
            ))}
          </ul>
        </div>
      )}
      {failures.length > 0 && (
        <ul className={styles['failures']} role="alert">
          {failures.map((failure) => (
            <li key={failure.name}>
              <strong>{failure.name}</strong>
              {'problem' in failure ? (
                <ProblemText failure={failure} />
              ) : (
                <GitError code={failure.code} />
              )}
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}

function Block({
  group,
  repos,
  open,
  onToggle,
  fetch,
  onOpen,
  items,
  children,
}: {
  group: Group;
  /** Los que se ven con el filtro y la búsqueda. */
  repos: readonly Member[];
  open: boolean;
  onToggle: () => void;
  fetch: ReturnType<typeof useFetchGroup>;
  onOpen: (id: string) => void;
  items: readonly MenuItem[];
  children: React.ReactNode;
}) {
  const { t } = useTranslation();
  const id = useId();
  const name = group.name || t('git.group.none');
  const sum = totals(group.repos);
  const { fetching } = fetch;
  const mine = fetching?.key === group.key ? fetching : null;
  return (
    <section
      className={styles['group']}
      aria-labelledby={id}
      data-group={group.key}
      data-name={group.name}
    >
      <div className={styles['head']}>
        <h2 id={id}>
          <button type="button" aria-expanded={open} onClick={onToggle}>
            <GitIcon name="chevron" />
            <span>{name}</span>
          </button>
        </h2>
        <p className={styles['sum']}>
          <span>{t('git.group.repos', { count: group.repos.length })}</span>
          {sum.changed > 0 && <span>{t('git.repo.changes', { count: sum.changed })}</span>}
          {sum.ahead > 0 && <span>{t('git.refs.ahead', { count: sum.ahead })}</span>}
          {sum.behind > 0 && <span>{t('git.refs.behind', { count: sum.behind })}</span>}
        </p>
        <span className={styles['tools']}>
          <ActionButton
            aria-label={t('git.group.fetchOf', { name })}
            title={t('git.group.fetchHint')}
            blocked={Boolean(fetching?.current) || group.repos.every(({ repo }) => repo.problem)}
            busy={Boolean(mine?.current)}
            onClick={() => fetch.start(group.key, group.repos)}
          >
            <GitIcon name="fetch" />
            {t('git.group.fetch')}
          </ActionButton>
          {items.length > 0 ? (
            <Menu label={t('git.refs.actions', { name })} items={items} />
          ) : (
            <span className={styles['spacer']} />
          )}
        </span>
      </div>
      {mine && (
        <Progress fetching={mine} onCancel={fetch.cancel} onClose={fetch.dismiss} onOpen={onOpen} />
      )}
      {open && repos.length > 0 && <ul className={styles['rows']}>{children}</ul>}
    </section>
  );
}

export function AllRepos({
  repos,
  onOpen,
  onRemove,
}: {
  repos: readonly LocalRepo[];
  onOpen: (id: string) => void;
  onRemove: (id: string) => void;
}) {
  const { t } = useTranslation();
  const transport = useTransport();
  const store = useStoreRepos();
  const fetch = useFetchGroup();
  const review = useReviewAll();
  const session = useSession();
  const [filter, setFilter] = useSessionState<Filter>('git.all.filter', 'all');
  const [query, setQuery] = useState('');
  const [closed, setClosed] = useSessionState<readonly string[]>('git.all.closed', []);
  const [broken, setBroken] = useState<TransportErrorCode | null>(null);
  const [naming, setNaming] = useState<{ ids: string[]; name: string } | null>(null);
  const [moving, setMoving] = useState<{ id: string; x: number; y: number } | null>(null);
  const [opening, setOpening] = useState<{ id: string; x: number; y: number } | null>(null);
  const area = useRef<HTMLDivElement>(null);
  const groups = groupRepos(repos);
  const named = groups.filter((group) => group.key !== '');

  const move = (ids: string[], group: string | null) => {
    setBroken(null);
    transport
      .groupLocalRepos(ids, group)
      .then(store, (error: unknown) => setBroken(errorCode(error)));
  };
  useRowDrag(area, (id, group) => move([id], group), styles['ghost']!);

  const wanted = fold(query.trim());
  const narrowed = wanted !== '' || filter !== 'all';
  const shown = groups.flatMap((group) => {
    const inName = wanted !== '' && fold(group.name).includes(wanted);
    const members = group.repos.filter(
      ({ repo }) =>
        passes(repo, filter) &&
        (inName ||
          [repo.name, repo.folder, repo.branch ?? ''].some((text) => fold(text).includes(wanted))),
    );
    return members.length > 0 ? [{ group, members }] : [];
  });

  const visible = shown.flatMap(({ members }) => members);
  const everyone = fetch.fetching?.key === EVERY ? fetch.fetching : null;

  const openReview = (id: string) => {
    session.set(REVIEW_NOW, id);
    session.set(`git.review.scope.${id}`, 'all');
    session.set('git.tab', 'history');
    onOpen(id);
  };

  const movingRepo = moving && repos.find((repo) => repo.id === moving.id);
  const moveItems = ({ id, group }: LocalRepo): MenuItem[] => {
    const here = groups.find((each) => each.repos.some(({ repo }) => repo.id === id))!;
    return [
      ...named
        .filter((each) => each !== here)
        .map((each) => ({ label: each.name, run: () => move([id], each.name) })),
      { label: t('git.group.new'), run: () => setNaming({ ids: [id], name: '' }) },
      { label: t('git.group.auto'), disabled: group === null, run: () => move([id], null) },
      { label: t('git.group.none'), disabled: group === '', run: () => move([id], '') },
    ];
  };

  return (
    <div className={styles['all']} ref={area}>
      <div className={styles['bar']}>
        <div className={styles['filters']} role="group" aria-label={t('git.all.filters')}>
          {FILTERS.map((each) => {
            const count = repos.filter((repo) => passes(repo, each)).length;
            return (
              <button
                key={each}
                type="button"
                aria-pressed={filter === each}
                onClick={() => setFilter(filter === each ? 'all' : each)}
              >
                {t(`git.all.filter.${each}`, { count })}
              </button>
            );
          })}
        </div>
        <div className={styles['search']}>
          <SearchField hideLabel label={t('git.all.search')} value={query} onChange={setQuery} />
        </div>
        <div className={styles['add']}>
          <ActionButton
            title={t('git.group.updateHint')}
            blocked={Boolean(fetch.fetching?.current) || visible.every(({ repo }) => repo.problem)}
            busy={Boolean(everyone?.current)}
            onClick={() => fetch.start(EVERY, visible, true)}
          >
            <GitIcon name="pull" />
            {t('git.group.update')}
          </ActionButton>
          <ActionButton
            title={t('git.reviewAll.hint')}
            blocked={shown.length === 0}
            busy={Boolean(review.run?.current)}
            // Con un filtro puesto, solo los que se ven.
            onClick={() => review.start(visible.map(({ repo }) => repo))}
          >
            <GitIcon name="shield" />
            {t('git.reviewAll.go')}
          </ActionButton>
        </div>
      </div>
      {broken && <GitError code={broken} />}
      {everyone && (
        <div className={styles['group']}>
          <Progress
            fetching={everyone}
            onCancel={fetch.cancel}
            onClose={fetch.dismiss}
            onOpen={onOpen}
          />
        </div>
      )}
      {review.run && !review.run.closed && (
        <Suspense>
          <ReviewAll
            run={review.run}
            onStop={review.stop}
            onClose={review.dismiss}
            onOpen={openReview}
          />
        </Suspense>
      )}
      {shown.length === 0 && (
        <p className={styles['nothing']} role="status">
          {t('git.all.nothing')}
          <Button
            onClick={() => {
              setQuery('');
              setFilter('all');
            }}
          >
            {t('git.all.reset')}
          </Button>
        </p>
      )}
      {shown.map(({ group, members }) => (
        <Block
          key={group.key}
          group={group}
          repos={members}
          open={narrowed || !closed.includes(group.key)}
          onToggle={() =>
            setClosed(
              closed.includes(group.key)
                ? closed.filter((key) => key !== group.key)
                : [...closed, group.key],
            )
          }
          fetch={fetch}
          onOpen={onOpen}
          items={
            group.key === ''
              ? []
              : [
                  {
                    label: t('git.group.renameItem'),
                    run: () =>
                      setNaming({ ids: group.repos.map(({ repo }) => repo.id), name: group.name }),
                  },
                  {
                    label: t('git.group.dissolve'),
                    run: () =>
                      move(
                        group.repos.map(({ repo }) => repo.id),
                        '',
                      ),
                  },
                ]
          }
        >
          {members.map((member) => (
            <Row
              key={member.repo.id}
              member={member}
              reviewed={review.seen[member.repo.id]}
              onReview={() => openReview(member.repo.id)}
              onOpen={() => onOpen(member.repo.id)}
              onRemove={() => onRemove(member.repo.id)}
              onOpenIn={() => {
                const at = document.activeElement?.getBoundingClientRect();
                setOpening({ id: member.repo.id, x: at?.left ?? 0, y: at?.bottom ?? 0 });
              }}
              onMove={() => {
                const at = document.activeElement?.getBoundingClientRect();
                setMoving({ id: member.repo.id, x: at?.left ?? 0, y: at?.bottom ?? 0 });
              }}
            />
          ))}
        </Block>
      ))}
      <p className={styles['note']}>{t('git.all.note')}</p>
      {moving && movingRepo && (
        <FloatingMenu
          label={t('git.group.moveOf', { name: movingRepo.name })}
          note={t('git.group.moveNote')}
          items={moveItems(movingRepo)}
          x={moving.x}
          y={moving.y}
          onClose={() => setMoving(null)}
        />
      )}
      {opening && (
        <Suspense>
          <OpenInMenu
            {...opening}
            path={null}
            onError={() => setBroken('internal')}
            onClose={() => setOpening(null)}
          />
        </Suspense>
      )}
      {naming && (
        <NameDialog
          initial={naming.name}
          onClose={() => setNaming(null)}
          onSubmit={(name) => {
            // Un grupo que ya existe con ese nombre se llama como estaba.
            const same = named.find((group) => group.key === groupKey(name));
            move(naming.ids, same && same.name !== naming.name ? same.name : name);
          }}
        />
      )}
    </div>
  );
}
