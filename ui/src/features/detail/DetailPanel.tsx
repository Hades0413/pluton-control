import { useEffect, useEffectEvent, useId, useLayoutEffect, useRef, type ReactNode } from 'react';
import { createPortal } from 'react-dom';
import { useTranslation } from 'react-i18next';
import { Button } from '../../components/Button';
import { OpenLink } from '../../components/OpenLink';
import { useDetailSlot } from './slot';
import type { Selection } from './selection';
import styles from './Detail.module.css';

/** El marco del detalle: título, paso entre elementos, cierre y «Ver en GitHub» como acción secundaria. */
export function DetailPanel({
  selection,
  title,
  context,
  link,
  children,
}: {
  selection: Selection;
  title: string;
  /** De qué repositorio es y qué clase de aviso. */
  context?: ReactNode;
  link?: { url: string; subject: string } | null;
  children: ReactNode;
}) {
  const { t } = useTranslation();
  const slot = useDetailSlot();
  const panel = useRef<HTMLElement>(null);
  const titleId = useId();
  const { selected, index, total, takeFocus, step, close } = selection;

  // El armazón lo usa para colocar el panel; una marca es más barata que `:has()` sobre toda la página.
  // Va antes del foco: hasta que no está puesta, en estrecho el panel sigue oculto y no puede tomarlo.
  useLayoutEffect(() => {
    const frame = slot?.parentElement;
    frame?.setAttribute('data-detail', '');
    return () => frame?.removeAttribute('data-detail');
  }, [slot]);

  useLayoutEffect(() => {
    const node = panel.current;
    if (!node) {
      return;
    }
    node.scrollTop = 0;
    if (takeFocus()) {
      node.focus();
    }
    // Solo al cambiar de elemento o al aparecer el hueco.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [selected, slot]);

  // Escape y las flechas también valen con el foco en la lista.
  const onKey = useEffectEvent((event: KeyboardEvent) => {
    const target = event.target instanceof Element ? event.target : null;
    if (event.defaultPrevented || event.altKey || event.ctrlKey || event.metaKey) {
      return;
    }
    if (event.key === 'Escape') {
      if (!target?.closest('dialog, input, select, textarea')) {
        close();
      }
      return;
    }
    // Más adentro (un registro, un botón) las flechas siguen desplazando.
    const moves = target === panel.current || target?.matches('[data-row]');
    if (moves && (event.key === 'ArrowDown' || event.key === 'ArrowUp')) {
      event.preventDefault();
      step(event.key === 'ArrowDown' ? 1 : -1);
    }
  });
  useEffect(() => {
    const listener = (event: KeyboardEvent) => onKey(event);
    document.addEventListener('keydown', listener);
    return () => document.removeEventListener('keydown', listener);
  }, []);

  if (!slot) {
    return null;
  }
  const position = index < 0 ? null : t('detail.position', { at: index + 1, total });
  return createPortal(
    <aside
      ref={panel}
      className={styles['panel']}
      tabIndex={-1}
      aria-labelledby={titleId}
      data-panel=""
    >
      <div className={styles['bar']}>
        <Button disabled={index <= 0} aria-label={t('detail.previous')} onClick={() => step(-1)}>
          <span aria-hidden="true">↑</span>
        </Button>
        <Button
          disabled={index < 0 || index >= total - 1}
          aria-label={t('detail.next')}
          onClick={() => step(1)}
        >
          <span aria-hidden="true">↓</span>
        </Button>
        <span className={styles['position']}>{position}</span>
        <span className={styles['close']}>
          <Button onClick={close}>{t('detail.close')}</Button>
        </span>
      </div>
      {/* Al pasar de elemento el foco no se mueve: esto lo cuenta. */}
      <p className="visually-hidden" role="status">
        {position && `${position}. ${title}`}
      </p>
      <header className={styles['head']}>
        <h2 id={titleId}>{title}</h2>
        {context && <div className={styles['context']}>{context}</div>}
      </header>
      <div className={styles['body']}>{children}</div>
      {link && (
        <div className={styles['link']}>
          <OpenLink key={link.url} url={link.url} subject={link.subject} />
        </div>
      )}
    </aside>,
    slot,
  );
}

/** El hueco vacío, en ventanas muy anchas: para qué sirve y con qué teclas. */
export function DetailHint({ children }: { children: ReactNode }) {
  const { t } = useTranslation();
  const slot = useDetailSlot();
  return slot
    ? createPortal(
        <aside className={styles['hint']} aria-label={t('detail.label')}>
          <p>{children}</p>
        </aside>,
        slot,
      )
    : null;
}

/** Lo que estaba abierto ya no está: resuelto, borrado o fuera de la vista. */
export function GonePanel({ selection }: { selection: Selection }) {
  const { t } = useTranslation();
  return (
    <DetailPanel selection={selection} title={t('detail.goneTitle')}>
      <p>{t('detail.gone')}</p>
    </DetailPanel>
  );
}
