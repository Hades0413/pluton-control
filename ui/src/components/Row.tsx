import type { ReactNode } from 'react';
import styles from './Row.module.css';

export function Row({ children, aside }: { children: ReactNode; aside?: ReactNode }) {
  return (
    <div className={styles['row']}>
      <div className={styles['main']}>{children}</div>
      {aside !== undefined && <div className={styles['aside']}>{aside}</div>}
    </div>
  );
}
