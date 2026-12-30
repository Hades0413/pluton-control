/**
 * Una sola serie en SVG. La línea se corta donde falta el día (con la franja sombreada), un punto hueco es una cuenta
 * parcial y una raya discontinua marca que cambió lo que se cuenta. La tabla de la pantalla dice lo mismo en texto.
 */
import { useState, type PointerEvent } from 'react';
import { useTranslation } from 'react-i18next';
import { dayLabel, type Point } from './series';
import styles from './Trends.module.css';

const WIDTH = 1000;
const HEIGHT = 200;
/** Aire a los lados para que los puntos del primer y del último día no se corten. */
const SIDE = 12;
/** Aire arriba y abajo para que los puntos no se corten. */
const PAD = 8;

export function Chart({
  label,
  days,
  points,
  top,
  changes,
}: {
  /** Lo que dice un lector de pantalla en lugar del dibujo. */
  label: string;
  days: readonly number[];
  points: readonly (Point | null)[];
  top: number;
  /** Posiciones en las que cambió lo que se cuenta. */
  changes: readonly number[];
}) {
  const { t, i18n } = useTranslation();
  const [hover, setHover] = useState<number | null>(null);
  const slots = Math.max(1, days.length - 1);
  const x = (index: number) => (days.length === 1 ? WIDTH / 2 : (index * WIDTH) / slots);
  const y = (value: number) => PAD + (HEIGHT - 2 * PAD) * (1 - value / top);

  let line = '';
  let area = '';
  let from = 0;
  let drawing = false;
  const close = (to: number) => {
    if (drawing) {
      area += `L${x(to)} ${y(0)}L${x(from)} ${y(0)}Z`;
    }
  };
  let dots = '';
  let hollow = '';
  const gaps: [number, number][] = [];
  points.forEach((point, index) => {
    if (!point) {
      close(index - 1);
      drawing = false;
      const last = gaps.at(-1);
      if (last?.[1] === index - 1) {
        last[1] = index;
      } else {
        gaps.push([index, index]);
      }
      return;
    }
    line += `${drawing ? 'L' : 'M'}${x(index)} ${y(point.value)}`;
    area += `${drawing ? 'L' : 'M'}${x(index)} ${y(point.value)}`;
    if (!drawing) {
      from = index;
    }
    drawing = true;
    // Un trazo casi nulo con punta redonda es un punto redondo aunque el SVG se estire.
    const dot = `M${x(index)} ${y(point.value)}h0.01`;
    dots += dot;
    if (point.counted < point.total) {
      hollow += dot;
    }
  });
  close(points.length - 1);

  const move = (event: PointerEvent<SVGSVGElement>) => {
    const box = event.currentTarget.getBoundingClientRect();
    const across = box.width > 0 ? (event.clientX - box.left) / box.width : 0;
    const ratio = (across * (WIDTH + 2 * SIDE) - SIDE) / WIDTH;
    setHover(Math.round(Math.min(1, Math.max(0, ratio)) * slots));
  };
  const shown = hover === null ? null : Math.min(hover, days.length - 1);
  const found = shown === null ? null : points[shown];
  const number = new Intl.NumberFormat(i18n.language);

  return (
    <div className={styles['chart']}>
      <div className={styles['scale']} aria-hidden="true">
        <span>{number.format(top)}</span>
        <span>{number.format(0)}</span>
      </div>
      <svg
        className={styles['plot']}
        viewBox={`${-SIDE} 0 ${WIDTH + 2 * SIDE} ${HEIGHT}`}
        preserveAspectRatio="none"
        role="img"
        aria-label={label}
        onPointerMove={move}
        onPointerDown={move}
        onPointerLeave={() => setHover(null)}
      >
        {gaps.map(([from, to]) => {
          // La franja llega a medio camino de los días vecinos.
          const start = Math.max(0, x(from) - WIDTH / slots / 2);
          const end = Math.min(WIDTH, x(to) + WIDTH / slots / 2);
          return (
            <rect
              key={from}
              className={styles['gap']}
              data-gap=""
              x={start}
              y={0}
              width={end - start}
              height={HEIGHT}
            />
          );
        })}
        <path className={styles['grid']} d={`M0 ${y(top)}H${WIDTH}M0 ${y(0)}H${WIDTH}`} />
        {changes.map((index) => (
          <path key={index} className={styles['change']} d={`M${x(index)} 0V${HEIGHT}`} />
        ))}
        {shown !== null && <path className={styles['cursor']} d={`M${x(shown)} 0V${HEIGHT}`} />}
        <path className={styles['area']} d={area} />
        <path className={styles['line']} data-line="" d={line} />
        <path className={styles['dots']} d={dots} />
        <path className={styles['hollow']} data-partial="" d={hollow} />
      </svg>
      <div className={styles['axis']} aria-hidden="true">
        {[0, Math.floor((days.length - 1) / 2), days.length - 1]
          .filter((index, at, all) => all.indexOf(index) === at)
          .map((index) => (
            <span key={index}>{dayLabel(days[index] ?? 0, i18n.language)}</span>
          ))}
      </div>
      <p className={styles['readout']} aria-hidden="true">
        {shown === null
          ? ''
          : t(found ? 'trends.readout' : 'trends.readoutGap', {
              day: dayLabel(days[shown] ?? 0, i18n.language),
              value: found ? number.format(found.value) : '',
            })}
      </p>
    </div>
  );
}
