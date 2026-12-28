import { useRef, type ReactNode } from 'react';
import { flushSync } from 'react-dom';
import { Pager } from './Pager';
import { PAGE_SIZES, usePage } from './pages';
import styles from './List.module.css';

/** Lista densa y paginada: no dibuja de golpe cientos de filas. */
export function List<T>({
  id,
  label,
  items,
  itemKey,
  bare = false,
  children,
}: {
  /** Con qué se recuerda la página. */
  id: string;
  label: string;
  items: readonly T[];
  itemKey: (item: T) => string;
  /** Sin marco: va dentro de otra cosa. */
  bare?: boolean;
  children: (item: T) => ReactNode;
}) {
  const { page, size, setPage, setSize } = usePage(id, items.length);
  const list = useRef<HTMLUListElement>(null);
  const first = page * size;
  return (
    <>
      <ul ref={list} className={styles[bare ? 'bare' : 'list']} aria-label={label}>
        {items.slice(first, first + size).map((item) => (
          <li key={itemKey(item)} className={styles['row']} tabIndex={-1}>
            {children(item)}
          </li>
        ))}
      </ul>
      {items.length > PAGE_SIZES[0] && (
        <Pager
          label={label}
          total={items.length}
          page={page}
          size={size}
          onSize={setSize}
          onPage={(next) => {
            flushSync(() => setPage(next));
            // La página nueva se ve desde su principio y el foco va a su primera fila.
            const row = list.current?.querySelector<HTMLElement>(':scope > li');
            row?.scrollIntoView?.({ block: 'start' });
            (row?.querySelector<HTMLElement>('button') ?? row)?.focus({ preventScroll: true });
          }}
        />
      )}
    </>
  );
}
