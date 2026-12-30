/** El dibujo de las filas que se ven. Es decorativo: lo mismo lo dice la lista de al lado. */
import styles from './Graph.module.css';
import type { LaneRow, Line } from './lanes';

/** Las mismas medidas que el CSS, en unidades del dibujo (rem × 16). */
const ROW = 64;
const LANE = 20;
const MIDDLE = ROW / 2;
/** El hueco del nombre del mes. */
const GAP = 28;

const x = (lane: number) => lane * LANE + LANE / 2;
const color = (lane: number) => styles[`lane${lane % 6}`];

/** Desde `y` del carril `from` hasta `end` del carril `to`, en curva si cambia de carril. */
function link(from: number, y: number, to: number, end: number): string {
  if (from === to) {
    return `M${x(from)} ${y}V${end}`;
  }
  const half = (y + end) / 2;
  return `M${x(from)} ${y}C${x(from)} ${half} ${x(to)} ${half} ${x(to)} ${end}`;
}

/** Un trazo que se va apagando: el padre queda fuera de lo leído. */
function Fading({ lane, to }: { lane: number; to: Line }) {
  return (
    <g className={color(to.lane)}>
      <path d={link(lane, MIDDLE, to.lane, MIDDLE + 14)} />
      <path d={`M${x(to.lane)} ${MIDDLE + 18}v5`} opacity="0.55" />
      <path d={`M${x(to.lane)} ${MIDDLE + 26}v4`} opacity="0.25" />
    </g>
  );
}

export function GraphDrawing({
  rows,
  width,
  dimmed,
  gaps,
}: {
  rows: readonly LaneRow[];
  width: number;
  /** Las filas que no son de la rama resaltada. */
  dimmed: (row: LaneRow) => boolean;
  /** Qué filas llevan encima el nombre de un mes. */
  gaps: readonly boolean[];
}) {
  const tops = rows.map(
    (_, index) => index * ROW + gaps.slice(0, index + 1).filter(Boolean).length * GAP,
  );
  const height = (tops.at(-1) ?? -ROW) + ROW;
  return (
    <svg
      className={styles['drawing']}
      width={`${(width * LANE) / 16}rem`}
      height={`${height / 16}rem`}
      viewBox={`0 0 ${width * LANE} ${height}`}
      aria-hidden="true"
      focusable="false"
    >
      {rows.map((row, index) => (
        <g
          key={row.sha}
          transform={`translate(0 ${tops[index]})`}
          className={dimmed(row) ? styles['faint'] : undefined}
        >
          {/* Lo que viene de arriba cruza el hueco sin cortarse. */}
          {gaps[index] &&
            [...row.through, ...row.into.map(({ lane }) => lane)].map((lane) => (
              <path key={`g${lane}`} className={color(lane)} d={link(lane, -GAP, lane, 0)} />
            ))}
          {row.through.map((lane) => (
            <path key={`t${lane}`} className={color(lane)} d={link(lane, 0, lane, ROW)} />
          ))}
          {row.into.map(({ lane }) => (
            <path key={`i${lane}`} className={color(lane)} d={link(lane, 0, row.lane, MIDDLE)} />
          ))}
          {row.out.map((line) =>
            line.faded ? (
              <Fading key={`f${line.lane}`} lane={row.lane} to={line} />
            ) : (
              <path
                key={`o${line.lane}`}
                className={color(line.lane)}
                d={link(row.lane, MIDDLE, line.lane, ROW)}
              />
            ),
          )}
          <circle
            className={`${styles['node']} ${color(row.lane)}`}
            data-merge={row.out.length > 1 || undefined}
            cx={x(row.lane)}
            cy={MIDDLE}
            r="5"
          />
        </g>
      ))}
    </svg>
  );
}
