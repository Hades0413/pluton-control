/** Qué falta, de quién y por qué, en una frase por motivo. Lo que pide actuar, delante. */
import { useTranslation } from 'react-i18next';
import { joinList } from '../format/list';
import styles from './DataNotice.module.css';
import { ACTIONABLE, type SourceFailure } from './dataState';
import { useAccounts } from './queries';
import { href } from './router';

export function Failures({ failures, urgent }: { failures: SourceFailure[]; urgent: boolean }) {
  const { t } = useTranslation();
  const accounts = useAccounts().data?.accounts ?? [];
  const and = t('data.and');
  const missing = ({ accountIds, resources }: SourceFailure) => {
    const owners = accounts
      .filter((account) => accountIds.includes(account.id))
      .map((account) => account.owner);
    const what = joinList(
      resources.map((each) => t(`data.missingOf.${each}`)),
      and,
    );
    return owners.length === 0
      ? t('data.missing', { what })
      : t('data.missingFrom', { what, owners: joinList(owners, and) });
  };
  const ordered = [...failures].sort(
    (a, b) => Number(ACTIONABLE.includes(b.error)) - Number(ACTIONABLE.includes(a.error)),
  );
  return (
    <div className={styles['failures']} data-urgent={urgent || undefined}>
      {ordered.map((failure) => (
        <p key={failure.error}>
          {missing(failure)} {t(`syncAdvice.${failure.error}`)}{' '}
          {(failure.error === 'unauthorized' || failure.error === 'forbidden') && (
            <a href={href('settings')}>{t('accounts.goToSettings')}</a>
          )}
        </p>
      ))}
    </div>
  );
}
