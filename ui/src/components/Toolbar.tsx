import type { ReactNode } from 'react';
import styles from './Toolbar.module.css';

/** La barra de filtros de todas las listas: buscador que crece, controles al lado y, al final, el recuento. */
export function Toolbar({ children, end }: { children: ReactNode; end?: ReactNode }) {
  return (
    <div className={styles['toolbar']} role="search">
      {children}
      {end && <div className={styles['end']}>{end}</div>}
    </div>
  );
}
