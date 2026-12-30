/** De las fotos guardadas a lo que se dibuja: un valor por día natural, y `null` donde no lo hay. */
import type { TrendDay } from '../../bindings/TrendDay';
import type { Trends } from '../../bindings/Trends';

export const METRICS = ['critical', 'high', 'medium', 'low', 'pullRequests', 'broken'] as const;
export type Metric = (typeof METRICS)[number];

export const RANGES = ['30', '90', '365'] as const;
export type Range = (typeof RANGES)[number];

export interface Point {
  value: number;
  counted: number;
  total: number;
}

export function pointOf(day: TrendDay | undefined, metric: Metric): Point | null {
  if (!day) {
    return null;
  }
  if (metric === 'pullRequests' || metric === 'broken') {
    return day[metric];
  }
  const { alerts } = day;
  return alerts && { value: alerts[metric], counted: alerts.counted, total: alerts.total };
}

/**
 * Los días del periodo, del primero con foto hasta hoy. Antes de la primera no hay nada que contar, así que no se
 * enseña como hueco.
 */
export function windowDays({ today, days }: Trends, range: Range): number[] {
  const from = today - Number(range) + 1;
  const first = days.find((day) => day.day >= from);
  if (!first) {
    return [];
  }
  return Array.from({ length: today - first.day + 1 }, (_, index) => first.day + index);
}

export interface Series {
  points: (Point | null)[];
  /** El último dato, y el primero comparable con él (con lo mismo contado desde entonces). */
  latest: { day: number; point: Point } | null;
  since: { day: number; point: Point } | null;
}

export function series(
  days: readonly number[],
  found: ReadonlyMap<number, TrendDay>,
  metric: Metric,
): Series {
  const points = days.map((day) => pointOf(found.get(day), metric));
  let latest: Series['latest'] = null;
  let since: Series['since'] = null;
  for (let index = days.length - 1; index >= 0; index -= 1) {
    const day = days[index] ?? 0;
    const point = points[index];
    if (point) {
      if (latest) {
        since = { day, point };
      } else {
        latest = { day, point };
      }
    }
    // Más atrás se contaba otra cosa: no se compara.
    if (latest && found.get(day)?.scopeChanged) {
      break;
    }
  }
  return { points, latest, since };
}

/** El tope del eje: 1, 2, 5 y sus decenas. */
export function ceiling(values: readonly (Point | null)[]): number {
  const max = values.reduce((found, point) => Math.max(found, point?.value ?? 0), 0);
  const power = 10 ** Math.floor(Math.log10(Math.max(1, max)));
  return [1, 2, 5, 10].map((step) => step * power).find((top) => top >= max) ?? power * 10;
}

/** Un día (desde 1970, ya en hora local) como fecha. */
export function dayLabel(day: number, locale: string): string {
  return new Intl.DateTimeFormat(locale, {
    day: 'numeric',
    month: 'short',
    timeZone: 'UTC',
  }).format(new Date(day * 86_400_000));
}
