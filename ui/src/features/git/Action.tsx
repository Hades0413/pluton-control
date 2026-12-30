/** Un botón que no pierde el foco al bloquearse mientras git trabaja. */
import type { ComponentProps, ReactNode } from 'react';
import { Button } from '../../components/Button';

export function ActionButton({
  blocked = false,
  busy = false,
  onClick,
  children,
  ...props
}: Omit<ComponentProps<typeof Button>, 'onClick' | 'disabled'> & {
  blocked?: boolean;
  busy?: boolean;
  onClick: () => void;
  children: ReactNode;
}) {
  return (
    <Button
      {...props}
      aria-disabled={blocked || busy || undefined}
      aria-busy={busy || undefined}
      onClick={() => {
        if (!blocked && !busy) {
          onClick();
        }
      }}
    >
      {children}
    </Button>
  );
}
