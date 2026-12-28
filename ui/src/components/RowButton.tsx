import type { ReactNode } from 'react';
import styles from './RowButton.module.css';

/**
 * El control de una fila: su área cubre la fila entera (el antecesor con `data-clickable`), así que solo hay una parada
 * de teclado y el nombre accesible es lo que la fila dice de sí misma.
 */
export function RowButton({
  rowKey,
  selected,
  onOpen,
  children,
}: {
  rowKey: string;
  selected: boolean;
  onOpen: () => void;
  children: ReactNode;
}) {
  return (
    <button
      type="button"
      className={styles['open']}
      data-row={rowKey}
      aria-current={selected ? 'true' : undefined}
      onClick={onOpen}
    >
      {children}
    </button>
  );
}
