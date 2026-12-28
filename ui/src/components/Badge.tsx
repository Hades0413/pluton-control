import type { ReactNode } from 'react';
import styles from './Badge.module.css';

export type Tone = 'ok' | 'warning' | 'danger' | 'running' | 'neutral';

/** Una forma distinta por tono: el estado no depende del color. */
const SHAPES: Record<Tone, string> = {
  ok: 'M3 8.5l3.2 3.2L13 4.8',
  warning: 'M8 2.5l6 11H2zM8 6.5v3M8 11.4v.2',
  danger: 'M4 4l8 8M12 4l-8 8',
  running: 'M8 2.5a5.5 5.5 0 1 1-5.5 5.5M8 5v3.2l2.2 1.3',
  neutral: 'M3.5 8h9',
};

/** Estado con icono y texto. */
export function Badge({ tone, children }: { tone: Tone; children: ReactNode }) {
  return (
    <span className={`${styles['badge']} ${styles[tone]}`} data-tone={tone}>
      <svg className={styles['icon']} viewBox="0 0 16 16" aria-hidden="true" focusable="false">
        <path d={SHAPES[tone]} />
      </svg>
      {children}
    </span>
  );
}
