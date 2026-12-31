/** Un archivo en el centro: sus cambios (bloque a bloque), los commits que lo tocaron y quién escribió cada línea. */
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { useEffect, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { GitArea } from '../../bindings/GitArea';
import { useSessionState } from '../../app/session';
import { Button } from '../../components/Button';
import { Checkbox } from '../../components/Checkbox';
import { ImageDiff, isImage } from '../diff/image';
import { IGNORE_SPACES } from '../diff/spaces';
import { Loading } from '../../components/States';
import { Tabs } from '../../components/Tabs';
import { dateTime, shortDate } from '../../format/format';
import { useNowText } from '../../format/now';
import { errorCode, useTransport } from '../../transport/transport';
import { GitError } from './Problem';
import { ActionButton } from './Action';
import { useLocalCommit } from './CommitPanel';
import { useGit, type FileChoice, type FileView as View } from './context';
import { FileViewDiff } from './FileViewDiff';
import styles from './FileView.module.css';
import { GitIcon } from './GitIcon';
import { known } from './queries';
import { gap, useVirtual } from './useVirtual';

const FILE_HISTORY = 200;

function Note({ children }: { children: string }) {
  return <p className={styles['note']}>{children}</p>;
}

function AreaDiff({
  path,
  area,
  onDiscard,
}: {
  path: string;
  area: GitArea;
  onDiscard: (hunk: string) => void;
}) {
  const { t } = useTranslation();
  const transport = useTransport();
  const { state, running, act } = useGit();
  const { id } = state.repo;
  const [ignore, setIgnore] = useSessionState(IGNORE_SPACES, false);
  const query = useQuery({
    queryKey: ['git', 'diff', id, area, path, ignore],
    queryFn: () => transport.localDiff(id, area, path, !ignore),
    staleTime: 0,
    gcTime: 0,
    refetchOnWindowFocus: true,
    // Al marcar la casilla no se vacía la vista (ni se pierde el foco) mientras llega; de otro archivo, nada.
    placeholderData: (previous, before) => (before?.queryKey[4] === path ? previous : undefined),
  });
  if (query.isError) {
    return <GitError code={errorCode(query.error)} onRetry={() => void query.refetch()} />;
  }
  if (!query.data) {
    return <Loading />;
  }
  const { file, hunks } = query.data;
  const staged = area === 'staged';
  const blocked = running !== null;
  const block = (index: number) => t('git.file.blockNumber', { number: index + 1 });
  if (isImage(path) && file.diff.kind === 'withheld' && file.diff.reason !== 'secretsFile') {
    return (
      <div className={styles['scroll']}>
        <ImageDiff
          path={path}
          // Bajo la clave de las diferencias: tras una acción se vuelven a pedir con ellas.
          queryKey={['git', 'diff', id, area, path, 'images']}
          load={() => transport.localImages(id, { kind: 'area', area }, path, file.previousPath)}
        />
      </div>
    );
  }
  return (
    <FileViewDiff
      diff={file.diff}
      path={path}
      options={
        <>
          <Checkbox label={t('viewer.ignoreSpaces')} checked={ignore} onChange={setIgnore} />
          {ignore && <span className={styles['meta']}>{t('viewer.ignoreSpacesBlocks')}</span>}
        </>
      }
      actions={
        hunks.length === 0 || ignore
          ? undefined
          : {
              staged,
              blocked,
              hunk: (index) => (
                <span className={styles['blockActions']}>
                  <ActionButton
                    aria-label={`${t(staged ? 'git.file.unstageBlock' : 'git.file.stageBlock')}, ${block(index)}`}
                    blocked={blocked}
                    onClick={() =>
                      void act({
                        kind: staged ? 'unstageHunk' : 'stageHunk',
                        path,
                        hunk: hunks[index]!,
                      })
                    }
                  >
                    {t(staged ? 'git.file.unstageBlock' : 'git.file.stageBlock')}
                  </ActionButton>
                  {!staged && (
                    <ActionButton
                      aria-label={`${t('git.lines.discardBlock')}, ${block(index)}`}
                      blocked={blocked}
                      onClick={() => onDiscard(hunks[index]!)}
                    >
                      {t('git.lines.discardBlock')}
                    </ActionButton>
                  )}
                </span>
              ),
              lines: (index, lines) =>
                void act({
                  kind: staged ? 'unstageLines' : 'stageLines',
                  path,
                  hunk: hunks[index]!,
                  lines,
                }),
            }
      }
    />
  );
}

/** Descartar un bloque: se confirma, y lo que deja en «Guardado aparte» se puede recuperar desde aquí mismo. */
function useDiscardBlock(path: string) {
  const { t } = useTranslation();
  const client = useQueryClient();
  const { state, act, ask } = useGit();
  const { id } = state.repo;
  const [left, setLeft] = useState<{ path: string; copies: readonly string[] } | null>(null);
  const copies = (left?.path === path ? left.copies : []).filter((sha) =>
    state.stashes.some((each) => each.sha === sha),
  );
  const discard = (hunk: string) =>
    ask({
      kind: 'confirm',
      title: t('git.lines.confirm.title'),
      body: t('git.lines.confirm.body'),
      go: t('git.lines.confirm.go'),
      run: () => {
        const before = new Set(state.stashes.map(({ sha }) => sha));
        void act({ kind: 'discardHunk', path, hunk }).then((done) => {
          if (done) {
            const now = known(client, id)?.stashes ?? [];
            setLeft({
              path,
              copies: now
                .filter(({ sha, backup }) => backup && !before.has(sha))
                .map(({ sha }) => sha),
            });
          }
        });
      },
    });
  const undo = async () => {
    for (const sha of copies) {
      if (!(await act({ kind: 'stashApply', sha, remove: true }))) {
        return;
      }
    }
  };
  return { discard, undo, pending: copies.length > 0 };
}

function CommitDiff({ path, sha }: { path: string; sha: string }) {
  const { t } = useTranslation();
  const transport = useTransport();
  const { state } = useGit();
  const query = useLocalCommit(state.repo.id, sha);
  if (query.isError) {
    return <GitError code={errorCode(query.error)} onRetry={() => void query.refetch()} />;
  }
  if (!query.data) {
    return <Loading />;
  }
  const file = query.data.files.find((each) => each.path === path);
  if (!file) {
    return <Note>{t('git.file.gone')}</Note>;
  }
  if (isImage(path) && file.diff.kind === 'withheld' && file.diff.reason !== 'secretsFile') {
    return (
      <div className={styles['scroll']}>
        <ImageDiff
          path={path}
          queryKey={['git', 'commit-images', state.repo.id, sha, path]}
          load={() =>
            transport.localImages(state.repo.id, { kind: 'commit', sha }, path, file.previousPath)
          }
        />
      </div>
    );
  }
  return <FileViewDiff diff={file.diff} path={path} />;
}

function When({ at }: { at: number }) {
  const { i18n } = useTranslation();
  const text = useNowText((now) => shortDate(at, now, i18n.language));
  return <time title={dateTime(at, i18n.language)}>{text}</time>;
}

function FileHistory({ path }: { path: string }) {
  const { t } = useTranslation();
  const transport = useTransport();
  const { state, openCommit } = useGit();
  const { id } = state.repo;
  const query = useQuery({
    queryKey: ['git', 'fileHistory', id, path, state.head],
    queryFn: () => transport.localHistory(id, FILE_HISTORY, path),
    gcTime: 0,
  });
  if (query.isError) {
    return <GitError code={errorCode(query.error)} onRetry={() => void query.refetch()} />;
  }
  if (!query.data) {
    return <Loading />;
  }
  const { commits, truncated } = query.data;
  if (commits.length === 0) {
    return <Note>{t('git.file.noHistory')}</Note>;
  }
  return (
    <div className={styles['scroll']}>
      <ul className={styles['commits']} aria-label={t('git.file.history')}>
        {commits.map((commit) => (
          <li key={commit.sha}>
            <button type="button" onClick={() => openCommit(commit.sha)}>
              <span className={styles['message']}>{commit.message}</span>
              <span className={styles['meta']}>
                {commit.author}, <When at={commit.date} />
              </span>
              <code className={styles['meta']}>{commit.sha.slice(0, 7)}</code>
            </button>
          </li>
        ))}
      </ul>
      {truncated && <Note>{t('git.history.truncated', { count: FILE_HISTORY })}</Note>}
    </div>
  );
}

function Blame({ path }: { path: string }) {
  const { t } = useTranslation();
  const transport = useTransport();
  const { state, openCommit } = useGit();
  const { id } = state.repo;
  const query = useQuery({
    queryKey: ['git', 'blame', id, path],
    queryFn: () => transport.blame(id, path),
    staleTime: 0,
    gcTime: 0,
  });
  const lines = query.data?.lines ?? [];
  const virtual = useVirtual(lines.length);
  const { scroller } = virtual;
  if (query.isError) {
    return <GitError code={errorCode(query.error)} onRetry={() => void query.refetch()} />;
  }
  if (!query.data) {
    return <Loading />;
  }
  if (query.data.withheld) {
    return <Note>{t('git.file.blameWithheld')}</Note>;
  }
  return (
    <div
      ref={scroller}
      className={styles['scroll']}
      role="region"
      aria-label={t('git.file.lines')}
      tabIndex={0}
    >
      <div ref={gap(virtual.before)} />
      <ol className={styles['blame']}>
        {lines.slice(virtual.first, virtual.last).map((line, at) => {
          const index = virtual.first + at;
          // Quién, solo en la primera línea de cada tramo seguido: se ve dónde cambia la mano.
          const starts = at === 0 || lines[index - 1]?.sha !== line.sha;
          return (
            <li
              key={line.line}
              data-vrow=""
              data-starts={starts || undefined}
              aria-posinset={index + 1}
              aria-setsize={lines.length}
            >
              <span className={styles['who']}>
                {starts &&
                  (line.sha === null ? (
                    <span className={styles['meta']}>{t('git.file.unsaved')}</span>
                  ) : (
                    <button
                      type="button"
                      title={line.message}
                      onClick={() => openCommit(line.sha!)}
                    >
                      <span>{line.author}</span>
                      {line.date !== null && <When at={line.date} />}
                    </button>
                  ))}
                {!starts && <span className="visually-hidden">{line.author}</span>}
              </span>
              <span className={styles['number']}>{line.line}</span>
              <code>{line.text}</code>
            </li>
          );
        })}
      </ol>
      <div ref={gap(virtual.after)} />
      {query.data.truncated && <Note>{t('git.file.blameTruncated')}</Note>}
    </div>
  );
}

export function FileView({
  file,
  view,
  onView,
  onClose,
}: {
  file: FileChoice;
  view: View;
  onView: (view: View) => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const { state, running } = useGit();
  const title = useRef<HTMLHeadingElement>(null);
  const { path, source } = file;
  const blockDiscard = useDiscardBlock(path);

  // Al abrir otro archivo el foco va a su nombre.
  useEffect(() => {
    title.current?.focus();
  }, [path]);

  // Si al preparar o quitar ya no queda nada en ese lado, se sigue el archivo al otro.
  let area: GitArea | null = null;
  if (typeof source === 'string') {
    const has = (side: GitArea) =>
      state[side].some((each) => each.path === path) ||
      (side === 'unstaged' && state.conflicts.some((each) => each.path === path));
    const other = source === 'staged' ? 'unstaged' : 'staged';
    area = has(source) ? source : has(other) ? other : null;
  }

  return (
    <section className={styles['view']} aria-label={t('git.file.label', { path })}>
      <div className={styles['head']}>
        <Button onClick={onClose}>
          <GitIcon name="back" />
          {t('git.file.back')}
        </Button>
        <h2 ref={title} tabIndex={-1} className={styles['path']}>
          {path}
        </h2>
        {typeof source === 'string' && area && (
          <span className={styles['meta']}>{t(`git.changes.${area}`)}</span>
        )}
      </div>
      <Tabs
        label={t('git.file.views')}
        value={view}
        options={[
          ['diff', t('git.file.diff')],
          ['history', t('git.file.history')],
          ['blame', t('git.file.blame')],
        ]}
        onChange={onView}
      />
      {blockDiscard.pending && (
        <div className={styles['undo']}>
          <span>{t('git.lines.discarded')}</span>
          <ActionButton blocked={running !== null} onClick={() => void blockDiscard.undo()}>
            {t('git.lines.undo')}
          </ActionButton>
        </div>
      )}
      <div className={styles['content']}>
        {view === 'history' ? (
          <FileHistory path={path} />
        ) : view === 'blame' ? (
          <Blame path={path} />
        ) : typeof source !== 'string' ? (
          <CommitDiff path={path} sha={source.sha} />
        ) : area ? (
          <AreaDiff path={path} area={area} onDiscard={blockDiscard.discard} />
        ) : (
          <Note>{t('git.file.gone')}</Note>
        )}
      </div>
    </section>
  );
}
