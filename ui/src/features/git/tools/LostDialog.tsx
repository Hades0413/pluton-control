/** Los commits a los que ya no lleva ninguna rama: se recuperan poniéndoles una. */
import { useQuery } from '@tanstack/react-query';
import { useTranslation } from 'react-i18next';
import { Age } from '../../../components/Age';
import { Button } from '../../../components/Button';
import { Dialog, DialogActions } from '../../../components/Dialog';
import { Loading } from '../../../components/States';
import { errorCode, useTransport } from '../../../transport/transport';
import { GitError } from '../Problem';
import styles from './Tools.module.css';

export function LostDialog({
  id,
  onClose,
  onBranch,
}: {
  id: string;
  onClose: () => void;
  onBranch: (sha: string) => void;
}) {
  const { t } = useTranslation();
  const transport = useTransport();
  const query = useQuery({
    queryKey: ['git', 'lost', id],
    queryFn: () => transport.lostCommits(id),
    staleTime: 0,
    gcTime: 0,
  });
  return (
    <Dialog title={t('git.lost.title')} wide onClose={onClose}>
      <p>{t('git.lost.about')}</p>
      {query.isError && (
        <GitError code={errorCode(query.error)} onRetry={() => void query.refetch()} />
      )}
      {query.isPending && <Loading />}
      {query.data &&
        (query.data.commits.length === 0 ? (
          <p>{t('git.lost.none')}</p>
        ) : (
          <ul className={styles['lost']} aria-label={t('git.lost.title')}>
            {query.data.commits.map(({ sha, message, author, date }) => (
              <li key={sha}>
                <span className={styles['names']}>
                  <span className={styles['subject']}>{message}</span>
                  <span className={styles['muted']}>
                    <code>{sha.slice(0, 7)}</code> {author}, <Age at={date} />
                  </span>
                </span>
                <Button
                  aria-label={t('git.lost.branchAt', { sha: sha.slice(0, 7) })}
                  onClick={() => onBranch(sha)}
                >
                  {t('git.detail.branch')}
                </Button>
              </li>
            ))}
          </ul>
        ))}
      {query.data?.truncated && <p className={styles['muted']}>{t('git.lost.truncated')}</p>}
      <DialogActions>
        <Button onClick={onClose}>{t('git.close')}</Button>
      </DialogActions>
    </Dialog>
  );
}
