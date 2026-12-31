import { useId, useLayoutEffect, useRef, type ReactNode } from 'react';
import styles from './Dialog.module.css';

/** Diálogo modal nativo: atrapa el foco, se cierra con Escape y devuelve el foco a quien lo abrió. */
export function Dialog({
  title,
  onClose,
  busy = false,
  wide = false,
  full = false,
  actions,
  children,
  'data-palette': palette = false,
}: {
  title: string;
  onClose: () => void;
  /** Algo se está enviando: no se cierra a medias, ni con Escape. */
  busy?: boolean;
  /** Para leer texto largo. */
  wide?: boolean;
  /** Casi toda la ventana, con la cabecera fija; lo de dentro reparte el alto. */
  full?: boolean;
  /** Con `full`: lo que va a la derecha del título. */
  actions?: ReactNode;
  /** Ctrl+K la cierra; los demás diálogos no dejan abrirla encima. */
  'data-palette'?: boolean;
  children: ReactNode;
}) {
  const ref = useRef<HTMLDialogElement>(null);
  const titleId = useId();

  useLayoutEffect(() => {
    const dialog = ref.current;
    const opener = document.activeElement;
    dialog?.showModal();
    dialog?.querySelector<HTMLElement>('[data-autofocus]')?.focus();
    return () => {
      dialog?.close();
      // Si quien lo abrió ya no está (la guía de primer uso, una cuenta borrada), el foco no se pierde.
      if (opener instanceof HTMLElement && opener.isConnected) {
        opener.focus();
      } else {
        document.querySelector('h1')?.focus();
      }
    };
  }, []);

  return (
    <dialog
      ref={ref}
      className={`${styles['dialog']} ${wide ? styles['wide'] : ''} ${full ? styles['full'] : ''}`}
      aria-labelledby={titleId}
      data-palette={palette ? '' : undefined}
      // Un `close` atrasado de un diálogo que se ha vuelto a abrir no cuenta.
      onCancel={(event) => {
        if (busy) {
          event.preventDefault();
        }
      }}
      onClose={(event) => {
        const dialog = event.currentTarget;
        if (dialog.open) {
          return;
        }
        // Algunos motores cierran con un segundo Escape aunque se les diga que no.
        if (busy) {
          dialog.showModal();
        } else {
          onClose();
        }
      }}
    >
      <div className={styles['content']}>
        {full ? (
          <div className={styles['head']}>
            <h2 id={titleId} tabIndex={-1} data-autofocus="">
              {title}
            </h2>
            {actions}
          </div>
        ) : (
          <h2 id={titleId}>{title}</h2>
        )}
        {children}
      </div>
    </dialog>
  );
}

export function DialogActions({ children }: { children: ReactNode }) {
  return <div className={styles['actions']}>{children}</div>;
}
