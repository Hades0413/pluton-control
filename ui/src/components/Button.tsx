import type { ComponentProps } from 'react';
import styles from './Button.module.css';

type Variant = 'primary' | 'secondary' | 'danger';

export function Button({
  variant = 'secondary',
  type = 'button',
  ...props
}: Omit<ComponentProps<'button'>, 'className'> & { variant?: Variant }) {
  return <button {...props} type={type} className={`${styles['button']} ${styles[variant]}`} />;
}
