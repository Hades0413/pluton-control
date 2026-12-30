/** El commit elegido: qué dice, quién, qué archivos cambió y qué se puede hacer con él. */
import { useQuery } from '@tanstack/react-query';
import { useTranslation } from 'react-i18next';
import { Age } from '../../components/Age';
import { Button } from '../../components/Button';
import { CopyButton } from '../../components/CopyButton';
import { Loading } from '../../components/States';
import { errorCode, useTransport } from '../../transport/transport';
import { GitError } from './Problem';
import changes from './Changes.module.css';
import styles from './CommitPanel.module.css';
import { useGit, type FileChoice } from './context';
import { FileRow } from './FileRows';
import { GitIcon } from './GitIcon';
import { Menu } from './Menu';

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
  const { state, running, act, ask, openFile, openCommit } = useGit();
  const query = useLocalCommit(state.repo.id, sha);
  const commit = query.data;
  const branch = state.repo.branch ?? t('git.commit.thisBranch');
  const blocked = running !== null;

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
            <Menu
              label={t('git.detail.actions')}
              items={[
                {
                  label: t('git.detail.branch'),
                  disabled: blocked,
                  run: () => ask({ kind: 'newBranch', from: sha, fromLabel: sha.slice(0, 7) }),
                },
                {
                  label: t('git.detail.tag'),
                  disabled: blocked,
                  run: () => ask({ kind: 'tag', sha }),
                },
                {
                  label: t('git.detail.cherryPick', { branch }),
                  disabled: blocked || sha === state.head,
                  run: () => void act({ kind: 'cherryPick', sha }),
                },
                {
                  label: t('git.detail.revert'),
                  disabled: blocked,
                  run: () => void act({ kind: 'revert', sha }),
                },
                {
                  label: t('git.detail.reset'),
                  danger: true,
                  disabled: blocked || sha === state.head,
                  run: () => ask({ kind: 'reset', sha, message: commit.title, branch }),
                },
              ]}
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
              >
                <span className={styles['delta']} aria-hidden="true">
                  <span className={styles['plus']}>+{file.additions}</span>
                  <span className={styles['minus']}>−{file.deletions}</span>
                </span>
              </FileRow>
            ))}
          </ul>
          {commit.moreFiles && <p className={styles['muted']}>{t('git.detail.moreFiles')}</p>}
        </>
      )}
    </section>
  );
}
