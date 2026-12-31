/**
 * Un botón que abre una lista de acciones, con su teclado: flechas, Inicio, Fin y Escape. La lista va al final del
 * documento, para que no la corte la zona que se desplaza.
 */
import {
  useEffect,
  useImperativeHandle,
  useLayoutEffect,
  useRef,
  useState,
  type KeyboardEvent,
  type ReactNode,
  type Ref,
  type RefObject,
} from 'react';
import { createPortal } from 'react-dom';
import { GitIcon } from './GitIcon';
import styles from './Menu.module.css';

export interface MenuItem {
  label: string;
  run: () => void;
  disabled?: boolean;
  danger?: boolean;
  /** Empieza un grupo: lleva una línea encima. */
  separate?: boolean;
  /** Una opción que se marca y se desmarca. */
  checked?: boolean;
}

export interface MenuHandle {
  open: () => void;
}

interface ListProps {
  label: string;
  items: readonly MenuItem[];
  /** Debajo de qué (un botón) o en qué punto se abre. */
  at: (width: number) => { top: number; bottom: number; right: number };
  /** `refocus`: hay que devolver el foco a quien la abrió. */
  onClose: (refocus: boolean) => void;
  /** Lo que la abrió: pulsar en él no cuenta como pulsar fuera. */
  opener?: RefObject<HTMLElement | null>;
  note?: string | undefined;
}

function MenuList({ label, items, at, onClose, opener, note }: ListProps) {
  const list = useRef<HTMLDivElement>(null);
  const place = useRef(at);
  const close = useRef(onClose);
  useEffect(() => {
    close.current = onClose;
  });

  useLayoutEffect(() => {
    const menu = list.current;
    if (!menu) {
      return;
    }
    const { offsetWidth: width, offsetHeight: height } = menu;
    const from = place.current(width);
    // Debajo y alineada a la derecha; si no cabe, encima o pegada al borde.
    const below = from.bottom + height <= window.innerHeight;
    menu.style.top = `${Math.max(0, below ? from.bottom : from.top - height)}px`;
    menu.style.left = `${Math.max(0, Math.min(from.right - width, window.innerWidth - width))}px`;
    (menu.querySelector<HTMLElement>('button:enabled') ?? menu).focus();
  }, []);

  useEffect(() => {
    const outside = (event: Event) => {
      const target = event.target as Node;
      if (!list.current?.contains(target) && !opener?.current?.contains(target)) {
        close.current(false);
      }
    };
    const away = () => close.current(false);
    document.addEventListener('pointerdown', outside, true);
    window.addEventListener('resize', away);
    window.addEventListener('blur', away);
    return () => {
      document.removeEventListener('pointerdown', outside, true);
      window.removeEventListener('resize', away);
      window.removeEventListener('blur', away);
    };
  }, [opener]);

  const onKeyDown = (event: KeyboardEvent) => {
    const options = [...(list.current?.querySelectorAll<HTMLElement>('button:enabled') ?? [])];
    const index = options.indexOf(document.activeElement as HTMLElement);
    const next = {
      ArrowDown: (index + 1) % options.length,
      ArrowUp: (index - 1 + options.length) % options.length,
      Home: 0,
      End: options.length - 1,
    }[event.key];
    if (next !== undefined) {
      event.preventDefault();
      options[next]?.focus();
    } else if (event.key === 'Escape' || event.key === 'Tab') {
      event.preventDefault();
      event.stopPropagation();
      onClose(true);
    }
  };

  return createPortal(
    <div
      ref={list}
      className={styles['menu']}
      role="menu"
      aria-label={label}
      tabIndex={-1}
      onKeyDown={onKeyDown}
    >
      {note && <p className={styles['note']}>{note}</p>}
      {items.map((item) => (
        <button
          key={item.label}
          type="button"
          role={item.checked === undefined ? 'menuitem' : 'menuitemcheckbox'}
          aria-checked={item.checked}
          tabIndex={-1}
          className={item.danger ? styles['danger'] : undefined}
          data-separate={item.separate || undefined}
          disabled={item.disabled}
          onClick={() => {
            // Primero el foco al botón: lo que se abra después lo devolverá allí.
            onClose(true);
            item.run();
          }}
        >
          {item.checked !== undefined && (
            <span className={styles['check']} aria-hidden="true">
              {item.checked ? '✓' : ''}
            </span>
          )}
          {item.label}
        </button>
      ))}
    </div>,
    document.body,
  );
}

/** Una lista en un punto de la pantalla (botón derecho, soltar una rama). El foco vuelve a donde estaba. */
export function FloatingMenu({
  label,
  items,
  x,
  y,
  note,
  onClose,
}: {
  label: string;
  items: readonly MenuItem[];
  x: number;
  y: number;
  note?: string | undefined;
  onClose: () => void;
}) {
  const [opener] = useState(() => document.activeElement);
  return (
    <MenuList
      label={label}
      items={items}
      note={note}
      // La lista se alinea por la derecha: en un punto, que empiece en él si cabe.
      at={(width) => ({ top: y, bottom: y, right: x + width })}
      onClose={(refocus) => {
        onClose();
        if (refocus && opener instanceof HTMLElement && opener.isConnected) {
          opener.focus();
        }
      }}
    />
  );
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

  useImperativeHandle(ref, () => ({ open: () => setOpen(true) }), []);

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
      {open && (
        <MenuList
          label={label}
          items={items}
          opener={button}
          at={() => button.current!.getBoundingClientRect()}
          onClose={(refocus) => {
            setOpen(false);
            if (refocus) {
              button.current?.focus();
            }
          }}
        />
      )}
    </>
  );
}
