/** Tamaños en unidades decimales, como las de «Archivos» de GNOME. */
export function bytes(value: number, locale: string): string {
  const [unit, size] =
    value >= 1e12
      ? (['terabyte', 1e12] as const)
      : value >= 1e9
        ? (['gigabyte', 1e9] as const)
        : (['megabyte', 1e6] as const);
  return new Intl.NumberFormat(locale, {
    style: 'unit',
    unit,
    maximumFractionDigits: 1,
  }).format(value / size);
}

/** «3 d 4 h», «4 h 20 min» o «5 min». */
export function uptime(seconds: number, locale: string): string {
  const part = (value: number, unit: 'day' | 'hour' | 'minute') =>
    new Intl.NumberFormat(locale, { style: 'unit', unit, unitDisplay: 'short' }).format(value);
  const days = Math.floor(seconds / 86_400);
  const hours = Math.floor((seconds % 86_400) / 3600);
  const minutes = Math.floor((seconds % 3600) / 60);
  if (days > 0) {
    return `${part(days, 'day')} ${part(hours, 'hour')}`;
  }
  return hours > 0 ? `${part(hours, 'hour')} ${part(minutes, 'minute')}` : part(minutes, 'minute');
}

/** Menos de una décima libre. */
export const isLow = (available: number, total: number) => total > 0 && available / total < 0.1;
