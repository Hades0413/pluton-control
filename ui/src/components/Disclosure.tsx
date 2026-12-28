import type { ComponentProps, ReactNode } from 'react';
import styles from './Disclosure.module.css';

/** Botón que abre y cierra algo que va debajo, con una punta que dice en qué estado está. */
export function DisclosureButton({
  open,
  children,
  ...props
}: Omit<ComponentProps<'button'>, 'className' | 'type'> & { open: boolean; children: ReactNode }) {
  return (
    <button {...props} type="button" className={styles['toggle']} aria-expanded={open}>
      <svg className={styles['chevron']} viewBox="0 0 16 16" aria-hidden="true" focusable="false">
        <path d="M6 3.5L10.5 8 6 12.5" />
      </svg>
      {children}
    </button>
  );
}
