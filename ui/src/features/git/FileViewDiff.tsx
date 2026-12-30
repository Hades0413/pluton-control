/**
 * Las diferencias de un archivo de este equipo: resaltado dentro de la línea, ajuste de línea, dos columnas cuando hay
 * sitio y, si se puede actuar, elegir líneas sueltas en el margen. Todo el texto es de terceros: se pinta como texto.
 */
import {
  memo,
  useEffect,
  useMemo,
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
import type { DiffHunk } from '../../bindings/DiffHunk';
import type { DiffLine } from '../../bindings/DiffLine';
import { Button } from '../../components/Button';
import { Checkbox } from '../../components/Checkbox';
import base from '../diff/Diff.module.css';
import { ActionButton } from './Action';
import styles from './FileViewDiff.module.css';
import { marks, pairs, type Mark } from './FileViewDiff.model';

const SIGN = { added: '+', removed: '−', context: '' } as const;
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

function Text({ text, mark }: { text: string; mark: Mark | undefined }) {
  if (!mark) {
    return text;
  }
  return (
    <>
      {text.slice(0, mark[0])}
      <mark className={styles['mark']}>{text.slice(...mark)}</mark>
      {text.slice(mark[1])}
    </>
  );
}

interface SideProps {
  line: DiffLine | null;
  hunk: number;
  index: number;
  mark: Mark | undefined;
  /** `null`: aquí no se eligen líneas. */
  picked: boolean | null;
  tabbable: boolean;
}

/** El signo de una línea cambiada; cuando se puede actuar, es además la casilla para elegirla. */
function Sign({ line, hunk, index, picked, tabbable }: SideProps & { line: DiffLine }) {
  const { t } = useTranslation();
  if (line.kind === 'context') {
    return <td className={base['sign']} />;
  }
  if (picked === null) {
    return (
      <td className={base['sign']}>
        <span aria-hidden="true">{SIGN[line.kind]}</span>
        <span className="visually-hidden">{t(`diff.${line.kind}`)}</span>
      </td>
    );
  }
  return (
    <td className={`${base['sign']} ${styles['pickCell']}`}>
      <button
        type="button"
        role="checkbox"
        aria-checked={picked}
        aria-label={t(`git.lines.pick.${line.kind}`, { number: line.new ?? line.old })}
        tabIndex={tabbable ? 0 : -1}
        className={styles['pick']}
        data-pick=""
        data-hunk={hunk}
        data-line={index}
      >
        <span aria-hidden="true">{SIGN[line.kind]}</span>
      </button>
    </td>
  );
}

const Unified = memo(function Unified(props: SideProps & { line: DiffLine }) {
  const { line, hunk, index, mark, picked } = props;
  // El número también elige, con el ratón; con el teclado basta la casilla.
  const pick = picked === null || line.kind === 'context' ? undefined : '';
  return (
    <tr className={base[line.kind]} data-picked={picked || undefined}>
      <td className={base['number']} data-pick={pick} data-hunk={hunk} data-line={index}>
        {line.old}
      </td>
      <td className={base['number']} data-pick={pick} data-hunk={hunk} data-line={index}>
        {line.new}
      </td>
      <Sign {...props} />
      <td className={base['text']}>
        <Text text={line.text} mark={mark} />
      </td>
    </tr>
  );
});

function Half(props: SideProps & { side: 'old' | 'new' }) {
  const { line, hunk, index, mark, picked, side } = props;
  if (!line) {
    return <td colSpan={3} className={styles['blank']} />;
  }
  const tone = line.kind === 'context' ? '' : styles[line.kind];
  return (
    <>
      <td
        className={`${base['number']} ${tone}`}
        data-pick={picked === null || line.kind === 'context' ? undefined : ''}
        data-hunk={hunk}
        data-line={index}
      >
        {line[side]}
      </td>
      <Sign {...props} line={line} />
      <td className={`${base['text']} ${tone}`} data-picked={picked || undefined}>
        <Text text={line.text} mark={mark} />
      </td>
    </>
  );
}

const Split = memo(function Split({ left, right }: { left: SideProps; right: SideProps }) {
  return (
    <tr>
      <Half {...left} side="old" />
      <Half {...right} side="new" />
    </tr>
  );
});

function Hunk({
  hunk,
  visible,
  number,
  split,
  actions,
  selected,
  focused,
}: {
  hunk: DiffHunk;
  /** Cuántas de sus líneas se pintan. */
  visible: number;
  number: number;
  split: boolean;
  actions: DiffActions | undefined;
  selected: ReadonlySet<number> | null;
  /** Qué línea de este bloque recibe el tabulador; `null` si es de otro. */
  focused: number | null;
}) {
  // El principio del bloque: los índices siguen siendo los suyos.
  const lines = useMemo(() => hunk.lines.slice(0, visible), [hunk, visible]);
  const changed = useMemo(() => marks(lines), [lines]);
  const rows = useMemo(() => (split ? pairs(lines) : null), [lines, split]);
  const side = (index: number | null): SideProps => ({
    line: index === null ? null : lines[index]!,
    hunk: number,
    index: index ?? -1,
    mark: index === null ? undefined : changed.get(index),
    picked: actions && index !== null ? (selected?.has(index) ?? false) : null,
    tabbable: index !== null && focused === index,
  });
  return (
    <tbody>
      <tr className={base['hunk']}>
        <td colSpan={split ? 6 : 4}>
          {actions && <span className={base['action']}>{actions.hunk(number)}</span>}
          {hunk.header}
        </td>
      </tr>
      {rows
        ? rows.map(({ left, right }, at) => (
            <Split key={at} left={side(left)} right={side(right)} />
          ))
        : lines.map((line, index) => <Unified key={index} {...side(index)} line={line} />)}
    </tbody>
  );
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
}: {
  diff: Diff;
  path: string;
  actions?: DiffActions | undefined;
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
      <p className={base['withheld']}>
        <strong>{t('diff.hidden')}</strong> {t(`diff.withheld.${diff.reason}`)}
      </p>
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
  // Cuántas líneas de cada bloque entran en lo que se pinta.
  const shown: number[] = [];
  let left = limit;
  for (const { lines } of diff.hunks) {
    if (left <= 0) {
      break;
    }
    shown.push(Math.min(left, lines.length));
    left -= lines.length;
  }
  const hidden =
    diff.hunks.reduce((total, { lines }) => total + lines.length, 0) -
    shown.reduce((total, lines) => total + lines, 0);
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
        <table
          ref={table}
          className={`${base['table']} ${styles['table']}`}
          data-wrap={wrap || split || undefined}
          data-split={split || undefined}
          data-pickable={actions ? '' : undefined}
          {...handlers}
        >
          {split && (
            <colgroup>
              {['old', 'new'].flatMap((side) => [
                <col key={`${side}-n`} className={styles['colNumber']} />,
                <col key={`${side}-s`} className={styles['colSign']} />,
                <col key={`${side}-t`} />,
              ])}
            </colgroup>
          )}
          <thead className="visually-hidden">
            <tr>
              {(split
                ? ['old', 'kind', 'text', 'new', 'kind', 'text']
                : ['old', 'new', 'kind', 'text']
              ).map((column, at) => (
                <th key={at}>{t(`diff.${column as 'old' | 'new' | 'kind' | 'text'}`)}</th>
              ))}
            </tr>
          </thead>
          {shown.map((visible, index) => (
            <Hunk
              key={index}
              hunk={diff.hunks[index]!}
              visible={visible}
              number={index}
              split={split}
              actions={actions}
              selected={current?.hunk === index ? current.lines : null}
              focused={tabStop.hunk === index ? tabStop.line : null}
            />
          ))}
        </table>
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
