/** El commit elegido: qué dice, quién, qué archivos cambió y qué se puede hacer con él. */
import { useQuery } from '@tanstack/react-query';
import { lazy, Suspense, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Age } from '../../components/Age';
import { Button } from '../../components/Button';
import { CopyButton } from '../../components/CopyButton';
import { Loading } from '../../components/States';
import { errorCode, useTransport } from '../../transport/transport';
import { ChangesViewer, fromLocalCommit } from '../diff/viewer';
import { GitError } from './Problem';
import changes from './Changes.module.css';
import styles from './CommitPanel.module.css';
import { useGit, type FileChoice } from './context';
import { FileRow } from './FileRows';
import { GitIcon } from './GitIcon';
import { Menu } from './Menu';
import { useCommitItems } from './tools/commitItems';

const OpenInMenu = lazy(async () => ({
  default: (await import('./tools/OpenInMenu')).OpenInMenu,
}));

export function useLocalCommit(id: string, sha: string | null) {
  const transport = useTransport();
  return useQuery({
    queryKey: ['git', 'commit', id, sha],
    queryFn: () => transport.localCommit(id, sha!),
    enabled: sha !== null,
    staleTime: 60_000,
    gcTime: 60_000,
  });
}

const LETTER = {
  added: 'A',
  removed: 'D',
  modified: 'M',
  renamed: 'R',
  copied: 'C',
  changed: 'T',
  unchanged: '=',
} as const;

const WORD = {
  added: 'added',
  removed: 'deleted',
  modified: 'modified',
  renamed: 'renamed',
  copied: 'added',
  changed: 'typeChanged',
  unchanged: 'modified',
} as const;

export function CommitPanel({
  sha,
  selected,
  onBack,
}: {
  sha: string;
  selected: FileChoice | null;
  onBack: () => void;
}) {
  const { t } = useTranslation();
  const transport = useTransport();
  const { state, running, act, ask, openFile, openCommit, say } = useGit();
  const items = useCommitItems();
  const query = useLocalCommit(state.repo.id, sha);
  const commit = query.data;
  const [viewing, setViewing] = useState(false);
  const [opening, setOpening] = useState<{ path: string; x: number; y: number } | null>(null);
  const blocked = running !== null || state.operation !== null;
  const changed = [...state.staged, ...state.unstaged];
  /** Vuelve a dejar un archivo como estaba en este commit; si tiene cambios, antes se avisa. */
  const restore = (path: string) => {
    const run = () => void act({ kind: 'restoreFile', sha, path });
    if (changed.some((file) => file.path === path)) {
      ask({
        kind: 'confirm',
        title: t('git.confirm.restore.title'),
        body: t('git.confirm.restore.body', { path }),
        go: t('git.confirm.restore.go'),
        run,
      });
    } else {
      run();
    }
  };

  return (
    <section className={styles['panel']} aria-label={t('git.detail.label')}>
      <div className={styles['back']}>
        <Button onClick={onBack}>
          <GitIcon name="back" />
          {t('git.detail.back')}
        </Button>
      </div>
      {query.isError && (
        <GitError code={errorCode(query.error)} onRetry={() => void query.refetch()} />
      )}
      {query.isPending && <Loading />}
      {commit && (
        <>
          <h2 className={styles['title']}>{commit.title}</h2>
          {commit.body && <p className={styles['text']}>{commit.body}</p>}
          <p className={styles['muted']}>
            {commit.author}, <Age at={commit.date} />
          </p>
          <div className={styles['id']}>
            <code>{commit.sha.slice(0, 7)}</code>
            <CopyButton text={commit.sha} label={t('git.detail.copy')} />
            {commit.parents.map((parent) => (
              <button
                key={parent}
                type="button"
                className={styles['parent']}
                onClick={() => openCommit(parent)}
              >
                {t('git.detail.parent', { sha: parent.slice(0, 7) })}
              </button>
            ))}
          </div>
          <div className={styles['actions']}>
            {commit.files.length > 0 && (
              <Button variant="primary" onClick={() => setViewing(true)}>
                {t('git.detail.viewAll')}
              </Button>
            )}
            <Menu
              label={t('git.detail.actions')}
              items={items({ sha, message: commit.title, parents: commit.parents })}
            >
              {t('git.detail.actions')}
              <GitIcon name="more" />
            </Menu>
            {commit.url && (
              <Button onClick={() => void transport.openLink(commit.url!).catch(() => undefined)}>
                {t('git.detail.github')}
              </Button>
            )}
          </div>
          <div className={changes['head']}>
            <h3>{t('git.detail.files', { count: commit.files.length })}</h3>
          </div>
          <ul className={styles['files']}>
            {commit.files.map((file) => (
              <FileRow
                key={file.path}
                path={file.path}
                status={file.status}
                letter={LETTER[file.status]}
                word={t(`git.changes.status.${WORD[file.status]}`)}
                selected={selected?.path === file.path}
                onOpen={() => openFile({ path: file.path, source: { sha } })}
                items={[
                  {
                    label: t('git.changes.open'),
                    run: () => openFile({ path: file.path, source: { sha } }),
                  },
                  {
                    label: t('git.changes.fileHistory'),
                    run: () => openFile({ path: file.path, source: { sha } }, 'history'),
                  },
                  {
                    label: t('git.openIn.button'),
                    run: () => {
                      const at = document.activeElement?.getBoundingClientRect();
                      setOpening({ path: file.path, x: at?.left ?? 0, y: at?.bottom ?? 0 });
                    },
                  },
                  // Si aquí se borró, no hay versión que recuperar.
                  ...(file.status === 'removed'
                    ? []
                    : [
                        {
                          label: t('git.detail.restore'),
                          disabled: blocked,
                          run: () => restore(file.path),
                        },
                      ]),
                ]}
              >
                <span className={styles['delta']} aria-hidden="true">
                  <span className={styles['plus']}>+{file.additions}</span>
                  <span className={styles['minus']}>−{file.deletions}</span>
                </span>
              </FileRow>
            ))}
          </ul>
          {commit.moreFiles && <p className={styles['muted']}>{t('git.detail.moreFiles')}</p>}
          {opening && (
            <Suspense>
              <OpenInMenu
                id={state.repo.id}
                {...opening}
                onError={() => say(t('git.openIn.failed'))}
                onClose={() => setOpening(null)}
              />
            </Suspense>
          )}
          {viewing && (
            <ChangesViewer data={fromLocalCommit(commit)} onClose={() => setViewing(false)} />
          )}
        </>
      )}
    </section>
  );
}
