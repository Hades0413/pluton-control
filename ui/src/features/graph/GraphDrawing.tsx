/** El dibujo de una fila. Es decorativo: lo mismo lo dice su texto. */
import styles from './Graph.module.css';
import type { LaneRow } from './lanes';

/** Ancho de un carril en unidades del dibujo; el alto va de 0 a 100 y se estira con la fila. */
const LANE = 20;
export const LANE_COLORS = 6;
/** Más carriles que estos se juntan en el mismo ancho. */
export const shownLanes = (width: number) => Math.min(width, 8);

const x = (lane: number) => lane * LANE + LANE / 2;
export const laneClass = (lane: number) => styles[`lane${lane % LANE_COLORS}`]!;

/** Desde `y` del carril `from` hasta `end` del carril `to`, en curva si cambia de carril. */
function link(from: number, y: number, to: number, end: number): string {
  if (from === to) {
    return `M${x(from)} ${y}V${end}`;
  }
  const half = (y + end) / 2;
  return `M${x(from)} ${y}C${x(from)} ${half} ${x(to)} ${half} ${x(to)} ${end}`;
}

export function GraphDrawing({ row, width }: { row: LaneRow; width: number }) {
  const merge = row.out.length > 1;
  return (
    <span className={styles['drawing']} data-lanes={shownLanes(width)}>
      <svg
        viewBox={`0 0 ${width * LANE} 100`}
        preserveAspectRatio="none"
        aria-hidden="true"
        focusable="false"
      >
        {row.through.map((lane) => (
          <path key={`t${lane}`} className={laneClass(lane)} d={link(lane, 0, lane, 100)} />
        ))}
        {row.into.map(({ lane }) => (
          <path key={`i${lane}`} className={laneClass(lane)} d={link(lane, 0, row.lane, 50)} />
        ))}
        {row.out.map((line) => (
          <path
            key={`o${line.lane}`}
            className={laneClass(line.lane)}
            // Con el padre fuera de lo leído, el trazo se corta antes de llegar abajo.
            d={link(row.lane, 50, line.lane, line.faded ? 80 : 100)}
            strokeDasharray={line.faded ? '3 3' : undefined}
          />
        ))}
        {/* Trazos sin longitud: el punto sigue redondo aunque el dibujo se estire. */}
        <path
          className={`${styles['node']} ${laneClass(row.lane)}`}
          d={`M${x(row.lane)} 50h0.001`}
        />
        {merge && <path className={styles['hole']} d={`M${x(row.lane)} 50h0.001`} />}
      </svg>
    </span>
  );
}
