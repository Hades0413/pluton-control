/** Los fallos vigentes, con de quién son y qué hacer. */
import { useTranslation } from 'react-i18next';
import { Badge } from '../components/Badge';
import styles from './DataNotice.module.css';
import type { SourceFailure } from './dataState';
import { useAccounts } from './queries';

export function Failures({ failures }: { failures: SourceFailure[] }) {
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
