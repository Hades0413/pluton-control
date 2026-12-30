/** Las otras carpetas de trabajo del repositorio. Solo se carga si hay alguna. */
import { useQueryClient } from '@tanstack/react-query';
import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useSessionState } from '../../../app/session';
import { DisclosureButton } from '../../../components/Disclosure';
import { errorCode, useTransport, type TransportErrorCode } from '../../../transport/transport';
import { Explain } from '../../help/Help';
import { useGit } from '../context';
import { GitIcon } from '../GitIcon';
import { Menu } from '../Menu';
import { GitError } from '../Problem';
import { REPO_KEY, useStoreRepos } from '../queries';
import styles from '../Refs.module.css';

export function Worktrees() {
  const { t } = useTranslation();
  const transport = useTransport();
  const client = useQueryClient();
  const store = useStoreRepos();
  const { state, running, act, ask } = useGit();
  const [, setRepo] = useSessionState<string | null>(REPO_KEY, null);
  const [open, setOpen] = useState(true);
  const [broken, setBroken] = useState<TransportErrorCode | null>(null);
  const { id } = state.repo;

  const go = async (worktree: string) => {
    setBroken(null);
    try {
      const repo = await transport.openWorktree(id, worktree);
      // Puede ser un repositorio nuevo en la lista: se vuelve a pedir antes de abrirlo.
      store(await transport.localRepos());
      void client.invalidateQueries({ queryKey: ['git', 'repos'] });
      setRepo(repo.id);
    } catch (error) {
      setBroken(errorCode(error));
    }
  };

  return (
    <section className={styles['section']}>
      <h3>
        <DisclosureButton open={open} onClick={() => setOpen(!open)}>
          {t('git.worktrees.title')}{' '}
          <span className={styles['total']}>{state.worktrees.length}</span>
        </DisclosureButton>
      </h3>
      {broken && <GitError code={broken} />}
      {open && <Explain term="worktree" />}
      {open && (
        <ul>
          {state.worktrees.map((tree) => (
            <li key={tree.id} className={styles['row']} data-current={tree.current || undefined}>
              <button
                type="button"
                className={styles['name']}
                title={tree.folder}
                aria-current={tree.current ? 'true' : undefined}
                onClick={tree.current || tree.missing ? undefined : () => void go(tree.id)}
              >
                <GitIcon name="folder" />
                <span className={styles['text']}>
                  <span className={styles['label']}>{tree.name}</span>
                  <span className={styles['meta']}>
                    <span>{tree.branch ?? t('git.repo.noBranch')}</span>
                    {tree.current && <span>{t('git.worktrees.current')}</span>}
                    {tree.main && <span>{t('git.worktrees.main')}</span>}
                    {tree.locked && <span>{t('git.worktrees.locked')}</span>}
                    {tree.missing && <span>{t('git.worktrees.missing')}</span>}
                  </span>
                </span>
              </button>
              <Menu
                label={t('git.refs.actions', { name: tree.name })}
                items={[
                  {
                    label: t('git.worktrees.open'),
                    disabled: tree.current || tree.missing,
                    run: () => void go(tree.id),
                  },
                  {
                    label: t('git.worktrees.remove'),
                    danger: true,
                    disabled: running !== null || tree.current || tree.main || tree.locked,
                    run: () =>
                      ask({
                        kind: 'confirm',
                        title: t('git.confirm.worktree.title', { name: tree.name }),
                        body: t('git.confirm.worktree.body', { folder: tree.folder }),
                        go: t('git.confirm.worktree.go'),
                        run: () => void act({ kind: 'removeWorktree', worktree: tree.id }),
                      }),
                  },
                ]}
              />
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}
