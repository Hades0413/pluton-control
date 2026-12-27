import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { describe, expect, it } from 'vitest';

const source = join(import.meta.dirname, '..');
const read = (path: string) => readFileSync(join(source, path), 'utf8');

const modules = readdirSync(source, { recursive: true, encoding: 'utf8' }).filter((path) =>
  path.endsWith('.module.css'),
);

// Colores literales y medidas con unidad (salvo 0).
const fixedValue =
  /#[\da-f]{3,8}\b|\b(?:rgba?|hsla?|oklch|oklab)\(|\b[1-9][\d.]*(?:px|rem|em|pt|vh|vw)\b/i;

function luminance(hex: string): number {
  const [r = 0, g = 0, b = 0] = [1, 3, 5].map((start) => {
    const channel = Number.parseInt(hex.slice(start, start + 2), 16) / 255;
    return channel <= 0.04045 ? channel / 12.92 : ((channel + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

function contrast(a: string, b: string): number {
  const [light = 0, dark = 0] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (light + 0.05) / (dark + 0.05);
}

describe('design tokens', () => {
  it.each(modules)('%s uses tokens instead of fixed colours and sizes', (path) => {
    expect(read(path)).not.toMatch(fixedValue);
  });

  const [light = '', dark = ''] = read('styles/tokens.css').split('prefers-color-scheme: dark');

  it.each([
    ['light', light],
    ['dark', dark],
  ])('%s theme reaches 4.5:1 text contrast', (_theme, css) => {
    const colour = (name: string) =>
      new RegExp(`--color-${name}: (#[\\da-f]{6})`).exec(css)?.[1] ?? '';

    for (const name of ['text', 'text-muted', 'danger']) {
      expect(contrast(colour(name), colour('surface'))).toBeGreaterThanOrEqual(4.5);
    }
  });
});
