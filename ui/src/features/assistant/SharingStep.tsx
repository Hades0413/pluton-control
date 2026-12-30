/** Qué repositorios puede nombrar y describir una pregunta. Lo privado y lo de trabajo o cliente, apagado. */
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { RepoSharing } from '../../bindings/RepoSharing';
import { Button } from '../../components/Button';
import { Checkbox } from '../../components/Checkbox';
import { Dialog, DialogActions } from '../../components/Dialog';
import { Field } from '../../components/Field';
import { List } from '../../components/List';
import { QueryView } from '../../components/QueryView';
import { ErrorState } from '../../components/States';
import { errorCode, useTransport, type TransportErrorCode } from '../../transport/transport';
import styles from './Assistant.module.css';

const SHARING = ['ai', 'sharing'];
const fullName = (repo: RepoSharing) => `${repo.owner}/${repo.name}`;

export function SharingStep({ host }: { host: string | null }) {
  const { t } = useTranslation();
  const transport = useTransport();
  const client = useQueryClient();
  const query = useQuery({ queryKey: SHARING, queryFn: () => transport.aiSharing(), staleTime: 0 });
  const [asking, setAsking] = useState<RepoSharing | null>(null);
  const [failure, setFailure] = useState<TransportErrorCode | null>(null);
  const [filter, setFilter] = useState('');

  const include = (repo: RepoSharing, included: boolean) => {
    setFailure(null);
    transport
      .setAiIncluded(repo.repoId, included)
      .catch((error: unknown) => setFailure(errorCode(error)))
      .then(() => client.invalidateQueries({ queryKey: SHARING }))
      .catch(() => undefined);
  };

  return (
    <>
      <p>{t('assistant.sharing.help')}</p>
      <QueryView query={query}>
        {(repos) => {
          const open = repos.filter((repo) => !repo.sensitive).length;
          const closed = repos.filter((repo) => repo.sensitive);
          const wanted = filter.trim().toLowerCase();
          const shown = closed.filter((repo) => fullName(repo).toLowerCase().includes(wanted));
          return (
            <>
              <p>{t('assistant.sharing.public', { count: open })}</p>
              <p role="status">
                {t('assistant.sharing.private', {
                  count: closed.length,
                  included: closed.filter((repo) => repo.included).length,
                })}
              </p>
              {closed.length > 8 && (
                <Field
                  label={t('assistant.sharing.filter')}
                  type="search"
                  value={filter}
                  onChange={(event) => setFilter(event.target.value)}
                  autoComplete="off"
                />
              )}
              {shown.length > 0 && (
                <List
                  id="ai-sharing"
                  label={t('assistant.sharing.list')}
                  items={shown}
                  itemKey={(repo) => repo.repoId}
                >
                  {(repo) => (
                    <div className={styles['shared']}>
                      <Checkbox
                        label={fullName(repo)}
                        checked={repo.included}
                        onChange={(checked) => (checked ? setAsking(repo) : include(repo, false))}
                      />
                      <span className={styles['muted']}>
                        {repo.visibility === 'public'
                          ? t('assistant.sharing.labelled')
                          : t(`visibility.${repo.visibility}`)}
                      </span>
                    </div>
                  )}
                </List>
              )}
            </>
          );
        }}
      </QueryView>
      {failure && <ErrorState code={failure} />}
      {asking && (
        <Dialog
          title={t('assistant.sharing.confirmTitle', { repo: fullName(asking) })}
          onClose={() => setAsking(null)}
        >
          <p className={styles['warning']}>
            {t('assistant.sharing.confirm', { host: host ?? t('assistant.sharing.provider') })}
          </p>
          <DialogActions>
            <Button onClick={() => setAsking(null)} data-autofocus>
              {t('assistant.sharing.keep')}
            </Button>
            <Button
              variant="primary"
              onClick={() => {
                include(asking, true);
                setAsking(null);
              }}
            >
              {t('assistant.sharing.include')}
            </Button>
          </DialogActions>
        </Dialog>
      )}
    </>
  );
}
