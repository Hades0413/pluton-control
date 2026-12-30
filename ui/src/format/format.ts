/** Fechas, antigüedades y duraciones con `Intl`. Los instantes son segundos Unix. */

const MINUTE = 60;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;

const UNITS: [Intl.RelativeTimeFormatUnit, number][] = [
  ['year', 365 * DAY],
  ['month', 30 * DAY],
  ['day', DAY],
  ['hour', HOUR],
  ['minute', MINUTE],
];

const relative = new Map<string, Intl.RelativeTimeFormat>();
const absolute = new Map<string, Intl.DateTimeFormat>();
const units = new Map<string, Intl.NumberFormat>();

function cached<T>(cache: Map<string, T>, key: string, create: () => T): T {
  const found = cache.get(key) ?? create();
  cache.set(key, found);
  return found;
}

/** «hace 3 minutos», «dentro de 2 días» o «ahora». */
export function relativeTime(seconds: number, nowMs: number, locale: string): string {
  const delta = seconds - Math.floor(nowMs / 1000);
  const unit = UNITS.find(([, size]) => Math.abs(delta) >= size);
  // Con número siempre («hace 1 mes», no «el mes pasado»); solo «ahora» va sin él.
  const numeric = unit ? 'always' : 'auto';
  const format = cached(
    relative,
    `${locale}/${numeric}`,
    () => new Intl.RelativeTimeFormat(locale, { numeric }),
  );
  return unit ? format.format(Math.trunc(delta / unit[1]), unit[0]) : format.format(0, 'second');
}

/** «26 dic», o «29 nov 2025» si no es de este año. */
export function shortDate(seconds: number, nowMs: number, locale: string): string {
  const date = new Date(seconds * 1000);
  const year = date.getFullYear() === new Date(nowMs).getFullYear() ? undefined : 'numeric';
  return cached(
    absolute,
    `${locale}/${year}`,
    () => new Intl.DateTimeFormat(locale, { day: 'numeric', month: 'short', year }),
  ).format(date);
}

export function dateTime(seconds: number, locale: string): string {
  const format = cached(
    absolute,
    locale,
    () => new Intl.DateTimeFormat(locale, { dateStyle: 'medium', timeStyle: 'short' }),
  );
  return format.format(new Date(seconds * 1000));
}

function amount(value: number, unit: 'hour' | 'minute' | 'second', locale: string): string {
  return cached(
    units,
    `${locale}/${unit}`,
    () => new Intl.NumberFormat(locale, { style: 'unit', unit, unitDisplay: 'short' }),
  ).format(value);
}

/** Como mucho dos unidades: «1 h 5 min», «3 min 20 s», «45 s». */
export function duration(seconds: number, locale: string): string {
  const total = Math.max(0, Math.round(seconds));
  const hours = Math.floor(total / HOUR);
  const minutes = Math.floor((total % HOUR) / MINUTE);
  const rest = total % MINUTE;
  // Un «0» detrás no dice nada: «5 min», no «5 min 0 s».
  if (hours > 0) {
    const tail = minutes > 0 ? ` ${amount(minutes, 'minute', locale)}` : '';
    return `${amount(hours, 'hour', locale)}${tail}`;
  }
  if (minutes === 0) {
    return amount(rest, 'second', locale);
  }
  const tail = rest > 0 ? ` ${amount(rest, 'second', locale)}` : '';
  return `${amount(minutes, 'minute', locale)}${tail}`;
}

/** GitHub da la ruta del archivo como nombre de un flujo sin `name`: basta el archivo. */
export function workflowName(name: string): string {
  return /^\.github\/workflows\/[^/]+\.ya?ml$/.test(name)
    ? name.slice(name.lastIndexOf('/') + 1)
    : name;
}
