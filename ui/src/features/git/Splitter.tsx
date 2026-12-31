/** El borde entre dos zonas: se arrastra, se mueve con las flechas y con doble clic (o Intro) vuelve a su medida. */
import { useLayoutEffect, useState, type KeyboardEvent, type PointerEvent } from 'react';
import { useTranslation } from 'react-i18next';
import { useSessionState } from '../../app/session';
import styles from './Splitter.module.css';

/** Lo que se mueve con cada flecha. */
const STEP = 16;
/** Como mucho, esta parte del ancho: el historial no puede quedarse sin sitio. */
const SHARE = { refs: 0.32, side: 0.44 };

function measurePane(element: HTMLElement | null, pane: keyof typeof SHARE) {
  const panes = element?.parentElement;
  const target = panes?.querySelector<HTMLElement>(`[data-pane="${pane}"]`);
  if (!panes || !target) {
    return { value: 0, min: 0, max: 0 };
  }
  const style = getComputedStyle(panes);
  const rem = Number.parseFloat(getComputedStyle(document.documentElement).fontSize) || 16;
  const min = (Number.parseFloat(style.getPropertyValue(`--git-${pane}-min`)) || 0) * rem;
  const max = Math.max(min, panes.clientWidth * SHARE[pane]);
  return { value: Math.round(target.offsetWidth), min: Math.round(min), max: Math.round(max) };
}

export function Splitter({ pane }: { pane: keyof typeof SHARE }) {
  const { t } = useTranslation();
  const [width, setWidth] = useSessionState<number | null>(`git.width.${pane}`, null);
  const [element, setElement] = useState<HTMLDivElement | null>(null);
  const [now, setNow] = useState({ value: 0, min: 0, max: 0 });
  // A la derecha de las ramas, arrastrar a la derecha ensancha; a la izquierda de los cambios, al revés.
  const sign = pane === 'refs' ? 1 : -1;

  const measure = () => measurePane(element, pane);

  useLayoutEffect(() => {
    const panes = element?.parentElement;
    if (!panes) {
      return;
    }
    if (width === null) {
      panes.style.removeProperty(`--pane-${pane}`);
    } else {
      // El tope también en la hoja de estilos: al estrechar la ventana sigue cabiendo.
      panes.style.setProperty(
        `--pane-${pane}`,
        `max(var(--git-${pane}-min), min(${width}px, ${SHARE[pane] * 100}cqw))`,
      );
    }
  }, [element, pane, width]);

  // Lo que mide ahora, para el lector de pantalla: avisa al empezar y cada vez que cambia.
  useLayoutEffect(() => {
    const target = element?.parentElement?.querySelector(`[data-pane="${pane}"]`);
    if (!target || typeof ResizeObserver !== 'function') {
      return;
    }
    const observer = new ResizeObserver(() => setNow(measurePane(element, pane)));
    observer.observe(target);
    return () => observer.disconnect();
  }, [element, pane]);

  const resize = (to: number) => {
    const { min, max } = measure();
    setWidth(Math.round(Math.max(min, Math.min(max, to))));
  };

  const onPointerDown = (event: PointerEvent<HTMLDivElement>) => {
    if (event.button !== 0) {
      return;
    }
    event.preventDefault();
    const from = event.clientX;
    const { value } = measure();
    const target = event.currentTarget;
    target.setPointerCapture(event.pointerId);
    const move = (next: globalThis.PointerEvent) => resize(value + sign * (next.clientX - from));
    const stop = () => {
      target.removeEventListener('pointermove', move);
      target.removeEventListener('lostpointercapture', stop);
    };
    target.addEventListener('pointermove', move);
    target.addEventListener('lostpointercapture', stop);
  };

  const onKeyDown = (event: KeyboardEvent) => {
    const { value, min, max } = measure();
    const next = {
      ArrowRight: value + sign * STEP,
      ArrowLeft: value - sign * STEP,
      Home: min,
      End: max,
    }[event.key];
    if (next !== undefined) {
      event.preventDefault();
      resize(next);
    } else if (event.key === 'Enter') {
      event.preventDefault();
      setWidth(null);
    }
  };

  return (
    <div
      ref={setElement}
      role="separator"
      aria-orientation="vertical"
      aria-label={t(`git.split.${pane}`)}
      aria-valuenow={now.value}
      aria-valuemin={now.min}
      aria-valuemax={now.max}
      tabIndex={0}
      className={styles['splitter']}
      data-split={pane}
      onPointerDown={onPointerDown}
      onDoubleClick={() => setWidth(null)}
      onKeyDown={onKeyDown}
    />
  );
}
