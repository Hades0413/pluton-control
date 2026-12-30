/** Antes de mezclar, recolocar o bajar: qué llegaría y qué archivos chocarían. Mirarlo no toca nada. */
import { useQuery } from '@tanstack/react-query';
import { useTranslation } from 'react-i18next';
import type { GitState } from '../../../bindings/GitState';
import { Button } from '../../../components/Button';
import { Dialog, DialogActions } from '../../../components/Dialog';
import { Loading } from '../../../components/States';
import { errorCode, useTransport } from '../../../transport/transport';
import { Explain } from '../../help/Help';
import { GitError } from '../Problem';
import styles from './Tools.module.css';

export type Incoming = 'merge' | 'rebase' | 'squash' | 'pull';

export function PreviewDialog({
  state,
  mode,
  branch,
  run,
  onClose,
}: {
  state: GitState;
  mode: Incoming;
  branch: string;
  run: () => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const transport = useTransport();
  const { id } = state.repo;
  const current = state.repo.branch ?? t('git.commit.thisBranch');
  const query = useQuery({
    queryKey: ['git', 'preview', id, branch, state.head],
    queryFn: () => transport.mergePreview(id, branch),
    staleTime: 0,
    gcTime: 0,
  });
  const preview = query.data;
  // Sin nada que traer no hay qué mezclar; al bajar, sí: puede haber cosas que aún no se han traído.
  const nothing = mode !== 'pull' && preview?.known === true && preview.incoming === 0;
  return (
    <Dialog title={t(`git.preview.title.${mode}`, { branch, current })} onClose={onClose}>
      {query.isError && (
        <GitError code={errorCode(query.error)} onRetry={() => void query.refetch()} />
      )}
      {query.isPending && <Loading />}
      {preview &&
        (preview.known ? (
          <div className={styles['preview']} role="status">
            {nothing ? (
              <p>{t('git.preview.nothing', { branch })}</p>
            ) : (
              <>
                <p>
                  {mode === 'rebase'
                    ? `${t('git.preview.moved', { count: preview.own })} ${t('git.preview.onTop', { count: preview.incoming })}`
                    : t('git.preview.incoming', { count: preview.incoming })}
                </p>
                {preview.conflicts.length === 0 ? (
                  <p>{t('git.preview.clean')}</p>
                ) : (
                  <>
                    <p className={styles['warn']}>
                      {t(mode === 'rebase' ? 'git.preview.mayClash' : 'git.preview.clash', {
                        count: preview.conflicts.length,
                      })}
                    </p>
                    <ul className={styles['paths']}>
                      {preview.conflicts.map((path) => (
                        <li key={path}>
                          <code>{path}</code>
                        </li>
                      ))}
                    </ul>
                  </>
                )}
              </>
            )}
          </div>
        ) : (
          <p role="status">{t('git.preview.unknown')}</p>
        ))}
      {mode === 'squash' && <p>{t('git.preview.squash')}</p>}
      {(mode === 'rebase' || mode === 'squash') && <Explain term={mode} />}
      {mode === 'pull' && <p className={styles['muted']}>{t('git.preview.lastFetch')}</p>}
      <DialogActions>
        <Button onClick={onClose}>{t('git.confirm.cancel')}</Button>
        <Button
          variant="primary"
          disabled={query.isPending || nothing}
          onClick={() => {
            onClose();
            run();
          }}
        >
          {t(`git.preview.go.${mode}`)}
        </Button>
      </DialogActions>
    </Dialog>
  );
}
