import type { ReactNode } from 'react';
import styles from './Badge.module.css';
import { Icon, type Tone } from './Icon';

export type { Tone };

/** Estado con icono y texto. */
export function Badge({ tone, children }: { tone: Tone; children: ReactNode }) {
  return (
    <span className={`${styles['badge']} ${styles[tone]}`} data-tone={tone}>
      <Icon tone={tone} />
      {children}
    </span>
  );
}
