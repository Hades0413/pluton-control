import { useTranslation } from 'react-i18next';
import type { InboxItem } from '../../bindings/InboxItem';
import { Age } from '../../components/Age';
import { formatDay } from '../calendar/dates';
import styles from './Today.module.css';

/** La fecha de un elemento, diciendo de qué es cuando no es evidente. */
export function ItemDate({ item }: { item: InboxItem }) {
  const { t, i18n } = useTranslation();
  const dated = (label: string, at: number) => (
    <span className={styles['oldest']}>
      {label} <Age at={at} />
    </span>
  );
  switch (item.kind) {
    case 'brokenDefaultBranch':
      // Desde cuándo está rota y cuándo falló por última vez son cosas distintas.
      if (item.brokenSince !== null) {
        return dated(t('today.brokenFor'), item.brokenSince);
      }
      return item.lastFailedAt === null ? null : dated(t('today.lastFailed'), item.lastFailedAt);
    case 'greenPullRequest':
      return item.createdAt === null ? null : dated(t('today.opened'), item.createdAt);
    case 'token':
      return item.issue.kind === 'expiring' ? <Age at={item.issue.expiresAt} /> : null;
    case 'expiration':
      return <span className={styles['oldest']}>{formatDay(item.date, i18n.language)}</span>;
    default:
      return <Age at={item.createdAt} />;
  }
}
