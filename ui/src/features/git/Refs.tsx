/**
 * Las ramas, las etiquetas y lo guardado aparte. Cada fila: su nombre (la enseña en el historial; doble clic cambia de
 * rama) y un «⋯» con lo que se puede hacer, que también abre el botón derecho.
 */
import { lazy, memo, Suspense, useRef, useState, type ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import { useSessionState } from '../../app/session';
import { Button } from '../../components/Button';
import { DisclosureButton } from '../../components/Disclosure';
import { Pager } from '../../components/Pager';
import { usePage } from '../../components/pages';
import { SearchField } from '../../components/SearchField';
import { dateTime, shortDate } from '../../format/format';
import { useNowText } from '../../format/now';
import { fold } from '../../format/text';
import { Explain } from '../help/Help';
import { useGit } from './context';
import { GitIcon, type GitIconName } from './GitIcon';
import { Menu, type MenuHandle, type MenuItem } from './Menu';
import { prunable } from './prune';
import styles from './Refs.module.css';
import { treeRows, type RefRow } from './refTree';
import { useBranchActions } from './tools/branchActions';
import { useAncestors } from './tools/commitItems';
import { hiddenNames } from './tools/graph';
import { useHighlight } from './tools/highlight';
import { useBranchView } from './tools/view';

const BranchStatus = lazy(async () => ({
  default: (await import('./tools/BranchStatus')).BranchStatus,
}));
const Worktrees = lazy(async () => ({ default: (await import('./tools/Worktrees')).Worktrees }));

const PAGE = 100;

function Row({
  name,
  title,
  icon,
  current = false,
  onShow,
  onActivate,
  items,
  children,
  branch,
  tip,
  eye,
  prefix = '',
  depth = 0,
  stacked = false,
  extra,
}: {
  /** Botones propios de la fila, antes del ojo. */
  extra?: ReactNode;
  /** La carpeta en la que está: se lee, pero no se repite a la vista. */
  prefix?: string;
  depth?: number;
  /** Lo de debajo, en otra línea (lo guardado aparte). */
  stacked?: boolean;
  /** Para arrastrarla sobre otra. */
  branch?: string;
  /** La punta, para resaltar su línea en el historial. */
  tip?: string;
  /** El botón que la quita del historial o la vuelve a poner. */
  eye?: { hidden: boolean; toggle: () => void } | undefined;
  name: string;
  title?: string;
  icon: GitIconName;
  current?: boolean;
  onShow?: (() => void) | undefined;
  onActivate?: (() => void) | undefined;
  items: readonly MenuItem[];
  children?: ReactNode;
}) {
  const { t } = useTranslation();
  const { running } = useGit();
  const menu = useRef<MenuHandle>(null);
  const highlight = useHighlight();
  const light = tip === undefined ? undefined : () => highlight.set(tip);
  const dark = tip === undefined ? undefined : () => highlight.set(null);
  return (
    <li
      ref={indent(depth)}
      className={styles['row']}
      data-current={current || undefined}
      data-hidden={eye?.hidden || undefined}
      onPointerEnter={light}
      onPointerLeave={dark}
      onContextMenu={(event) => {
        event.preventDefault();
        menu.current?.open();
      }}
    >
      <button
        type="button"
        className={styles['name']}
        title={title ?? name}
        data-branch={branch}
        aria-current={current ? 'true' : undefined}
        onFocus={light}
        onBlur={dark}
        onClick={onShow}
        onDoubleClick={running === null ? onActivate : undefined}
      >
        <GitIcon name={icon} />
        <span className={styles['text']} data-stacked={stacked || undefined}>
          <span className={styles['label']}>
            {prefix && <span className="visually-hidden">{prefix}</span>}
            {name.slice(prefix.length)}
          </span>
          {children && <span className={styles['meta']}>{children}</span>}
        </span>
      </button>
      {extra}
      {eye && (
        <button
          type="button"
          className={styles['eye']}
          aria-pressed={eye.hidden}
          aria-label={t('git.refs.hide', { name })}
          title={t('git.refs.hide', { name })}
          onClick={eye.toggle}
        >
          <GitIcon name={eye.hidden ? 'eyeOff' : 'eye'} />
        </button>
      )}
      <Menu ref={menu} label={t('git.refs.actions', { name })} items={items} />
    </li>
  );
}

/** La sangría por carpetas, sin atributos `style`. */
const indent = (depth: number) => (element: HTMLElement | null) => {
  element?.style.setProperty('--depth', String(depth));
};

/** Un estado de la rama en un icono; el texto va en la ayuda y para el lector de pantalla. */
function Flag({ icon, text }: { icon: GitIconName; text: string }) {
  return (
    <span className={styles['flag']} data-flag={icon} title={text}>
      <GitIcon name={icon} />
      <span className="visually-hidden">{text}</span>
    </span>
  );
}

function Distance({ ahead, behind }: { ahead: number; behind: number }) {
  const { t } = useTranslation();
  return (
    <>
      {ahead > 0 && (
        <span title={t('git.refs.ahead', { count: ahead })}>
          <span aria-hidden="true">↑{ahead}</span>
          <span className="visually-hidden">{t('git.refs.ahead', { count: ahead })}</span>
        </span>
      )}
      {behind > 0 && (
        <span title={t('git.refs.behind', { count: behind })}>
          <span aria-hidden="true">↓{behind}</span>
          <span className="visually-hidden">{t('git.refs.behind', { count: behind })}</span>
        </span>
      )}
    </>
  );
}

function When({ at }: { at: number }) {
  const { i18n } = useTranslation();
  const text = useNowText((now) => shortDate(at, now, i18n.language));
  return <time title={dateTime(at, i18n.language)}>{text}</time>;
}

/** Dónde está una fila dentro de las carpetas. */
interface Place {
  prefix: string;
  depth: number;
}

function Section<T>({
  id,
  title,
  items,
  empty,
  open: initially = true,
  searching,
  nameOf,
  render,
  after,
}: {
  id: string;
  title: string;
  items: readonly T[];
  empty: string;
  open?: boolean;
  searching: boolean;
  /** Con nombre, las que comparten carpeta van juntas. */
  nameOf?: (item: T) => string;
  render: (item: T, place: Place) => ReactNode;
  after?: ReactNode;
}) {
  const { t } = useTranslation();
  const [open, setOpen] = useSessionState(`git.refs.${id}`, initially);
  const [closed, setClosed] = useSessionState<readonly string[]>(`git.refs.${id}.closed`, []);
  // Buscando, las carpetas se abren: lo encontrado tiene que verse.
  const rows: RefRow<T>[] = nameOf
    ? treeRows(items, nameOf, (path) => searching || !closed.includes(path))
    : items.map((item) => ({ kind: 'item', item, depth: 0, prefix: '' }));
  const { page, size, setPage, setSize } = usePage(`git.refs.${id}`, rows.length);
  // Las etiquetas pueden ser cientos: se enseñan por páginas.
  const paged = rows.length > PAGE;
  const first = paged ? page * size : 0;
  const shown = open || searching;
  if (searching && items.length === 0) {
    return null;
  }
  return (
    <section className={styles['section']}>
      <h3>
        <DisclosureButton open={shown} onClick={() => setOpen(!open)}>
          {title} <span className={styles['total']}>{items.length}</span>
        </DisclosureButton>
      </h3>
      {shown &&
        (items.length === 0 ? (
          <p className={styles['empty']}>{empty}</p>
        ) : (
          <>
            <ul>
              {rows.slice(first, paged ? first + size : undefined).map((row) =>
                row.kind === 'item' ? (
                  render(row.item, row)
                ) : (
                  <li
                    key={`/${row.path}`}
                    ref={indent(row.depth)}
                    className={`${styles['row']} ${styles['folder']}`}
                  >
                    <button
                      type="button"
                      className={styles['name']}
                      aria-expanded={row.open}
                      onClick={() =>
                        setClosed(
                          row.open
                            ? [...closed, row.path]
                            : closed.filter((path) => path !== row.path),
                        )
                      }
                    >
                      <GitIcon name="chevron" />
                      <GitIcon name="folder" />
                      <span className={styles['text']}>
                        <span className={styles['label']}>{row.label}</span>
                        <span className={styles['meta']}>
                          <span aria-hidden="true">{row.count}</span>
                          <span className="visually-hidden">
                            {t('git.folder.count', { count: row.count })}
                          </span>
                        </span>
                      </span>
                    </button>
                  </li>
                ),
              )}
            </ul>
            {paged && (
              <Pager
                label={title}
                total={rows.length}
                page={page}
                size={size}
                onPage={setPage}
                onSize={setSize}
              />
            )}
            {after}
          </>
        ))}
    </section>
  );
}

export const Refs = memo(function Refs({ onShow }: { onShow: (sha: string) => void }) {
  const { t } = useTranslation();
  const { state, running, act, ask, addWorktree, openRebase } = useGit();
  const { view, toggle, solo } = useBranchView(state.repo.id);
  const actions = useBranchActions();
  const ancestors = useAncestors();
  const [query, setQuery] = useState('');
  const wanted = fold(query.trim());
  const matches = (text: string) => fold(text).includes(wanted);
  const { branches, remoteBranches, tags, stashes, head, remotes } = state;
  const blocked = running !== null;
  const current = actions.current;
  const hidden = hiddenNames(state, view);
  const eye = (name: string) => ({ hidden: hidden.has(name), toggle: () => toggle(name) });
  /** Enseñar una oculta la vuelve a poner. */
  const show = (name: string, sha: string) => {
    if (hidden.has(name)) {
      toggle(name);
    }
    onShow(sha);
  };

  const viewItems = (name: string): MenuItem[] => [
    { label: t(hidden.has(name) ? 'git.refs.unhide' : 'git.refs.hideIt'), run: () => toggle(name) },
    { label: t('git.refs.solo'), disabled: view.solo === name, run: () => solo(name) },
  ];
  /** Juntar la rama actual con otra: lo mismo que ofrece arrastrar una sobre otra. */
  const joinItems = (name: string, sha: string): MenuItem[] => [
    {
      label: t('git.refs.merge', { branch: current }),
      disabled: blocked,
      run: () => actions.merge(name),
    },
    {
      label: t('git.refs.squash', { name, branch: current }),
      disabled: blocked,
      run: () => actions.squash(name),
    },
    {
      label: t('git.refs.rebase', { branch: current }),
      disabled: blocked,
      run: () => actions.rebase(name),
    },
    ...(ancestors.has(sha) && sha !== head
      ? [
          {
            label: t('git.refs.interactive', { name }),
            disabled: blocked,
            run: () => openRebase(sha),
          },
        ]
      : []),
  ];
  const removeRemote = (name: string): MenuItem => ({
    label: t('git.refs.deleteRemote', { name }),
    danger: true,
    disabled: blocked,
    run: () =>
      ask({
        kind: 'confirm',
        title: t('git.confirm.deleteRemote.title', { name }),
        body: t('git.confirm.deleteRemote.body', { name }),
        go: t('git.confirm.deleteRemote.go'),
        run: () => void act({ kind: 'deleteRemoteBranch', name, anyKey: false }),
      }),
  });

  const branchItems = (branch: (typeof branches)[number]): MenuItem[] => {
    const { name, sha, merged, upstream, upstreamGone } = branch;
    const own: MenuItem[] = [
      {
        label: t('git.refs.newFrom'),
        disabled: blocked,
        run: () => ask({ kind: 'newBranch', from: name, fromLabel: name }),
      },
      { label: t('git.refs.rename'), disabled: blocked, run: () => ask({ kind: 'rename', name }) },
    ];
    const far = upstream !== null && !upstreamGone ? [removeRemote(upstream)] : [];
    const look: MenuItem[] = [{ label: t('git.refs.show'), run: () => show(name, sha) }];
    if (branch.current) {
      const request: MenuItem = {
        label: t('git.bar.pr'),
        disabled: remotes.length === 0,
        run: () => ask({ kind: 'pullPreview' }),
      };
      return [request, ...look, ...own, { ...viewItems(name)[1]! }, ...far];
    }
    const elsewhere = state.worktrees.some((tree) => tree.branch === name);
    return [
      {
        label: t('git.refs.switch'),
        disabled: blocked,
        run: () => void act({ kind: 'switchBranch', name }),
      },
      ...joinItems(name, sha),
      ...look,
      ...own,
      {
        label: t('git.refs.worktree'),
        disabled: blocked || elsewhere,
        run: () => void addWorktree(name),
      },
      ...viewItems(name),
      ...far,
      {
        label: t('git.refs.delete'),
        danger: true,
        disabled: blocked,
        run: () => {
          if (merged) {
            void act({ kind: 'deleteBranch', name, force: false });
          } else {
            ask({
              kind: 'confirm',
              title: t('git.confirm.deleteBranch.title', { name }),
              body: t('git.confirm.deleteBranch.body'),
              go: t('git.confirm.deleteBranch.go'),
              run: () => void act({ kind: 'deleteBranch', name, force: true }),
            });
          }
        },
      },
    ];
  };

  const local = (branch: (typeof branches)[number], place?: Place) => (
    <Row
      key={branch.name}
      {...place}
      name={branch.name}
      icon="branch"
      current={branch.current}
      branch={branch.name}
      tip={branch.sha}
      eye={branch.current ? undefined : eye(branch.name)}
      onShow={() => show(branch.name, branch.sha)}
      onActivate={
        branch.current ? undefined : () => void act({ kind: 'switchBranch', name: branch.name })
      }
      items={branchItems(branch)}
      extra={
        branch.current &&
        state.repo.github !== null && (
          <Suspense>
            <BranchStatus github={state.repo.github} branch={branch.name} />
          </Suspense>
        )
      }
    >
      <Distance ahead={branch.ahead} behind={branch.behind} />
      {branch.upstreamGone && <Flag icon="gone" text={t('git.refs.gone')} />}
      {!branch.upstreamGone && branch.upstream === null && remotes.length > 0 && (
        <Flag icon="local" text={t('git.refs.unpublished')} />
      )}
      {branch.merged && !branch.current && <Flag icon="merged" text={t('git.refs.merged')} />}
    </Row>
  );

  const own = branches.filter((branch) => branch.current && matches(branch.name));
  const others = branches.filter((branch) => !branch.current && matches(branch.name));
  // Las que ya sigue una local se ven con ella.
  const followed = new Set(branches.map(({ upstream }) => upstream));
  const far = remoteBranches.filter(({ name }) => !followed.has(name) && matches(name));
  const marks = tags.filter((tag) => matches(tag.name));
  const kept = stashes.filter((stash) => matches(stash.message));
  const searching = wanted !== '';
  const nothing =
    searching && own.length + others.length + far.length + marks.length + kept.length === 0;

  return (
    <div className={styles['refs']}>
      <SearchField hideLabel label={t('git.refs.search')} value={query} onChange={setQuery} />
      <div className={styles['scroll']}>
        {nothing && <p className={styles['empty']}>{t('git.refs.none')}</p>}
        {own.length > 0 && (
          <section className={styles['section']}>
            <h3 className={styles['heading']}>{t('git.refs.current')}</h3>
            <ul>{own.map((branch) => local(branch))}</ul>
          </section>
        )}
        <Section
          id="local"
          title={t('git.refs.local')}
          items={others}
          empty={t('git.refs.empty.local')}
          searching={searching}
          nameOf={(branch) => branch.name}
          render={local}
          after={
            !searching &&
            prunable(state).length > 0 && (
              <div className={styles['prune']}>
                <Button onClick={() => ask({ kind: 'cleanBranches' })}>
                  {t('git.prune.open')}
                </Button>
              </div>
            )
          }
        />
        <Section
          id="remote"
          title={t('git.refs.remote')}
          items={far}
          empty={t('git.refs.empty.remote')}
          searching={searching}
          nameOf={({ name }) => name}
          render={({ name, sha }, place) => (
            <Row
              key={name}
              {...place}
              name={name}
              icon="branch"
              branch={name}
              tip={sha}
              eye={eye(name)}
              onShow={() => show(name, sha)}
              onActivate={() => void act({ kind: 'trackBranch', remoteBranch: name })}
              items={[
                {
                  label: t('git.refs.track'),
                  disabled: blocked,
                  run: () => void act({ kind: 'trackBranch', remoteBranch: name }),
                },
                { label: t('git.refs.show'), run: () => show(name, sha) },
                ...joinItems(name, sha),
                ...viewItems(name),
                removeRemote(name),
              ]}
            />
          )}
        />
        <Section
          id="stashes"
          title={t('git.refs.stashes')}
          items={kept}
          empty={t('git.refs.empty.stashes')}
          searching={searching}
          render={({ sha, message, createdAt, backup }) => (
            <Row
              key={sha}
              name={message}
              icon="stash"
              stacked
              onActivate={() => void act({ kind: 'stashApply', sha, remove: false })}
              items={[
                {
                  label: t('git.refs.pop'),
                  disabled: blocked || head === null,
                  run: () => void act({ kind: 'stashApply', sha, remove: true }),
                },
                {
                  label: t('git.refs.apply'),
                  disabled: blocked,
                  run: () => void act({ kind: 'stashApply', sha, remove: false }),
                },
                {
                  label: t('git.refs.drop'),
                  danger: true,
                  disabled: blocked,
                  run: () =>
                    ask({
                      kind: 'confirm',
                      title: t('git.confirm.drop.title'),
                      body: t('git.confirm.drop.body', { message }),
                      go: t('git.confirm.drop.go'),
                      run: () => void act({ kind: 'stashDrop', sha }),
                    }),
                },
              ]}
            >
              <When at={createdAt} />
              {backup && <span>{t('git.refs.backup')}</span>}
            </Row>
          )}
        />
        <Section
          id="tags"
          title={t('git.refs.tags')}
          items={marks}
          empty={t('git.refs.empty.tags')}
          open={false}
          searching={searching}
          render={({ name, sha }) => (
            <Row
              key={name}
              name={name}
              icon="tag"
              onShow={() => onShow(sha)}
              items={[
                { label: t('git.refs.show'), run: () => onShow(sha) },
                {
                  label: t('git.refs.newFrom'),
                  disabled: blocked,
                  run: () => ask({ kind: 'newBranch', from: sha, fromLabel: name }),
                },
                {
                  label: t('git.refs.pushTag'),
                  disabled: blocked || remotes.length === 0,
                  run: () =>
                    void act({ kind: 'pushTag', name, anyKey: false, allowSecrets: false }),
                },
                {
                  label: t('git.refs.deleteTag'),
                  danger: true,
                  disabled: blocked,
                  run: () => void act({ kind: 'deleteTag', name }),
                },
              ]}
            />
          )}
        />
        {state.worktrees.length > 0 && !searching && (
          <Suspense>
            <Worktrees />
          </Suspense>
        )}
        <Explain term="branch" />
      </div>
    </div>
  );
});
