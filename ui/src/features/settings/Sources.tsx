import { useTranslation } from 'react-i18next';
import { currentFailures } from '../../app/dataState';
import type { Account } from '../../bindings/Account';
import type { DataStatus } from '../../bindings/DataStatus';
import { Age } from '../../components/Age';
import { Badge } from '../../components/Badge';
import styles from './Settings.module.css';

/** El estado de cada fuente de cada cuenta: cuándo respondió bien y, si falla, qué hacer. */
export function Sources({ data, accounts }: { data: DataStatus; accounts: readonly Account[] }) {
  const { t } = useTranslation();
  if (data.sources.length === 0) {
    return <p className={styles['muted']}>{t('sync.noSources')}</p>;
  }
  const ids = [...new Set(data.sources.map((source) => source.accountId))];
  return (
    <div className={styles['sources']}>
      {ids.map((id) => {
        const owner = accounts.find((account) => account.id === id)?.owner ?? id;
        const sources = data.sources.filter((source) => source.accountId === id);
        const failures = currentFailures(sources);
        return (
          <div key={id} className={styles['source']}>
            <table className={styles['table']}>
              <caption>{t('sync.of', { owner })}</caption>
              <thead>
                <tr>
                  <th scope="col">{t('sync.source')}</th>
                  <th scope="col">{t('sync.lastOk')}</th>
                  <th scope="col">{t('sync.state')}</th>
                </tr>
              </thead>
              <tbody>
                {sources.map((source) => {
                  const failure = failures.find((each) => each.resources.includes(source.resource));
                  return (
                    <tr key={source.resource}>
                      <th scope="row">{t(`data.resource.${source.resource}`)}</th>
                      <td>
                        <Age at={source.lastOk} />
                      </td>
                      <td>
                        {failure ? (
                          <Badge tone="danger">{t(`syncError.${failure.error}`)}</Badge>
                        ) : source.lastOk === null ? (
                          <Badge tone="neutral">{t('availability.notSynced')}</Badge>
                        ) : (
                          <Badge tone="ok">{t('sync.fine')}</Badge>
                        )}
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
            {failures.map(({ error }) => (
              <p key={error}>
                {t(`syncError.${error}`)}: {t(`syncAdvice.${error}`)}
              </p>
            ))}
          </div>
        );
      })}
    </div>
  );
}
