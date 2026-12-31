/**
 * Las diferencias de un archivo de este equipo: resaltado dentro de la línea, ajuste de línea, dos columnas cuando hay
 * sitio y, si se puede actuar, elegir líneas sueltas en el margen. Todo el texto es de terceros: se pinta como texto.
 */
import {
  useEffect,
  useRef,
  useState,
  type KeyboardEvent,
  type MouseEvent,
  type PointerEvent,
  type ReactNode,
} from 'react';
import { useTranslation } from 'react-i18next';
import { useSessionState } from '../../app/session';
import type { Diff } from '../../bindings/Diff';
import { Button } from '../../components/Button';
import { Checkbox } from '../../components/Checkbox';
import base from '../diff/Diff.module.css';
import { ActionButton } from './Action';
import { DiffTable, visibleLines } from '../diff/DiffTable';
import styles from './FileViewDiff.module.css';

/** Ancho, en letras de la interfaz, a partir del cual caben dos columnas. */
const SPLIT_FROM = 44;
/** Líneas que se pintan de una vez: 5000 de golpe congelan la ventana. */
const PAGE = 600;

export interface DiffActions {
  staged: boolean;
  blocked: boolean;
  /** Botones de la cabecera de un bloque entero. */
  hunk: (index: number) => ReactNode;
  /** Prepara o quita esas líneas de ese bloque. */
  lines: (hunk: number, lines: number[]) => void;
}

interface Selection {
  /** A qué diferencias pertenece: tras una acción llegan otras y deja de valer. */
  diff: Diff;
  hunk: number;
  lines: ReadonlySet<number>;
  anchor: number;
}

/** Si caben dos columnas: se mide la propia zona, no la ventana. */
function useWide() {
  const box = useRef<HTMLDivElement>(null);
  const [wide, setWide] = useState(false);
  useEffect(() => {
    const element = box.current;
    if (!element) {
      return;
    }
    const measure = () => {
      const font = Number.parseFloat(getComputedStyle(element).fontSize) || 16;
      setWide(element.clientWidth >= SPLIT_FROM * font);
    };
    measure();
    if (typeof ResizeObserver !== 'function') {
      return;
    }
    const observer = new ResizeObserver(measure);
    observer.observe(element);
    return () => observer.disconnect();
  }, []);
  return [box, wide] as const;
}

export function FileViewDiff({
  diff,
  path,
  actions,
  options,
}: {
  diff: Diff;
  path: string;
  actions?: DiffActions | undefined;
  /** Más opciones, delante de las de la vista. */
  options?: ReactNode;
}) {
  const { t } = useTranslation();
  const [wrap, setWrap] = useSessionState('git.diff.wrap', false);
  const [columns, setColumns] = useSessionState('git.diff.split', false);
  const [box, wide] = useWide();
  const [selection, setSelection] = useState<Selection | null>(null);
  const [focus, setFocus] = useState<{ hunk: number; line: number } | null>(null);
  const [limit, setLimit] = useState(PAGE);
  const drag = useRef<boolean | null>(null);
  const table = useRef<HTMLTableElement>(null);
  const split = columns && wide;

  if (diff.kind === 'withheld') {
    return (
      <>
        {options && <div className={styles['options']}>{options}</div>}
        <p className={base['withheld']}>
          <strong>{t('diff.hidden')}</strong> {t(`diff.withheld.${diff.reason}`)}
        </p>
      </>
    );
  }

  const current = selection?.diff === diff ? selection : null;
  const changedLine = (hunk: number, line: number) =>
    diff.hunks[hunk]?.lines[line]?.kind !== 'context';
  // Un solo alto del tabulador en todo el archivo; si nadie lo tiene, la primera línea cambiada.
  const firstHunk = diff.hunks.findIndex(({ lines }) => lines.some((l) => l.kind !== 'context'));
  const tabStop =
    focus && diff.hunks[focus.hunk]?.lines[focus.line] && changedLine(focus.hunk, focus.line)
      ? focus
      : {
          hunk: firstHunk,
          line: diff.hunks[firstHunk]?.lines.findIndex((l) => l.kind !== 'context') ?? -1,
        };

  /** `range`: desde donde se empezó; si no, solo esa línea. Las líneas van de un bloque cada vez. */
  const select = (hunk: number, line: number, on: boolean, range: boolean) => {
    setFocus({ hunk, line });
    setSelection((old) => {
      const same = old?.diff === diff && old.hunk === hunk ? old : null;
      const anchor = range && same ? same.anchor : line;
      const lines = new Set(same?.lines);
      for (let at = Math.min(anchor, line); at <= Math.max(anchor, line); at++) {
        if (changedLine(hunk, at)) {
          if (on) {
            lines.add(at);
          } else {
            lines.delete(at);
          }
        }
      }
      return lines.size > 0 ? { diff, hunk, lines, anchor } : null;
    });
  };

  const picked = (event: { target: EventTarget }) => {
    const element = (event.target as Element).closest<HTMLElement>('[data-pick]');
    return element
      ? { element, hunk: Number(element.dataset['hunk']), line: Number(element.dataset['line']) }
      : null;
  };
  const isOn = (hunk: number, line: number) => current?.hunk === hunk && current.lines.has(line);

  const handlers = actions && {
    onPointerDown: (event: PointerEvent) => {
      const at = picked(event);
      if (!at || event.button > 0) {
        return;
      }
      event.preventDefault();
      const on = event.shiftKey || !isOn(at.hunk, at.line);
      drag.current = on;
      select(at.hunk, at.line, on, event.shiftKey);
      table.current
        ?.querySelector<HTMLElement>(`button[data-hunk="${at.hunk}"][data-line="${at.line}"]`)
        ?.focus();
      window.addEventListener('pointerup', () => (drag.current = null), { once: true });
    },
    onPointerOver: (event: PointerEvent) => {
      const at = picked(event);
      if (at && drag.current !== null && event.buttons === 1 && current?.hunk === at.hunk) {
        select(at.hunk, at.line, drag.current, true);
      }
    },
    // Solo el teclado (`detail` 0): el ratón ya ha elegido al pulsar.
    onClick: (event: MouseEvent) => {
      const at = picked(event);
      if (at && event.detail === 0) {
        select(at.hunk, at.line, !isOn(at.hunk, at.line), false);
      }
    },
    onKeyDown: (event: KeyboardEvent) => {
      const at = picked(event);
      if (!at) {
        return;
      }
      if (event.key === 'Escape' && current) {
        event.preventDefault();
        setSelection(null);
        return;
      }
      if (event.key !== 'ArrowDown' && event.key !== 'ArrowUp') {
        return;
      }
      event.preventDefault();
      const all = [...table.current!.querySelectorAll<HTMLElement>('button[data-pick]')];
      const next = all[all.indexOf(at.element) + (event.key === 'ArrowDown' ? 1 : -1)];
      if (!next) {
        return;
      }
      const hunk = Number(next.dataset['hunk']);
      const line = Number(next.dataset['line']);
      next.focus();
      if (event.shiftKey && hunk === at.hunk) {
        // Extender parte de la línea de salida.
        if (!current || current.hunk !== hunk) {
          select(at.hunk, at.line, true, false);
        }
        select(hunk, line, true, true);
      } else {
        setFocus({ hunk, line });
      }
    },
  };

  const count = current?.lines.size ?? 0;
  const { shown, hidden } = visibleLines(diff.hunks, limit);
  const more = () => setLimit(limit + PAGE);
  return (
    <div ref={box} className={styles['box']}>
      <div className={styles['options']}>
        <Checkbox
          label={t('git.lines.wrap')}
          checked={wrap || split}
          disabled={split}
          onChange={setWrap}
        />
        {wide && <Checkbox label={t('git.lines.split')} checked={columns} onChange={setColumns} />}
        {options}
        {actions && <span className={styles['hint']}>{t('git.lines.hint')}</span>}
      </div>
      <div
        className={`${base['scroll']} ${styles['scroll']}`}
        role="region"
        aria-label={t('diff.region', { path })}
        tabIndex={0}
        onScroll={
          hidden > 0
            ? ({ currentTarget: box }) => {
                if (box.scrollHeight - box.scrollTop - box.clientHeight < box.clientHeight) {
                  more();
                }
              }
            : undefined
        }
      >
        <DiffTable
          ref={table}
          hunks={diff.hunks}
          shown={shown}
          split={split}
          wrap={wrap}
          actions={actions}
          selected={current}
          tabStop={tabStop}
          {...handlers}
        />
        {hidden > 0 && (
          <div className={styles['more']}>
            <Button onClick={more}>{t('git.lines.more', { count: hidden })}</Button>
          </div>
        )}
      </div>
      {diff.truncated && <p className={base['withheld']}>{t('diff.truncated')}</p>}
      {actions && current && (
        <div className={styles['bar']} role="group" aria-label={t('git.lines.selection')}>
          <span role="status">{t('git.lines.selected', { count })}</span>
          <ActionButton
            variant="primary"
            blocked={actions.blocked}
            onClick={() =>
              actions.lines(
                current.hunk,
                [...current.lines].sort((a, b) => a - b),
              )
            }
          >
            {t(actions.staged ? 'git.lines.unstage' : 'git.lines.stage', { count })}
          </ActionButton>
          <Button onClick={() => setSelection(null)}>{t('git.lines.clear')}</Button>
        </div>
      )}
    </div>
  );
}
