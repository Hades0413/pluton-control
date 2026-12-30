/**
 * Un archivo en conflicto, trozo a trozo: arriba los dos lados del trozo actual, en medio qué hacer con él y abajo cómo
 * queda el archivo. Lo decidido se recuerda en la sesión hasta guardarlo o salir a propósito.
 */
import { useQuery } from '@tanstack/react-query';
import { useEffect, useId, useRef, useState, type KeyboardEvent, type ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import { useSession, useSessionState } from '../../../app/session';
import type { ConflictFile } from '../../../bindings/ConflictFile';
import { Button } from '../../../components/Button';
import { Loading } from '../../../components/States';
import { errorCode, useTransport } from '../../../transport/transport';
import { Explain } from '../../help/Help';
import { ActionButton } from '../Action';
import { useGit } from '../context';
import { GitIcon } from '../GitIcon';
import { GitError } from '../Problem';
import styles from './ConflictView.module.css';
import {
  assemble,
  chosen,
  CHOICES,
  clip,
  conflicts,
  edges,
  restore,
  save,
  UNDECIDED,
  type Choice,
  type Conflict,
  type Decision,
  type Saved,
} from './model';

/** Un trozo de texto del archivo, recortado si es enorme. */
function Code({ text, label }: { text: string; label: string }) {
  const { t } = useTranslation();
  const shown = clip(text);
  return (
    <>
      <pre className={styles['code']} role="region" aria-label={label} tabIndex={0}>
        {shown.text || <span className={styles['muted']}>{t('git.conflictView.nothing')}</span>}
      </pre>
      {shown.more && <p className={styles['muted']}>{t('git.conflictView.cut')}</p>}
    </>
  );
}

function Same({ text }: { text: string }) {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  const { head, tail, hidden } = edges(text);
  if (open || hidden === 0) {
    const shown = clip(text);
    return (
      <>
        <pre className={styles['same']}>{shown.text}</pre>
        {shown.more && <p className={styles['muted']}>{t('git.conflictView.cut')}</p>}
        {hidden > 0 && (
          <button type="button" className={styles['fold']} onClick={() => setOpen(false)}>
            {t('git.conflictView.fold')}
          </button>
        )}
      </>
    );
  }
  return (
    <>
      <pre className={styles['same']}>{head}</pre>
      <button type="button" className={styles['fold']} onClick={() => setOpen(true)}>
        {t('git.conflictView.same', { count: hidden })}
      </button>
      <pre className={styles['same']}>{tail}</pre>
    </>
  );
}

function Side({
  title,
  text,
  on,
  pick,
}: {
  title: string;
  text: string;
  on: boolean;
  pick: { label: string; run: () => void };
}) {
  return (
    <div className={styles['side']} data-on={on || undefined}>
      <h3>{title}</h3>
      <Code text={text} label={title} />
      <Button aria-pressed={on} onClick={pick.run}>
        {pick.label}
      </Button>
    </div>
  );
}

function Editor({
  file,
  header,
  onClose,
}: {
  file: ConflictFile;
  header: ReactNode;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const session = useSession();
  const { state, running, act, ask } = useGit();
  const { path } = file;
  const key = `git.conflict.${state.repo.id}.${path}`;
  const [saved, setSaved] = useSessionState<Saved | null>(key, null);
  const [index, setIndex] = useSessionState<number>(`${key}.at`, 0);
  const found = conflicts(file.pieces);
  const { decisions, changed, orphans } = restore(saved, file.version, found);
  const at = Math.min(index, found.length - 1);
  const piece = found[at]!;
  const decision = decisions[at]!;
  const result = assemble(file.pieces, decisions);
  const pending = decisions.filter(({ choice }) => choice === null).length;
  const operation = state.operation ?? 'conflicts';
  const rebasing = operation === 'rebase';
  const manualId = useId();
  const root = useRef<HTMLDivElement>(null);

  const names = {
    current: t(rebasing ? 'git.conflictView.mineRebase' : 'git.conflictView.mine', {
      label: file.currentLabel,
    }),
    incoming: t(rebasing ? 'git.conflictView.theirsRebase' : 'git.conflictView.theirs', {
      label: file.incomingLabel,
    }),
  };

  const keep = (next: Decision[]) => setSaved(save(file.version, found, next));
  const decide = (choice: Choice) => {
    const next = [...decisions];
    // A mano se parte de lo que hubiera elegido, o de los dos lados.
    const text =
      choice === 'manual' && decision.text === null
        ? (chosen(piece, decision) ?? chosen(piece, { choice: 'both', text: null }))
        : decision.text;
    next[at] = { choice, text };
    keep(next);
  };
  const all = (choice: 'current' | 'incoming') =>
    keep(decisions.map((each) => ({ ...each, choice })));
  const go = (next: number) => setIndex(Math.max(0, Math.min(found.length - 1, next)));

  const leave = () => {
    const forget = () => {
      session.forget(key);
      onClose();
    };
    if (decisions.some(({ choice }) => choice !== null)) {
      ask({
        kind: 'confirm',
        title: t('git.conflictView.leave.title'),
        body: t('git.conflictView.leave.body'),
        go: t('git.conflictView.leave.go'),
        run: forget,
      });
    } else {
      forget();
    }
  };

  const submit = async () => {
    if (result === null) {
      return;
    }
    // Se anota la versión con la que se decidió: si el archivo ha cambiado, se avisa al releerlo.
    keep(decisions);
    if (await act({ kind: 'saveConflict', path, version: file.version, text: result })) {
      session.forget(key);
      onClose();
    }
  };

  const onKeyDown = (event: KeyboardEvent) => {
    if (event.altKey && (event.key === 'ArrowDown' || event.key === 'ArrowUp')) {
      event.preventDefault();
      go(at + (event.key === 'ArrowDown' ? 1 : -1));
    } else if (event.key === 'Enter' && (event.ctrlKey || event.metaKey)) {
      event.preventDefault();
      if (running === null) {
        void submit();
      }
    } else if (event.key === 'Escape' && !event.defaultPrevented) {
      event.preventDefault();
      event.stopPropagation();
      leave();
    }
  };

  return (
    <div ref={root} className={styles['editor']} onKeyDown={onKeyDown}>
      {header}
      {changed && (
        <div className={styles['notice']} role="alert">
          <p>{t('git.conflictView.changed')}</p>
          {orphans.map((text, each) => (
            <Code key={each} text={text} label={t('git.conflictView.written')} />
          ))}
          <Button onClick={() => keep(decisions)}>{t('git.conflictView.understood')}</Button>
        </div>
      )}
      <div className={styles['row']}>
        <strong role="status">
          {t('git.conflictView.position', { number: at + 1, total: found.length })}
        </strong>
        <Button
          aria-keyshortcuts="Alt+ArrowUp"
          aria-disabled={at === 0 || undefined}
          onClick={() => go(at - 1)}
        >
          {t('git.conflictView.previous')}
        </Button>
        <Button
          aria-keyshortcuts="Alt+ArrowDown"
          aria-disabled={at === found.length - 1 || undefined}
          onClick={() => go(at + 1)}
        >
          {t('git.conflictView.next')}
        </Button>
        <span className={`${styles['row']} ${styles['all']}`}>
          <Button onClick={() => all('current')}>{t('git.conflictView.allMine')}</Button>
          <Button onClick={() => all('incoming')}>{t('git.conflictView.allTheirs')}</Button>
        </span>
      </div>
      <div className={styles['sides']}>
        {(['current', 'incoming'] as const).map((side) => (
          <Side
            key={side}
            title={names[side]}
            text={piece[side]}
            on={decision.choice === side}
            pick={{ label: t(`git.conflictView.take.${side}`), run: () => decide(side) }}
          />
        ))}
      </div>
      <div className={styles['row']} role="group" aria-label={t('git.conflictView.other')}>
        {CHOICES.slice(2).map((choice) => (
          <Button
            key={choice}
            aria-pressed={decision.choice === choice}
            onClick={() => decide(choice)}
          >
            {t(`git.conflictView.take.${choice}`)}
          </Button>
        ))}
      </div>
      {decision.choice === 'manual' && (
        <div className={styles['manual']}>
          <label htmlFor={manualId}>{t('git.conflictView.manual')}</label>
          <textarea
            id={manualId}
            spellCheck={false}
            rows={6}
            value={decision.text ?? ''}
            onChange={(event) => {
              const next = [...decisions];
              next[at] = { choice: 'manual', text: event.target.value };
              keep(next);
            }}
          />
        </div>
      )}
      {piece.base !== null && (
        <details className={styles['before']}>
          <summary>{t('git.conflictView.base')}</summary>
          <Code text={piece.base} label={t('git.conflictView.base')} />
        </details>
      )}
      <Result
        pieces={file.pieces}
        decisions={decisions}
        at={at}
        onJump={(next) => {
          go(next);
          root.current?.scrollIntoView?.({ block: 'start' });
        }}
      />
      <div className={`${styles['row']} ${styles['actions']}`}>
        <ActionButton
          variant="primary"
          blocked={result === null || running !== null}
          busy={running === 'saveConflict'}
          onClick={() => void submit()}
        >
          {t('git.conflictView.save')}
        </ActionButton>
        <Button onClick={leave}>{t('git.conflictView.cancel')}</Button>
        <span className={styles['muted']}>
          {pending > 0
            ? t('git.conflictView.pending', { count: pending })
            : t('git.conflictView.ready')}
        </span>
        <Explain term="conflict" />
      </div>
    </div>
  );
}

function Result({
  pieces,
  decisions,
  at,
  onJump,
}: {
  pieces: ConflictFile['pieces'];
  decisions: readonly Decision[];
  at: number;
  onJump: (conflict: number) => void;
}) {
  const { t } = useTranslation();
  const title = useId();
  // Cada trozo en conflicto lleva su número: cuántos hay antes de él.
  const numbers = pieces.map((_, index) => conflicts(pieces.slice(0, index)).length);
  const part = (piece: Conflict, number: number) => {
    const text = chosen(piece, decisions[number] ?? UNDECIDED);
    const shown = text === null ? null : clip(text);
    return (
      <div
        key={number}
        className={styles['part']}
        data-pending={text === null || undefined}
        data-current={number === at || undefined}
      >
        <button type="button" className={styles['fold']} onClick={() => onJump(number)}>
          {t(text === null ? 'git.conflictView.undecided' : 'git.conflictView.decided', {
            number: number + 1,
          })}
        </button>
        {shown && <pre className={styles['same']}>{shown.text}</pre>}
        {shown?.more && <p className={styles['muted']}>{t('git.conflictView.cut')}</p>}
      </div>
    );
  };
  return (
    <div>
      <h3 id={title}>{t('git.conflictView.result')}</h3>
      <div className={styles['result']} role="region" aria-labelledby={title} tabIndex={0}>
        {pieces.map((piece, index) =>
          piece.kind === 'same' ? (
            <Same key={`same-${index}`} text={piece.text} />
          ) : (
            part(piece, numbers[index]!)
          ),
        )}
      </div>
    </div>
  );
}

function Blocked({ file, onClose }: { file: ConflictFile; onClose: () => void }) {
  const { t } = useTranslation();
  const { state, running, act, ask } = useGit();
  const operation = state.operation ?? 'conflicts';
  const branch = state.repo.branch ?? t('git.commit.thisBranch');
  return (
    <div className={styles['notice']} role="alert">
      <p>
        <strong>{t(`git.conflictView.block.${file.block!}`)}</strong>
      </p>
      <p>{t('git.conflictView.whole')}</p>
      <p>{t(`git.op.${operation}.legend`, { branch })}</p>
      <div className={styles['row']}>
        {(['current', 'incoming'] as const).map((side) => (
          <ActionButton
            key={side}
            blocked={running !== null}
            onClick={() =>
              ask({
                kind: 'confirm',
                title: t('git.conflictView.side.title'),
                body: t('git.op.overwrites'),
                go: t(`git.op.${operation}.${side}`, { branch }),
                run: () =>
                  void act({ kind: 'resolveConflict', path: file.path, side }).then(
                    (done) => done && onClose(),
                  ),
              })
            }
          >
            {t(`git.op.${operation}.${side}`, { branch })}
          </ActionButton>
        ))}
      </div>
    </div>
  );
}

export function ConflictView({ path, onClose }: { path: string; onClose: () => void }) {
  const { t } = useTranslation();
  const transport = useTransport();
  const { state, running } = useGit();
  const { id } = state.repo;
  const title = useRef<HTMLHeadingElement>(null);
  const query = useQuery({
    queryKey: ['git', 'conflict', id, path],
    queryFn: () => transport.conflictFile(id, path),
    staleTime: 0,
    gcTime: 0,
    refetchOnWindowFocus: true,
  });
  const { refetch } = query;

  const loaded = query.data !== undefined;
  useEffect(() => {
    title.current?.focus();
    // Con la banda de la operación encima, se baja hasta el editor.
    title.current?.scrollIntoView?.({ block: 'start' });
  }, [path, loaded]);
  // Al acabar una acción (guardar que no se pudo) se relee: la versión dice si el archivo es otro.
  const busy = useRef(false);
  useEffect(() => {
    if (busy.current && running === null) {
      void refetch();
    }
    busy.current = running !== null;
  }, [running, refetch]);

  const file = query.data;
  const editable = file !== undefined && file.block === null && conflicts(file.pieces).length > 0;
  const header = (
    <div className={styles['row']}>
      {/* Con el editor cargado se sale por su pie o con Escape, que preguntan antes de perder nada. */}
      {!editable && (
        <Button onClick={onClose}>
          <GitIcon name="back" />
          {t('git.file.back')}
        </Button>
      )}
      <h2 ref={title} tabIndex={-1} className={styles['path']}>
        {path}
      </h2>
    </div>
  );
  return (
    <section className={styles['view']} aria-label={t('git.conflictView.label', { path })}>
      {!editable && header}
      {query.isError && !file ? (
        <GitError code={errorCode(query.error)} onRetry={() => void refetch()} />
      ) : !file ? (
        <Loading />
      ) : file.block !== null ? (
        <Blocked file={file} onClose={onClose} />
      ) : !editable ? (
        <p>{t('git.conflictView.none')}</p>
      ) : (
        <Editor file={file} header={header} onClose={onClose} />
      )}
    </section>
  );
}
