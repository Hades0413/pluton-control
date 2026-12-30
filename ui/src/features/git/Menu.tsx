/**
 * Un botón que abre una lista de acciones, con su teclado: flechas, Inicio, Fin y Escape. La lista va al final del
 * documento, para que no la corte la zona que se desplaza.
 */
import {
  useCallback,
  useEffect,
  useImperativeHandle,
  useLayoutEffect,
  useRef,
  useState,
  type KeyboardEvent,
  type ReactNode,
  type Ref,
} from 'react';
import { createPortal } from 'react-dom';
import { GitIcon } from './GitIcon';
import styles from './Menu.module.css';

export interface MenuItem {
  label: string;
  run: () => void;
  disabled?: boolean;
  danger?: boolean;
}

export interface MenuHandle {
  open: () => void;
}

export function Menu({
  label,
  items,
  disabled = false,
  attached = false,
  children,
  ref,
}: {
  /** Nombre accesible del botón y de la lista. */
  label: string;
  items: readonly MenuItem[];
  disabled?: boolean;
  /** Pegado al botón de al lado, como uno solo. */
  attached?: boolean;
  children?: ReactNode;
  ref?: Ref<MenuHandle>;
}) {
  const [open, setOpen] = useState(false);
  const button = useRef<HTMLButtonElement>(null);
  const list = useRef<HTMLDivElement>(null);

  useImperativeHandle(ref, () => ({ open: () => setOpen(true) }), []);

  const close = useCallback((focus: boolean) => {
    setOpen(false);
    if (focus) {
      button.current?.focus();
    }
  }, []);

  useLayoutEffect(() => {
    const menu = list.current;
    const from = button.current;
    if (!open || !menu || !from) {
      return;
    }
    const at = from.getBoundingClientRect();
    const { offsetWidth: width, offsetHeight: height } = menu;
    // Debajo y alineada a la derecha del botón; si no cabe, encima o pegada al borde.
    const below = at.bottom + height <= window.innerHeight;
    menu.style.top = `${Math.max(0, below ? at.bottom : at.top - height)}px`;
    menu.style.left = `${Math.max(0, Math.min(at.right - width, window.innerWidth - width))}px`;
    menu.querySelector<HTMLElement>('button:enabled')?.focus();
  }, [open]);

  useEffect(() => {
    if (!open) {
      return;
    }
    const outside = (event: Event) => {
      const target = event.target as Node;
      if (!list.current?.contains(target) && !button.current?.contains(target)) {
        setOpen(false);
      }
    };
    const away = () => setOpen(false);
    document.addEventListener('pointerdown', outside, true);
    window.addEventListener('resize', away);
    window.addEventListener('blur', away);
    return () => {
      document.removeEventListener('pointerdown', outside, true);
      window.removeEventListener('resize', away);
      window.removeEventListener('blur', away);
    };
  }, [open]);

  const onKeyDown = (event: KeyboardEvent) => {
    const options = [...(list.current?.querySelectorAll<HTMLElement>('button:enabled') ?? [])];
    const at = options.indexOf(document.activeElement as HTMLElement);
    const next = {
      ArrowDown: (at + 1) % options.length,
      ArrowUp: (at - 1 + options.length) % options.length,
      Home: 0,
      End: options.length - 1,
    }[event.key];
    if (next !== undefined) {
      event.preventDefault();
      options[next]?.focus();
    } else if (event.key === 'Escape' || event.key === 'Tab') {
      event.preventDefault();
      event.stopPropagation();
      close(true);
    }
  };

  return (
    <>
      <button
        ref={button}
        type="button"
        className={`${children ? styles['button'] : styles['dots']} ${attached ? styles['attached'] : ''}`}
        aria-haspopup="menu"
        aria-expanded={open}
        aria-label={label}
        title={label}
        aria-disabled={disabled || undefined}
        onClick={() => !disabled && setOpen(!open)}
      >
        {children ?? <GitIcon name="more" />}
      </button>
      {open &&
        createPortal(
          <div
            ref={list}
            className={styles['menu']}
            role="menu"
            aria-label={label}
            tabIndex={-1}
            onKeyDown={onKeyDown}
          >
            {items.map((item) => (
              <button
                key={item.label}
                type="button"
                role="menuitem"
                tabIndex={-1}
                className={item.danger ? styles['danger'] : undefined}
                disabled={item.disabled}
                onClick={() => {
                  // Primero el foco al botón: lo que se abra después lo devolverá allí.
                  close(true);
                  item.run();
                }}
              >
                {item.label}
              </button>
            ))}
          </div>,
          document.body,
        )}
    </>
  );
}
