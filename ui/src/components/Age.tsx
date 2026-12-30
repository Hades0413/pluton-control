import { useTranslation } from 'react-i18next';
import { dateTime, relativeTime, shortDate } from '../format/format';
import { useNowText } from '../format/now';
import styles from './Age.module.css';

/**
 * Cuándo fue (o será) algo. `dated`: lo relativo y, desde un día, también la fecha; `full`: fecha y hora, para los
 * detalles; `relative`: solo lo relativo. La fecha exacta queda siempre como ayuda.
 */
export function Age({
  at,
  variant = 'dated',
}: {
  at: number | null;
  variant?: 'dated' | 'full' | 'relative';
}) {
  const { t, i18n } = useTranslation();
  const locale = i18n.language;
  // Las dos mitades en un solo texto: así solo se redibuja cuando cambia.
  const [date, ago] = useNowText((now) => {
    if (at === null) {
      return '';
    }
    const relative = relativeTime(at, now, locale);
    if (variant === 'full') {
      return `${dateTime(at, locale)}\n(${relative})`;
    }
    // Desde un día de distancia, lo relativo ya no basta: hace falta la fecha.
    const dated = variant === 'dated' && Math.abs(at * 1000 - now) >= 864e5;
    return `${dated ? shortDate(at, now, locale) : ''}\n${relative}`;
  }).split('\n');
  if (at === null) {
    return <span className={styles['age']}>{t('data.never')}</span>;
  }
  return (
    <time
      className={styles['age']}
      dateTime={new Date(at * 1000).toISOString()}
      title={dateTime(at, locale)}
    >
      {/* Cada mitad entera: si no caben, se parte entre las dos. */}
      {date && <span>{date}</span>}
      {date && (variant === 'full' ? ' ' : ', ')}
      <span>{ago}</span>
    </time>
  );
}
