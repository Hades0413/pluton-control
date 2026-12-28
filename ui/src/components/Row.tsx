import type { ReactNode } from 'react';
import styles from './Row.module.css';

export function Row({
  children,
  aside,
  clickable = false,
  selected = false,
}: {
  children: ReactNode;
  aside?: ReactNode;
  /** La fila abre un detalle: dentro va un `RowButton`. */
  clickable?: boolean;
  selected?: boolean;
}) {
  return (
    <div
      className={styles['row']}
      data-clickable={clickable ? '' : undefined}
      data-selected={selected ? '' : undefined}
    >
      <div className={styles['main']}>{children}</div>
      {aside !== undefined && <div className={styles['aside']}>{aside}</div>}
    </div>
  );
}
