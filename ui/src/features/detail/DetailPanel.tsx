import { useEffect, useEffectEvent, useId, useLayoutEffect, useRef, type ReactNode } from 'react';
import { createPortal } from 'react-dom';
import { useTranslation } from 'react-i18next';
import { Button } from '../../components/Button';
import { OpenLink } from '../../components/OpenLink';
import { Why } from '../help/Help';
import { useDetailSlot } from './slot';
import { rowElement, type Selection } from './selection';
import styles from './Detail.module.css';

/**
 * Hace `change` sin que se mueva lo que la persona estaba mirando: el botón que pulsó o, si no, la fila de `key` cuando
 * está a la vista.
 */
function keepInPlace(key: string | null, change: () => void) {
  const scroller = document.querySelector('[data-scroll]');
  const inView = (element: Element | null | undefined) => {
    if (!scroller || !element || !scroller.contains(element)) {
      return false;
    }
    const { top, bottom } = element.getBoundingClientRect();
    const view = scroller.getBoundingClientRect();
    return bottom > view.top && top < view.bottom;
  };
  const active = document.activeElement;
  const anchor = inView(active)
    ? active
    : [key === null ? undefined : rowElement(key)].find(inView);
  const top = anchor?.getBoundingClientRect().top;
  change();
  if (scroller && anchor && top !== undefined) {
    scroller.scrollTop += anchor.getBoundingClientRect().top - top;
  }
}

/** El marco del detalle: título, paso entre elementos, cierre y «Ver en GitHub» como acción secundaria. */
export function DetailPanel({
  selection,
  title,
  context,
  link,
  why,
  children,
}: {
  selection: Selection;
  title: string;
  /** De qué repositorio es y qué clase de aviso. */
  context?: ReactNode;
  /** `quiet`: lo que se puede hacer aquí va antes que salir a GitHub. */
  link?: { url: string; subject: string; label?: string; quiet?: boolean } | null;
  /** Por qué importa lo que se está viendo. */
  why?: string | undefined;
  children: ReactNode;
}) {
  const { t } = useTranslation();
  const slot = useDetailSlot();
  const panel = useRef<HTMLElement>(null);
  const titleId = useId();
  const { selected, index, total, takeFocus, step, close } = selection;

  // El armazón lo usa para colocar el panel; una marca es más barata que `:has()` sobre toda la página.
  // Va antes del foco: hasta que no está puesta, en estrecho el panel sigue oculto y no puede tomarlo.
  // Al aparecer y al quitarse, la lista cambia de ancho: la fila elegida se queda donde estaba.
  const current = useRef(selected);
  useLayoutEffect(() => {
    current.current = selected;
  }, [selected]);
  useLayoutEffect(() => {
    const frame = slot?.parentElement;
    keepInPlace(current.current, () => frame?.setAttribute('data-detail', ''));
    return () => keepInPlace(current.current, () => frame?.removeAttribute('data-detail'));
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
      {(link || why) && (
        <div className={styles['primary']}>
          {link && (
            <div className={styles['action']}>
              <OpenLink
                key={link.url}
                url={link.url}
                subject={link.subject}
                {...(link.label === undefined ? {} : { label: link.label })}
                primary={!link.quiet}
              />
            </div>
          )}
          {why && <Why>{why}</Why>}
        </div>
      )}
      <div className={styles['body']}>{children}</div>
    </aside>,
    slot,
  );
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
