// @vitest-environment jsdom
import { cleanup, fireEvent, screen, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';
import type { ThemeEntry } from '../../bindings/ThemeEntry';
import { accessibilityProblems } from '../../test/axe';
import { fakeData } from '../../test/fixtures';
import { renderApp } from '../../test/render';
import { createFakeTransport } from '../../transport/fake';
import { THEME_TOKENS } from './tokens';

const root = document.documentElement;
// Datos de prueba: la regla de colores es para la interfaz.
const hex = (value: string) => `#${value}`;

afterEach(() => {
  cleanup();
  window.location.hash = '';
  root.removeAttribute('style');
});

const good: ThemeEntry = {
  id: 'mio',
  theme: { name: 'El mío', base: 'light', colors: { surface: hex('ffffff'), text: hex('000000') } },
  problems: [],
};
const bad: ThemeEntry = {
  id: 'roto',
  theme: null,
  problems: [
    { kind: 'contrast', foreground: 'text', background: 'surface', ratio: 120, required: 450 },
    { kind: 'missingColor', key: 'nav' },
    { kind: 'syntax', line: 3 },
  ],
};

async function open(customTheme: string | null = null, themes = [good, bad]) {
  const data = fakeData();
  data.settings.preferences.customTheme = customTheme;
  data.themes = { folder: '~/.config/example/themes', themes };
  const transport = createFakeTransport(data);
  const view = renderApp(transport, '#/settings');
  const select = await screen.findByRole<HTMLSelectElement>('combobox', { name: 'Tema' });
  return { ...view, transport, select };
}

const surface = () => root.style.getPropertyValue('--color-surface');

describe('own themes', () => {
  it('applies the chosen theme and takes it off with a built-in one', async () => {
    const { select, transport } = await open();
    await screen.findByRole('option', { name: 'Propio: El mío' });
    expect(screen.queryByRole('option', { name: /roto/ })).toBeNull();

    fireEvent.change(select, { target: { value: 'custom:mio' } });

    await waitFor(() => expect(surface()).toBe(hex('ffffff')));
    expect(root.dataset['theme']).toBe('light');
    expect(transport.data.settings.preferences.customTheme).toBe('mio');

    fireEvent.change(select, { target: { value: 'dark' } });

    await waitFor(() => expect(surface()).toBe(''));
    expect(root.dataset['theme']).toBe('dark');
    expect(transport.data.settings.preferences.customTheme).toBeNull();
  });

  it('falls back to the built-in theme and says why when the chosen one is no longer valid', async () => {
    await open('roto');

    expect(await screen.findByText(/«roto» ya no vale/)).toBeDefined();
    expect(screen.getByText(/contraste de 1,2:1; hace falta 4,5:1/)).toBeDefined();
    expect(screen.getByText('Falta el color «nav».')).toBeDefined();
    expect(screen.getByText('No es TOML válido en la línea 3.')).toBeDefined();
    expect(surface()).toBe('');
    expect(root.dataset['theme']).toBe('hades');
  });

  it('says that the chosen theme is gone', async () => {
    await open('perdido', []);
    expect(await screen.findByRole('alert')).toBeDefined();
    expect(screen.getByRole('alert').textContent).toContain('«perdido», ya no está');
  });

  it('imports a file and lists what is wrong with a refused one', async () => {
    const { transport } = await open();
    transport.data.themeSaved = { id: null, problems: [{ kind: 'badColor', key: 'text' }] };
    const input = await screen.findByLabelText('Importar un tema (.toml)');
    const pick = (content: string) =>
      fireEvent.change(input, { target: { files: [new File([content], 'otro.toml')] } });

    pick('name = "x"');
    expect(await screen.findByText(/^No se ha importado/)).toBeDefined();
    expect(screen.getByText(/«text» tiene que ser un color/)).toBeDefined();

    transport.data.themeSaved = { id: 'otro', problems: [] };
    pick('name = "x"');
    expect(await screen.findByText('Importado como «otro». Elígelo en «Tema».')).toBeDefined();
  });

  it('does not even read a file over the limit', async () => {
    const { transport } = await open();
    const input = await screen.findByLabelText('Importar un tema (.toml)');

    fireEvent.change(input, {
      target: { files: [new File(['x'.repeat(16 * 1024 + 1)], 'grande.toml')] },
    });

    expect(await screen.findByText('El archivo pesa más de 16 KB.')).toBeDefined();
    expect(transport.calls).not.toContain('importTheme');
  });

  it('exports the colours on screen as a starting point', async () => {
    const { transport } = await open();
    const exported: unknown[] = [];
    transport.exportTheme = (theme) => {
      exported.push(theme);
      return Promise.resolve({ id: 'mi-tema', problems: [] });
    };
    for (const token of THEME_TOKENS) {
      root.style.setProperty(`--color-${token}`, ` ${hex('ABCDEF')}`);
    }

    fireEvent.click(await screen.findByRole('button', { name: 'Exportar el tema actual' }));

    expect(await screen.findByText(/Guardado como «mi-tema.toml»/)).toBeDefined();
    expect(exported).toEqual([
      {
        name: 'Mi tema',
        base: 'dark',
        colors: Object.fromEntries(THEME_TOKENS.map((token) => [token, hex('abcdef')])),
      },
    ]);
  });

  it('has no accessibility violations with broken themes listed', async () => {
    await open('roto');
    await screen.findByText(/«roto» ya no vale/);
    await expect(accessibilityProblems()).resolves.toEqual([]);
  });
});
