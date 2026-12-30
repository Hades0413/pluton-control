import { useId } from 'react';
import { useTranslation } from 'react-i18next';
import { Button } from './Button';
import field from './Field.module.css';
import { Glyph } from './Icon';
import { PAGE_SIZES } from './pages';
import styles from './Pager.module.css';

export function Pager({
  label,
  total,
  page,
  size,
  onPage,
  onSize,
}: {
  label: string;
  total: number;
  page: number;
  size: number;
  onPage: (page: number) => void;
  onSize: (size: number) => void;
}) {
  const { t, i18n } = useTranslation();
  const id = useId();
  const number = new Intl.NumberFormat(i18n.language);
  const from = page * size + 1;
  const to = Math.min(total, from + size - 1);
  return (
    <div className={styles['pager']} role="group" aria-label={t('pager.of', { list: label })}>
      <Button disabled={page === 0} onClick={() => onPage(page - 1)}>
        {t('pager.previous')}
      </Button>
      <span className={styles['range']}>
        {t('pager.range', {
          from: number.format(from),
          to: number.format(to),
          total: number.format(total),
        })}
      </span>
      <Button disabled={to >= total} onClick={() => onPage(page + 1)}>
        {t('pager.next')}
      </Button>
      <span className={styles['size']}>
        <label htmlFor={id}>{t('pager.size')}</label>
        <span className={field['select']}>
          <select
            id={id}
            className={field['input']}
            value={size}
            onChange={(event) => onSize(Number(event.target.value))}
          >
            {PAGE_SIZES.map((each) => (
              <option key={each} value={each}>
                {each}
              </option>
            ))}
          </select>
          <Glyph name="chevron" />
        </span>
      </span>
    </div>
  );
}
