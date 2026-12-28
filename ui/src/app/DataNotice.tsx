/** Antigüedad de la vista y, si no se puede confiar en ella, por qué y qué hacer. */
import { useTranslation } from 'react-i18next';
import type { DataStatus } from '../bindings/DataStatus';
import type { SyncError } from '../bindings/SyncError';
import { Age } from '../components/Age';
import { Badge } from '../components/Badge';
import { useNow } from '../format/now';
import styles from './DataNotice.module.css';
import { useAccounts } from './queries';

/** La cadencia más lenta y un margen, como `STALE_SECS` del núcleo. */
export const STALE_SECS = 65 * 60;

export interface SourceFailure {
  error: SyncError;
  accountIds: string[];
  resources: DataStatus['sources'][number]['resource'][];
}

/** Los fallos vigentes, uno por motivo: cien fuentes sin red son un solo aviso. */
export function currentFailures(sources: DataStatus['sources']): SourceFailure[] {
  const found = new Map<SyncError, SourceFailure>();
  for (const { accountId, resource, lastOk, lastError } of sources) {
    if (!lastError || (lastOk !== null && lastError.at < lastOk)) {
      continue;
    }
    const failure = found.get(lastError.error) ?? {
      error: lastError.error,
      accountIds: [],
      resources: [],
    };
    if (!failure.accountIds.includes(accountId)) {
      failure.accountIds.push(accountId);
    }
    if (!failure.resources.includes(resource)) {
      failure.resources.push(resource);
    }
    found.set(lastError.error, failure);
  }
  return [...found.values()];
}

function Failures({ failures }: { failures: SourceFailure[] }) {
  const { t } = useTranslation();
  const accounts = useAccounts().data?.accounts ?? [];
  return (
    <ul className={styles['failures']}>
      {failures.map(({ error, accountIds, resources }) => {
        const owners = accounts
          .filter((account) => accountIds.includes(account.id))
          .map((account) => account.owner);
        return (
          <li key={error} className={styles['failure']}>
            <Badge tone="danger">{t(`syncError.${error}`)}</Badge>
            <span>
              {[owners.join(', '), resources.map((each) => t(`data.resource.${each}`)).join(', ')]
                .filter(Boolean)
                .join(': ')}
              {'. '}
              {t(`syncAdvice.${error}`)}
            </span>
          </li>
        );
      })}
    </ul>
  );
}

export function DataNotice({ data }: { data: DataStatus }) {
  const { t } = useTranslation();
  const now = useNow();
  if (data.sources.length === 0) {
    return null;
  }
  const stale = data.updatedAt !== null && now / 1000 - data.updatedAt > STALE_SECS;
  const failures = currentFailures(data.sources);
  return (
    <div className={styles['notice']}>
      <p className={styles['line']}>
        <span>
          {t('data.updated')} <Age at={data.updatedAt} />
        </span>
        {stale && <Badge tone="warning">{t('data.stale')}</Badge>}
        {!data.complete && <Badge tone="warning">{t('data.incomplete')}</Badge>}
        {data.pendingRepos > 0 && <span>{t('data.pending', { count: data.pendingRepos })}</span>}
      </p>
      {failures.length > 0 && <Failures failures={failures} />}
    </div>
  );
}
