/**
 * Rebase interactivo: los commits por encima de `base`, el más nuevo arriba (como en el historial), cada uno con lo que
 * se hará con él, y debajo cómo quedará. No se toca nada hasta pulsar «Aplicar».
 */
import { useQuery } from '@tanstack/react-query';
import {
  useEffect,
  useId,
  useRef,
  useState,
  type KeyboardEvent,
  type PointerEvent,
  type ReactNode,
} from 'react';
import { useTranslation } from 'react-i18next';
import type { RebaseChoice } from '../../../bindings/RebaseChoice';
import type { RebaseCommit } from '../../../bindings/RebaseCommit';
import { Button } from '../../../components/Button';
import { Checkbox } from '../../../components/Checkbox';
import field from '../../../components/Field.module.css';
import { Icon } from '../../../components/Icon';
import { Loading } from '../../../components/States';
import { errorCode, useTransport } from '../../../transport/transport';
import { ActionButton } from '../Action';
import { useGit } from '../context';
import { GitIcon } from '../GitIcon';
import { GitError } from '../Problem';
import {
  body,
  changed,
  incomplete,
  initial,
  joins,
  message,
  move,
  orphan,
  preview,
  steps,
  subject,
  type Item,
} from './model';
import styles from './RebaseView.module.css';

/** La tecla de cada acción, como en el editor de git. */
const KEYS = { p: 'pick', r: 'reword', s: 'squash', d: 'drop' } as const;
const CHOICES = Object.entries(KEYS);

function Row({
  item,
  at,
  total,
  onChange,
  onMove,
  onDrag,
  dragging,
}: {
  item: Item;
  /** Posición a la vista: 0 es el más nuevo. */
  at: number;
  total: number;
  onChange: (next: Item) => void;
  onMove: (by: number) => void;
  onDrag: (event: PointerEvent<HTMLButtonElement>) => void;
  dragging: boolean;
}) {
  const { t } = useTranslation();
  const subjectId = useId();
  const bodyId = useId();
  const { commit, choice } = item;
  const name = subject(commit.message);
  const oldest = at === total - 1;
  const set = (next: RebaseChoice) => {
    if (!(oldest && joins(next))) {
      onChange({ ...item, choice: next });
    }
  };
  const onKeyDown = (event: KeyboardEvent) => {
    const target = event.target as HTMLElement;
    if (target.matches('input, textarea') || event.ctrlKey || event.metaKey) {
      return;
    }
    if (event.altKey && (event.key === 'ArrowUp' || event.key === 'ArrowDown')) {
      event.preventDefault();
      onMove(event.key === 'ArrowUp' ? -1 : 1);
    } else if (!event.altKey && event.key.toLowerCase() in KEYS) {
      event.preventDefault();
      set(KEYS[event.key.toLowerCase() as keyof typeof KEYS]);
    }
  };
  return (
    <li
      className={styles['row']}
      data-row=""
      data-choice={choice}
      data-dragging={dragging || undefined}
      onKeyDown={onKeyDown}
    >
      <div className={styles['order']}>
        <button
          type="button"
          className={styles['handle']}
          data-handle={commit.sha}
          aria-label={t('git.rebaseView.drag', { name })}
          aria-keyshortcuts="Alt+ArrowUp Alt+ArrowDown P R S D"
          title={t('git.rebaseView.dragHint')}
          onPointerDown={onDrag}
        >
          <span className={styles['grip']} aria-hidden="true" />
        </button>
        <Button
          aria-label={t('git.rebaseView.up', { name })}
          aria-disabled={at === 0 || undefined}
          onClick={() => onMove(-1)}
        >
          <span aria-hidden="true">↑</span>
        </Button>
        <Button
          aria-label={t('git.rebaseView.down', { name })}
          aria-disabled={oldest || undefined}
          onClick={() => onMove(1)}
        >
          <span aria-hidden="true">↓</span>
        </Button>
      </div>
      <div className={styles['what']}>
        <span className={styles['title']}>{name}</span>
        <span className={styles['meta']}>
          <code>{commit.sha.slice(0, 7)}</code> {commit.author}
          {commit.pushed && <span>{t('git.rebaseView.pushed')}</span>}
        </span>
      </div>
      <div
        className={styles['choices']}
        role="group"
        aria-label={t('git.rebaseView.action', { name })}
      >
        {CHOICES.map(([key, value]) => (
          <button
            key={value}
            type="button"
            className={styles['choice']}
            aria-pressed={choice === value || (value === 'squash' && choice === 'fixup')}
            aria-disabled={(oldest && joins(value)) || undefined}
            title={oldest && joins(value) ? t('git.rebaseView.first') : undefined}
            onClick={() => set(value)}
          >
            {t(`git.rebaseView.choice.${value}`)}
            <kbd>{key.toUpperCase()}</kbd>
          </button>
        ))}
      </div>
      {choice === 'reword' && (
        <div className={styles['extra']}>
          <div className={field['field']}>
            <label htmlFor={subjectId}>{t('git.commit.subject')}</label>
            <input
              id={subjectId}
              className={field['input']}
              autoComplete="off"
              value={subject(item.message)}
              onChange={(event) =>
                onChange({ ...item, message: message(event.target.value, body(item.message)) })
              }
            />
          </div>
          <div className={field['field']}>
            <label htmlFor={bodyId}>{t('git.commit.body')}</label>
            <textarea
              id={bodyId}
              className={field['input']}
              rows={3}
              value={body(item.message)}
              onChange={(event) =>
                onChange({ ...item, message: message(subject(item.message), event.target.value) })
              }
            />
          </div>
        </div>
      )}
      {joins(choice) && (
        <div className={styles['extra']}>
          <Checkbox
            label={t('git.rebaseView.fixup')}
            checked={choice === 'fixup'}
            onChange={(on) => onChange({ ...item, choice: on ? 'fixup' : 'squash' })}
          />
        </div>
      )}
    </li>
  );
}

function Plan({
  base,
  commits,
  header,
  onClose,
}: {
  header: ReactNode;
  base: string;
  commits: readonly RebaseCommit[];
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const { state, running, act, ask } = useGit();
  const [items, setItems] = useState(() => initial(commits));
  const [dragged, setDragged] = useState<string | null>(null);
  const [said, setSaid] = useState('');
  const list = useRef<HTMLOListElement>(null);
  const focus = useRef<HTMLElement | null>(null);
  const sent = useRef(false);
  const resultId = useId();

  const dirty = changed(items, commits);
  const blocker = orphan(items) ? 'orphan' : incomplete(items) ? 'noMessage' : null;
  // A la vista, el más nuevo arriba.
  const shown = [...items].reverse();
  const result = preview(items).reverse();
  const real = (at: number) => items.length - 1 - at;

  // Al mover una fila, el navegador puede soltar el foco: se devuelve.
  useEffect(() => {
    focus.current?.focus();
    focus.current = null;
  });
  // Si git se para en un conflicto, se sigue en el área de trabajo, con la banda de siempre.
  useEffect(() => {
    if (sent.current && state.operation !== null) {
      onClose();
    }
  }, [state.operation, onClose]);

  const reorder = (from: number, to: number) => {
    if (to < 0 || to >= items.length || to === from) {
      return;
    }
    const item = items[real(from)]!;
    setItems(move(items, real(from), real(to)));
    setSaid(
      t('git.rebaseView.moved', {
        name: subject(item.commit.message),
        number: to + 1,
        total: items.length,
      }),
    );
  };

  const drag = (sha: string) => (event: PointerEvent<HTMLButtonElement>) => {
    if (event.button > 0) {
      return;
    }
    event.preventDefault();
    setDragged(sha);
    const handle = event.currentTarget;
    handle.focus();
    const over = (next: globalThis.PointerEvent) => {
      const rows = [...list.current!.querySelectorAll<HTMLElement>('[data-row]')];
      const to = rows.findIndex((row) => {
        const box = row.getBoundingClientRect();
        return next.clientY >= box.top && next.clientY <= box.bottom;
      });
      if (to < 0) {
        return;
      }
      setItems((old) => {
        const from = old.findIndex(({ commit }) => commit.sha === sha);
        return move(old, from, old.length - 1 - to);
      });
    };
    const end = () => {
      setDragged(null);
      window.removeEventListener('pointermove', over);
      window.removeEventListener('pointerup', end);
      window.removeEventListener('pointercancel', end);
    };
    window.addEventListener('pointermove', over);
    window.addEventListener('pointerup', end);
    window.addEventListener('pointercancel', end);
  };

  const leave = () => {
    if (dirty) {
      ask({
        kind: 'confirm',
        title: t('git.rebaseView.leave.title'),
        body: t('git.rebaseView.leave.body'),
        go: t('git.rebaseView.leave.go'),
        run: onClose,
      });
    } else {
      onClose();
    }
  };

  const run = async () => {
    sent.current = true;
    if (await act({ kind: 'rebaseInteractive', base, steps: steps(items) })) {
      onClose();
    }
  };

  return (
    <div
      className={styles['plan']}
      onKeyDown={(event) => {
        if (event.key === 'Escape' && !event.defaultPrevented) {
          event.preventDefault();
          event.stopPropagation();
          leave();
        }
      }}
    >
      {header}
      <p>{t('git.rebaseView.about')}</p>
      {commits.some((commit) => commit.pushed) && (
        <p className={styles['warning']}>
          <Icon tone="warning" />
          {t('git.rebaseView.alreadyPushed')}
        </p>
      )}
      <ol ref={list} className={styles['list']} aria-label={t('git.rebaseView.list')}>
        {shown.map((item, at) => (
          <Row
            key={item.commit.sha}
            item={item}
            at={at}
            total={items.length}
            dragging={dragged === item.commit.sha}
            onDrag={drag(item.commit.sha)}
            onChange={(next) => setItems(items.map((each) => (each === item ? next : each)))}
            onMove={(by) => {
              focus.current = document.activeElement as HTMLElement;
              reorder(at, at + by);
            }}
          />
        ))}
      </ol>
      <span className="visually-hidden" role="status">
        {said}
      </span>
      <section aria-labelledby={resultId} className={styles['result']}>
        <h3 id={resultId}>{t('git.rebaseView.result')}</h3>
        {result.length === 0 ? (
          <p className={styles['meta']}>{t('git.rebaseView.empty')}</p>
        ) : (
          <ol aria-labelledby={resultId}>
            {result.map(({ sha, title, joined, reworded }) => (
              <li key={sha}>
                <span className={styles['title']}>{title}</span>
                {reworded && <span className={styles['meta']}>{t('git.rebaseView.reworded')}</span>}
                {joined > 0 && (
                  <span className={styles['meta']}>
                    {t('git.rebaseView.joined', { count: joined })}
                  </span>
                )}
              </li>
            ))}
          </ol>
        )}
      </section>
      {blocker && (
        <p className={styles['warning']} role="alert">
          <Icon tone="warning" />
          {t(`git.rebaseView.${blocker}`)}
        </p>
      )}
      <div className={`${styles['foot']} ${styles['actions']}`}>
        <ActionButton
          variant="primary"
          blocked={!dirty || blocker !== null || running !== null}
          busy={running === 'rebaseInteractive'}
          onClick={() => void run()}
        >
          {t('git.rebaseView.run', { count: items.length })}
        </ActionButton>
        <Button aria-disabled={!dirty || undefined} onClick={() => setItems(initial(commits))}>
          {t('git.rebaseView.reset')}
        </Button>
        <Button onClick={leave}>{t('git.rebaseView.cancel')}</Button>
        {!dirty && <span className={styles['meta']}>{t('git.rebaseView.unchanged')}</span>}
      </div>
    </div>
  );
}

export function RebaseView({ base, onClose }: { base: string; onClose: () => void }) {
  const { t } = useTranslation();
  const transport = useTransport();
  const { state } = useGit();
  const { id } = state.repo;
  const title = useRef<HTMLHeadingElement>(null);
  const query = useQuery({
    queryKey: ['git', 'rebasePlan', id, base, state.head],
    queryFn: () => transport.rebasePlan(id, base),
    staleTime: Infinity,
    gcTime: 0,
  });
  const loaded = query.data !== undefined;
  useEffect(() => {
    title.current?.focus();
  }, [base, loaded]);
  const plan = query.data;
  const editable = plan !== undefined && plan.block === null;
  const header = (
    <div className={styles['foot']}>
      {!editable && (
        <Button onClick={onClose}>
          <GitIcon name="back" />
          {t('git.file.back')}
        </Button>
      )}
      <h2 ref={title} tabIndex={-1} className={styles['heading']}>
        {t('git.rebaseView.title')}
      </h2>
    </div>
  );
  return (
    <section className={styles['view']} aria-label={t('git.rebaseView.title')}>
      {!editable && header}
      {query.isError ? (
        <GitError code={errorCode(query.error)} onRetry={() => void query.refetch()} />
      ) : !plan ? (
        <Loading />
      ) : plan.block !== null ? (
        <p className={styles['warning']} role="alert">
          <Icon tone="warning" />
          {t(`git.rebaseView.block.${plan.block}`)}
        </p>
      ) : (
        <Plan
          key={state.head}
          base={base}
          commits={plan.commits}
          header={header}
          onClose={onClose}
        />
      )}
    </section>
  );
}
