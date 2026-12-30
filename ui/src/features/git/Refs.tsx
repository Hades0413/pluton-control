/**
 * Las ramas, las etiquetas y lo guardado aparte. Cada fila: su nombre (la enseña en el historial; doble clic cambia de
 * rama) y un «⋯» con lo que se puede hacer, que también abre el botón derecho.
 */
import { memo, useRef, useState, type ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import { useSessionState } from '../../app/session';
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
import styles from './Refs.module.css';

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
}: {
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
  return (
    <li
      className={styles['row']}
      data-current={current || undefined}
      onContextMenu={(event) => {
        event.preventDefault();
        menu.current?.open();
      }}
    >
      <button
        type="button"
        className={styles['name']}
        title={title ?? name}
        aria-current={current ? 'true' : undefined}
        onClick={onShow}
        onDoubleClick={running === null ? onActivate : undefined}
      >
        <GitIcon name={icon} />
        <span className={styles['text']}>
          <span className={styles['label']}>{name}</span>
          {children && <span className={styles['meta']}>{children}</span>}
        </span>
      </button>
      <Menu ref={menu} label={t('git.refs.actions', { name })} items={items} />
    </li>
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

function Section<T>({
  id,
  title,
  items,
  empty,
  open: initially = true,
  searching,
  render,
}: {
  id: string;
  title: string;
  items: readonly T[];
  empty: string;
  open?: boolean;
  searching: boolean;
  render: (item: T) => ReactNode;
}) {
  const [open, setOpen] = useSessionState(`git.refs.${id}`, initially);
  const { page, size, setPage, setSize } = usePage(`git.refs.${id}`, items.length);
  // Las etiquetas pueden ser cientos: se enseñan por páginas.
  const paged = items.length > PAGE;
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
            <ul>{items.slice(first, paged ? first + size : undefined).map(render)}</ul>
            {paged && (
              <Pager
                label={title}
                total={items.length}
                page={page}
                size={size}
                onPage={setPage}
                onSize={setSize}
              />
            )}
          </>
        ))}
    </section>
  );
}

export const Refs = memo(function Refs({ onShow }: { onShow: (sha: string) => void }) {
  const { t } = useTranslation();
  const { state, running, act, ask } = useGit();
  const [query, setQuery] = useState('');
  const wanted = fold(query.trim());
  const matches = (text: string) => fold(text).includes(wanted);
  const { branches, remoteBranches, tags, stashes, repo, head, remotes } = state;
  const blocked = running !== null;
  const current = repo.branch ?? t('git.commit.thisBranch');

  const branchItems = (name: string, sha: string, isCurrent: boolean, merged: boolean) => {
    const common: MenuItem[] = [
      { label: t('git.refs.show'), run: () => onShow(sha) },
      {
        label: t('git.refs.newFrom'),
        disabled: blocked,
        run: () => ask({ kind: 'newBranch', from: name, fromLabel: name }),
      },
      { label: t('git.refs.rename'), disabled: blocked, run: () => ask({ kind: 'rename', name }) },
    ];
    if (isCurrent) {
      return common;
    }
    return [
      {
        label: t('git.refs.switch'),
        disabled: blocked,
        run: () => void act({ kind: 'switchBranch', name }),
      },
      {
        label: t('git.refs.merge', { branch: current }),
        disabled: blocked,
        run: () => void act({ kind: 'merge', branch: name }),
      },
      {
        label: t('git.refs.rebase', { branch: current }),
        disabled: blocked,
        run: () => void act({ kind: 'rebase', onto: name }),
      },
      ...common,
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

  const local = (branch: (typeof branches)[number]) => (
    <Row
      key={branch.name}
      name={branch.name}
      icon="branch"
      current={branch.current}
      onShow={() => onShow(branch.sha)}
      onActivate={
        branch.current ? undefined : () => void act({ kind: 'switchBranch', name: branch.name })
      }
      items={branchItems(branch.name, branch.sha, branch.current, branch.merged)}
    >
      <Distance ahead={branch.ahead} behind={branch.behind} />
      {branch.upstreamGone && <span>{t('git.refs.gone')}</span>}
      {!branch.upstreamGone && branch.upstream === null && remotes.length > 0 && (
        <span>{t('git.refs.unpublished')}</span>
      )}
      {branch.merged && !branch.current && <span>{t('git.refs.merged')}</span>}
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
            <ul>{own.map(local)}</ul>
          </section>
        )}
        <Section
          id="local"
          title={t('git.refs.local')}
          items={others}
          empty={t('git.refs.empty.local')}
          searching={searching}
          render={local}
        />
        <Section
          id="remote"
          title={t('git.refs.remote')}
          items={far}
          empty={t('git.refs.empty.remote')}
          searching={searching}
          render={({ name, sha }) => (
            <Row
              key={name}
              name={name}
              icon="branch"
              onShow={() => onShow(sha)}
              onActivate={() => void act({ kind: 'trackBranch', remoteBranch: name })}
              items={[
                {
                  label: t('git.refs.track'),
                  disabled: blocked,
                  run: () => void act({ kind: 'trackBranch', remoteBranch: name }),
                },
                { label: t('git.refs.show'), run: () => onShow(sha) },
                {
                  label: t('git.refs.merge', { branch: current }),
                  disabled: blocked,
                  run: () => void act({ kind: 'merge', branch: name }),
                },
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
                  run: () => void act({ kind: 'pushTag', name, anyKey: false }),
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
        <Explain term="branch" />
      </div>
    </div>
  );
});
