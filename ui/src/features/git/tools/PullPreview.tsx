/** «Pedir fusión»: qué llevaría la petición y si chocaría, antes de abrirla en GitHub. Mirarlo no toca nada. */
import { useQuery } from '@tanstack/react-query';
import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { href } from '../../../app/router';
import { useSession } from '../../../app/session';
import { Button } from '../../../components/Button';
import { Dialog, DialogActions } from '../../../components/Dialog';
import { Select } from '../../../components/Select';
import { Loading } from '../../../components/States';
import { errorCode, useTransport } from '../../../transport/transport';
import { ChangesViewer, type ViewerChanges } from '../../diff/viewer';
import { pullKey } from '../../pulls/pulls';
import { ActionButton } from '../Action';
import { useGit } from '../context';
import { GitError } from '../Problem';
import styles from './PullPreview.module.css';

const MAIN = ['main', 'master', 'develop'];
const SHOWN = 20;
const goTo = (hash: string) => {
  window.location.hash = hash;
};

export function PullPreview({ onClose }: { onClose: () => void }) {
  const { t } = useTranslation();
  const transport = useTransport();
  const session = useSession();
  const { state, running, act } = useGit();
  const { repo, branches, remoteBranches, head } = state;
  const current = repo.branch ?? '';
  const others = [...remoteBranches, ...branches]
    .map((branch) => branch.name)
    .filter((name) => name !== current && name !== state.upstream && !name.endsWith('/HEAD'));
  // La principal, por defecto, y la del remoto antes que la de aquí. Desde la propia principal no se adivina.
  const onMain = MAIN.includes(current);
  const [base, setBase] = useState(() =>
    onMain
      ? ''
      : (MAIN.flatMap((name) => [`origin/${name}`, name]).find((name) => others.includes(name)) ??
        ''),
  );
  const [viewing, setViewing] = useState(false);
  const preview = useQuery({
    queryKey: ['git', 'pullPreview', repo.id, base, head],
    queryFn: () => transport.pullPreview(repo.id, base),
    enabled: base !== '',
    staleTime: 0,
    gcTime: 0,
  });
  const data = preview.data;
  const files = useQuery({
    queryKey: ['git', 'compare', repo.id, data?.start, data?.head],
    queryFn: () => transport.compareCommits(repo.id, data!.start, data!.head),
    enabled: data !== undefined && data.commits.length > 0,
    gcTime: 60_000,
    staleTime: 60_000,
  });
  // Lo que la aplicación ya sabe de GitHub: es local, no sale a la red.
  const pulls = useQuery({ queryKey: ['core', 'pulls'], queryFn: () => transport.pulls() });
  const existing = pulls.data?.items.find(
    (item) =>
      item.branch === current &&
      `${item.repo.owner}/${item.repo.name}`.toLowerCase() === repo.github?.toLowerCase(),
  );
  const short = base.replace(/^origin\//, '');
  const changes: ViewerChanges | null =
    files.data && data
      ? {
          title: t('git.request.changes', { branch: current, base: short }),
          body: '',
          author: null,
          date: null,
          sha: null,
          parents: [],
          files: files.data.files,
          additions: files.data.files.reduce((sum, file) => sum + file.additions, 0),
          deletions: files.data.files.reduce((sum, file) => sum + file.deletions, 0),
          verified: null,
          url: null,
          moreFiles: files.data.moreFiles,
        }
      : null;
  const published = data !== undefined && data.url !== null;

  return (
    <Dialog title={t('git.request.title', { branch: current })} wide onClose={onClose}>
      <p className={styles['muted']}>{t('git.request.about')}</p>
      {others.length === 0 ? (
        <p role="status">{t('git.request.noBase')}</p>
      ) : (
        <>
          {onMain && <p role="status">{t('git.request.onMain', { branch: current })}</p>}
          <Select
            label={t('git.request.base')}
            value={base}
            options={[
              ...(base === '' ? [['', t('git.request.choose')] as const] : []),
              ...others.map((name) => [name, name] as const),
            ]}
            onChange={setBase}
          />
        </>
      )}
      {preview.isError && (
        <GitError code={errorCode(preview.error)} onRetry={() => void preview.refetch()} />
      )}
      {preview.isLoading && <Loading />}
      {data && (
        <>
          {data.merge.known && (
            <div className={styles['merge']} role="status">
              {data.merge.conflicts.length === 0 ? (
                <p>{t('git.request.noClash', { base: short })}</p>
              ) : (
                <>
                  <p className={styles['warn']}>
                    {t('git.preview.clash', { count: data.merge.conflicts.length })}
                  </p>
                  <ul>
                    {data.merge.conflicts.map((path) => (
                      <li key={path}>
                        <code>{path}</code>
                      </li>
                    ))}
                  </ul>
                </>
              )}
              {data.merge.incoming > 0 && (
                <p>{t('git.request.behind', { count: data.merge.incoming, base: short })}</p>
              )}
            </div>
          )}
          <h3 className={styles['heading']}>
            {t('git.request.commits', { count: data.commits.length })}
          </h3>
          {data.commits.length === 0 ? (
            <p className={styles['muted']}>{t('git.request.nothing', { base: short })}</p>
          ) : (
            <ul className={styles['commits']}>
              {data.commits.slice(0, SHOWN).map((commit) => (
                <li key={commit.sha}>
                  <code>{commit.sha.slice(0, 7)}</code>
                  <span>{commit.title}</span>
                </li>
              ))}
            </ul>
          )}
          {(data.moreCommits || data.commits.length > SHOWN) && (
            <p className={styles['muted']}>{t('git.request.more')}</p>
          )}
          {changes && (
            <div>
              <Button onClick={() => setViewing(true)}>
                {t('git.request.files', { count: changes.files.length })}
              </Button>
            </div>
          )}
          {files.isError && <GitError code={errorCode(files.error)} />}
        </>
      )}
      {existing ? (
        <p className={styles['existing']}>
          {t('git.request.existing', { number: existing.number, title: existing.title })}
        </p>
      ) : (
        data && (
          <p className={styles['muted']}>
            {t(published ? 'git.request.confirm' : 'git.request.publishFirst')}
          </p>
        )
      )}
      <DialogActions>
        <Button onClick={onClose}>{t('git.close')}</Button>
        {data && data.merge.incoming > 0 && (
          <ActionButton
            blocked={running !== null || state.operation !== null}
            onClick={() => {
              onClose();
              void act({ kind: 'merge', branch: base });
            }}
          >
            {t('git.request.update', { base: short })}
          </ActionButton>
        )}
        {existing ? (
          <Button
            variant="primary"
            onClick={() => {
              onClose();
              session.set('detail.pulls', pullKey(existing));
              goTo(href('pulls'));
            }}
          >
            {t('git.request.see', { number: existing.number })}
          </Button>
        ) : (
          data &&
          (published ? (
            <Button
              variant="primary"
              onClick={() => void transport.openLink(data.url!).catch(() => undefined)}
            >
              {t('git.request.open')}
            </Button>
          ) : (
            <ActionButton
              variant="primary"
              blocked={running !== null}
              busy={running === 'push'}
              onClick={() =>
                void act({ kind: 'push', replace: false, anyKey: false, allowSecrets: false }).then(
                  // El motivo sale en la pantalla, que el diálogo taparía.
                  (sent) => (sent ? void preview.refetch() : onClose()),
                )
              }
            >
              {t('git.clean.publishGo')}
            </ActionButton>
          ))
        )}
      </DialogActions>
      {viewing && changes && <ChangesViewer data={changes} onClose={() => setViewing(false)} />}
    </Dialog>
  );
}
