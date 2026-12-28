import { useState, type ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import { Button } from './Button';
import styles from './List.module.css';

/** Filas de sobra para una pantalla; el resto se pide. */
export const PAGE_SIZE = 100;

/** Lista densa y paginada: no dibuja de golpe cientos de filas. */
export function List<T>({
  label,
  items,
  itemKey,
  children,
}: {
  label: string;
  items: readonly T[];
  itemKey: (item: T) => string;
  children: (item: T) => ReactNode;
}) {
  const { t } = useTranslation();
  const [shown, setShown] = useState(PAGE_SIZE);
  return (
    <>
      <ul className={styles['list']} aria-label={label}>
        {items.slice(0, shown).map((item) => (
          <li key={itemKey(item)} className={styles['row']}>
            {children(item)}
          </li>
        ))}
      </ul>
      {items.length > shown && (
        <Button onClick={() => setShown(shown + PAGE_SIZE)}>
          {t('list.more', { count: items.length - shown })}
        </Button>
      )}
    </>
  );
}
