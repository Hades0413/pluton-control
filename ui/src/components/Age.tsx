import { useTranslation } from 'react-i18next';
import { dateTime, relativeTime } from '../format/format';
import { useNow } from '../format/now';
import styles from './Age.module.css';

/** Antigüedad de un dato; la fecha exacta queda como ayuda. */
export function Age({ at }: { at: number | null }) {
  const { t, i18n } = useTranslation();
  const now = useNow();
  if (at === null) {
    return <span className={styles['age']}>{t('data.never')}</span>;
  }
  return (
    <time
      className={styles['age']}
      dateTime={new Date(at * 1000).toISOString()}
      title={dateTime(at, i18n.language)}
    >
      {relativeTime(at, now, i18n.language)}
    </time>
  );
}
