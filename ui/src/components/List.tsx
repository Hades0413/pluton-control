import { useRef, type ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import { useSessionState } from '../app/session';
import { Button } from './Button';
import styles from './List.module.css';

/** Filas de sobra para una pantalla; el resto se pide. */
export const PAGE_SIZE = 50;

/** Lista densa y paginada: no dibuja de golpe cientos de filas. */
export function List<T>({
  id,
  label,
  items,
  itemKey,
  pageSize = PAGE_SIZE,
  bare = false,
  children,
}: {
  /** Con qué se recuerda cuánto se ha desplegado. */
  id: string;
  label: string;
  items: readonly T[];
  itemKey: (item: T) => string;
  pageSize?: number;
  /** Sin marco: va dentro de otra cosa. */
  bare?: boolean;
  children: (item: T) => ReactNode;
}) {
  const { t } = useTranslation();
  const [shown, setShown] = useSessionState(`list.${id}`, pageSize);
  const list = useRef<HTMLUListElement>(null);
  return (
    <>
      <ul ref={list} className={styles[bare ? 'bare' : 'list']} aria-label={label}>
        {items.slice(0, shown).map((item) => (
          <li key={itemKey(item)} className={styles['row']} tabIndex={-1}>
            {children(item)}
          </li>
        ))}
      </ul>
      {items.length > shown && (
        <Button
          onClick={() => {
            // El botón puede desaparecer: el foco pasa a la primera fila nueva.
            const next = shown + pageSize;
            setShown(next);
            requestAnimationFrame(() =>
              list.current?.querySelectorAll<HTMLElement>(':scope > li')[shown]?.focus(),
            );
          }}
        >
          {t('list.more', { count: Math.min(pageSize, items.length - shown) })}
          {` (${t('list.hidden', { count: items.length - shown })})`}
        </Button>
      )}
    </>
  );
}
