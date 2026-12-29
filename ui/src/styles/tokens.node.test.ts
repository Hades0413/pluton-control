import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { ESLint } from 'eslint';
import { describe, expect, it } from 'vitest';

const source = join(import.meta.dirname, '..');
const css = readFileSync(join(source, 'styles/tokens.css'), 'utf8');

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

/** Los colores del bloque de un tema. */
function theme(name: string): (colour: string) => string {
  const start = css.indexOf(`:root[data-theme='${name}']`);
  const block = css.slice(start, css.indexOf('}', start));
  return (colour) => {
    const found = new RegExp(`--color-${colour}: (#[\\da-f]{6});`).exec(block)?.[1];
    if (start < 0 || !found) {
      throw new Error(`missing --color-${colour} in ${name}`);
    }
    return found;
  };
}

describe.each(['hades', 'light', 'dark'])('%s theme', (name) => {
  const colour = theme(name);
  const surfaces = ['surface', 'surface-raised', 'hover', 'selected', 'nav'];
  // Los fondos suaves de estado llevan texto, texto atenuado y su propio color.
  const soft = ['danger', 'warning', 'success', 'info', 'accent'];

  it('reaches 4.5:1 on the soft state backgrounds', () => {
    for (const state of soft) {
      for (const text of ['text', 'text-strong', 'text-muted', 'accent', state]) {
        expect(
          contrast(colour(text), colour(`${state}-soft`)),
          `${text} on ${state}-soft`,
        ).toBeGreaterThan(4.5);
      }
    }
  });

  it('reaches 4.5:1 for text (WCAG AA)', () => {
    for (const text of [
      'text',
      'text-strong',
      'text-muted',
      'accent',
      'danger',
      'warning',
      'success',
      'info',
    ]) {
      for (const surface of surfaces) {
        expect(contrast(colour(text), colour(surface)), `${text} on ${surface}`).toBeGreaterThan(
          4.5,
        );
      }
    }
    expect(contrast(colour('on-accent'), colour('accent'))).toBeGreaterThan(4.5);
  });

  it('reaches 3:1 for control borders and focus', () => {
    for (const edge of ['border-strong', 'accent']) {
      for (const surface of surfaces) {
        expect(contrast(colour(edge), colour(surface)), `${edge} on ${surface}`).toBeGreaterThan(3);
      }
    }
  });
});

describe('the lint rule for design tokens', () => {
  const eslint = new ESLint({ cwd: join(source, '..') });
  const problems = async (code: string, filePath: string) => {
    const [result] = await eslint.lintText(code, { filePath: join(source, filePath) });
    return (result?.messages ?? []).map((message) => message.ruleId);
  };

  it.each([
    'color: #fff',
    'color: red',
    'background: rgb(0 0 0)',
    'margin: 4px',
    'gap: var(--space-2, 0.5rem)',
    'border: 1px solid var(--color-border)',
  ])(
    'rejects `%s` in a component',
    async (declaration) => {
      await expect(
        problems(`.a {\n  ${declaration};\n}\n`, 'components/Badge.module.css'),
      ).resolves.toContain('local/tokens-only');
    },
    20_000,
  );

  it('accepts tokens and layout values', async () => {
    const code = `.a {
  margin: 0;
  width: 100%;
  white-space: nowrap;
  color: var(--color-text);
  grid-template-columns: minmax(0, 1fr) auto;
}
`;

    await expect(problems(code, 'components/Badge.module.css')).resolves.toEqual([]);
  }, 20_000);

  it('rejects literal colours and texts in components', async () => {
    const code = `export function A() {
  return <p title="Texto">{'#ff0000'} suelto</p>;
}
`;

    const found = await problems(code, 'components/Badge.tsx');

    expect(found.filter((rule) => rule === 'no-restricted-syntax')).toHaveLength(3);
  }, 20_000);
});
