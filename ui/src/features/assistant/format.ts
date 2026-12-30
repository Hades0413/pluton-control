/** Los importes del asistente van en microdólares. */
const MICRO = 1_000_000;

export function money(micro: number, language: string): string {
  return new Intl.NumberFormat(language, {
    style: 'currency',
    currency: 'USD',
    maximumFractionDigits: 4,
  }).format(micro / MICRO);
}

export const count = (value: number, language: string) =>
  new Intl.NumberFormat(language).format(value);

/** Lo escrito como precio, en dólares con coma o punto. `null`: sin precio; `undefined`: no se entiende. */
export function parsePrice(text: string): number | null | undefined {
  const plain = text.trim().replace(',', '.');
  if (plain === '') {
    return null;
  }
  const micro = /^\d+(\.\d+)?$/.test(plain) ? Math.round(Number(plain) * MICRO) : NaN;
  // Mil dólares por millón de tokens es el tope del núcleo.
  return micro <= 1000 * MICRO ? micro : undefined;
}

export const priceText = (micro: number | null) => (micro === null ? '' : String(micro / MICRO));

/** Un número entero dentro de los topes, o `undefined`. Admite separadores de millar. */
export function parseCount(text: string, min: number, max: number): number | undefined {
  const plain = text.replace(/[\s.,_]/g, '');
  const value = /^\d+$/.test(plain) ? Number(plain) : NaN;
  return value >= min && value <= max ? value : undefined;
}

/** Como el núcleo: sin espacios ni comillas, y nunca algo con forma de clave pegada donde no toca. */
export function isModelName(name: string): boolean {
  return /^[!-~]{1,200}$/.test(name) && !/["\\]|^sk-|^AIza/.test(name);
}
