/** Dos commits, o uno con la carpeta: qué archivos cambian y sus diferencias. */
import { useQuery } from '@tanstack/react-query';
import { useEffect, useRef } from 'react';
import { useTranslation } from 'react-i18next';
import { Button } from '../../../components/Button';
import { Loading } from '../../../components/States';
import { errorCode, useTransport } from '../../../transport/transport';
import { FileDiffs } from '../../diff/FileDiffs';
import { useGit } from '../context';
import { GitIcon } from '../GitIcon';
import { GitError } from '../Problem';
import styles from './Tools.module.css';

export function CompareView({
  from,
  to,
  onClose,
}: {
  from: string;
  to: string | null;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const transport = useTransport();
  const { state } = useGit();
  const { id } = state.repo;
  const title = useRef<HTMLHeadingElement>(null);
  const query = useQuery({
    // Con la carpeta de por medio, lo de antes puede haber cambiado.
    queryKey: ['git', 'compare', id, from, to, state.head],
    queryFn: () => transport.compareCommits(id, from, to),
    staleTime: to === null ? 0 : 60_000,
    gcTime: 0,
  });
  useEffect(() => {
    title.current?.focus();
  }, [from, to]);
  const names = { from: from.slice(0, 7), to: to?.slice(0, 7) ?? t('git.compare.folder') };
  const compare = query.data;
  return (
    <section className={styles['view']} aria-label={t('git.compare.label', names)}>
      <div className={styles['head']}>
        <Button onClick={onClose}>
          <GitIcon name="back" />
          {t('git.file.back')}
        </Button>
        <h2 ref={title} tabIndex={-1}>
          {t('git.compare.title', names)}
        </h2>
      </div>
      <div className={styles['body']}>
        {query.isError && (
          <GitError code={errorCode(query.error)} onRetry={() => void query.refetch()} />
        )}
        {query.isPending && <Loading />}
        {compare && (
          <>
            {to !== null && (
              <p className={styles['muted']}>
                {t('git.compare.ahead', { count: compare.ahead, sha: names.to })}{' '}
                {t('git.compare.behind', { count: compare.behind, sha: names.from })}
              </p>
            )}
            {compare.files.length === 0 ? (
              <p>{t('git.compare.same')}</p>
            ) : (
              <FileDiffs
                id={`git.compare.${id}`}
                label={t('git.detail.files', { count: compare.files.length })}
                files={compare.files}
              />
            )}
            {compare.moreFiles && <p className={styles['muted']}>{t('git.detail.moreFiles')}</p>}
          </>
        )}
      </div>
    </section>
  );
}
