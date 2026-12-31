/**
 * La tabla de las diferencias de un archivo, en una o dos columnas, con lo cambiado dentro de la línea resaltado. La
 * comparten «Git local» (que además deja elegir líneas) y el visor de cambios (que además busca). Todo el texto es de
 * terceros: se pinta como texto.
 */
import { memo, useMemo, type ComponentProps, type ReactNode, type Ref } from 'react';
import { useTranslation } from 'react-i18next';
import type { DiffHunk } from '../../bindings/DiffHunk';
import type { DiffLine } from '../../bindings/DiffLine';
import base from './Diff.module.css';
import styles from './DiffTable.module.css';
import { marks, pairs, type Mark } from './model';

const SIGN = { added: '+', removed: '−', context: '' } as const;

/** Una coincidencia de la búsqueda dentro de una línea; `current`: la elegida. */
export interface Found {
  start: number;
  end: number;
  current: boolean;
}
/** Por bloque y, dentro, por línea. */
export type FoundMap = ReadonlyMap<number, ReadonlyMap<number, readonly Found[]>>;

export interface TableActions {
  /** Botones de la cabecera de un bloque entero. */
  hunk: (index: number) => ReactNode;
}

function Text({
  text,
  mark,
  found,
}: {
  text: string;
  mark: Mark | undefined;
  found: readonly Found[] | undefined;
}) {
  if (!found) {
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
  // Se corta por donde empieza o acaba cualquiera de las dos marcas.
  const cuts = [
    ...new Set([0, text.length, ...(mark ?? []), ...found.flatMap((f) => [f.start, f.end])]),
  ].sort((a, b) => a - b);
  return cuts.slice(0, -1).map((start, at) => {
    const part = text.slice(start, cuts[at + 1]);
    const hit = found.find((f) => start >= f.start && start < f.end);
    const changed = mark !== undefined && start >= mark[0] && start < mark[1];
    if (!hit && !changed) {
      return part;
    }
    return (
      <mark
        key={start}
        className={hit ? styles['found'] : styles['mark']}
        data-current={hit?.current || undefined}
      >
        {part}
      </mark>
    );
  });
}

interface SideProps {
  line: DiffLine | null;
  hunk: number;
  index: number;
  mark: Mark | undefined;
  found: readonly Found[] | undefined;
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
  const { line, hunk, index, mark, found, picked } = props;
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
        <Text text={line.text} mark={mark} found={found} />
      </td>
    </tr>
  );
});

function Half(props: SideProps & { side: 'old' | 'new' }) {
  const { line, hunk, index, mark, found, picked, side } = props;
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
        <Text text={line.text} mark={mark} found={found} />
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
  found,
}: {
  hunk: DiffHunk;
  /** Cuántas de sus líneas se pintan. */
  visible: number;
  number: number;
  split: boolean;
  actions: TableActions | undefined;
  selected: ReadonlySet<number> | null;
  /** Qué línea de este bloque recibe el tabulador; `null` si es de otro. */
  focused: number | null;
  found: ReadonlyMap<number, readonly Found[]> | undefined;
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
    found: index === null ? undefined : found?.get(index),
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

/** Cuántas líneas de cada bloque entran en `limit`, y cuántas se quedan fuera. */
export function visibleLines(hunks: readonly DiffHunk[], limit: number) {
  const shown: number[] = [];
  let left = limit;
  for (const { lines } of hunks) {
    if (left <= 0) {
      break;
    }
    shown.push(Math.min(left, lines.length));
    left -= lines.length;
  }
  const hidden =
    hunks.reduce((total, { lines }) => total + lines.length, 0) -
    shown.reduce((total, lines) => total + lines, 0);
  return { shown, hidden };
}

export function DiffTable({
  hunks,
  shown,
  split,
  wrap,
  actions,
  selected = null,
  tabStop = null,
  found,
  ref,
  ...table
}: Omit<ComponentProps<'table'>, 'className' | 'ref'> & {
  hunks: readonly DiffHunk[];
  shown: readonly number[];
  split: boolean;
  wrap: boolean;
  actions?: TableActions | undefined;
  selected?: { hunk: number; lines: ReadonlySet<number> } | null;
  tabStop?: { hunk: number; line: number } | null;
  found?: FoundMap | undefined;
  ref?: Ref<HTMLTableElement>;
}) {
  const { t } = useTranslation();
  return (
    <table
      {...table}
      ref={ref}
      className={`${base['table']} ${styles['table']}`}
      data-wrap={wrap || split || undefined}
      data-split={split || undefined}
      data-pickable={actions ? '' : undefined}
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
          hunk={hunks[index]!}
          visible={visible}
          number={index}
          split={split}
          actions={actions}
          selected={selected?.hunk === index ? selected.lines : null}
          focused={tabStop?.hunk === index ? tabStop.line : null}
          found={found?.get(index)}
        />
      ))}
    </table>
  );
}
