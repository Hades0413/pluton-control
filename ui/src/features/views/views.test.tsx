// @vitest-environment jsdom
import { cleanup, fireEvent, screen, waitFor, within } from '@testing-library/react';
import axe from 'axe-core';
import { afterEach, describe, expect, it } from 'vitest';
import { fakeData } from '../../test/fixtures';
import { renderApp } from '../../test/render';
import { createFakeTransport } from '../../transport/fake';
import { NO_TODAY_FILTERS } from '../today/filters';
import { changed, nameProblem, restore } from './views';

afterEach(cleanup);

const rules = { search: null, only: ['all', 'critical'], label: ['', 'work', 'client'] } as const;

describe('views', () => {
  it('keeps only what differs and applies only what it understands', () => {
    expect(changed({ ...NO_TODAY_FILTERS, only: 'critical' }, NO_TODAY_FILTERS)).toEqual({
      only: 'critical',
    });
    expect(
      restore({ only: 'everything', label: 'client', other: 'x' }, NO_TODAY_FILTERS, rules),
    ).toEqual({ search: '', only: 'all', label: 'client' });
  });

  it('asks for a name that is not taken on that screen', () => {
    const views = [{ name: 'Mine', screen: 'today' as const, filters: {} }];
    expect(nameProblem('  ', 'today', views)).toBe('empty');
    expect(nameProblem('mine', 'today', views)).toBe('taken');
    expect(nameProblem('mine', 'repos', views)).toBeNull();
    expect(nameProblem('MINE', 'today', views, 'Mine')).toBeNull();
  });
});

const saved = (transport: ReturnType<typeof createFakeTransport>) =>
  transport.data.settings.preferences.interface.views;
const search = () => screen.findByRole<HTMLInputElement>('searchbox', { name: 'Buscar en Hoy' });
const type = async (value: string) => fireEvent.change(await search(), { target: { value } });
const rows = () => [...document.querySelectorAll<HTMLElement>('[data-row]')];
const click = async (name: string | RegExp) =>
  fireEvent.click(await screen.findByRole('button', { name }));

describe('searching in «Hoy»', () => {
  it('filters by repository, text and package, without accents or case, and counts', async () => {
    const data = fakeData();
    const [secret, alert] = data.today.items;
    if (secret?.kind === 'leakedSecret' && alert?.kind === 'dependencyAlert') {
      secret.secretType = 'Cláve de ejemplo';
      alert.package = 'sample-parser';
    }
    renderApp(createFakeTransport(data));
    await search();
    await waitFor(() => expect(rows()).toHaveLength(2));

    for (const wanted of ['CLAVE', 'Example-Org/BETA', 'sample-par']) {
      await type(wanted);
      await waitFor(() => expect(rows()).toHaveLength(1));
      expect(screen.getByText('1 de 2 avisos')).toBeDefined();
    }
  });

  it('never says all is well when nothing matches, and can be cleared', async () => {
    renderApp();
    await type('nothing like this');

    expect(await screen.findByText('Nada de lo abierto coincide con la búsqueda.')).toBeDefined();
    expect(screen.queryByText('Todo bien.')).toBeNull();
    await click('Quitar filtros');
    await waitFor(() => expect(rows()).toHaveLength(2));
    expect(document.activeElement).toBe(await search());
  });

  it('takes the focus with Ctrl+F', async () => {
    renderApp();
    const input = await search();
    fireEvent.keyDown(window, { key: 'f', ctrlKey: true });
    expect(document.activeElement).toBe(input);
  });
});

describe('saved views', () => {
  it('saves what is on, applies it, renames and deletes it', async () => {
    const { transport } = renderApp(createFakeTransport(fakeData()), '#/repos');
    const fake = transport;
    fireEvent.change(await screen.findByRole('searchbox', { name: 'Buscar' }), {
      target: { value: 'alpha' },
    });
    await click('Guardar vista');
    const dialog = screen.getByRole('dialog');
    fireEvent.click(within(dialog).getByRole('button', { name: 'Guardar' }));
    expect(within(dialog).getByRole('alert').textContent).toBe('Escribe un nombre.');
    fireEvent.change(within(dialog).getByRole('textbox', { name: 'Nombre' }), {
      target: { value: 'Mine' },
    });
    const { violations } = await axe.run(document.body, {
      rules: { 'color-contrast': { enabled: false } },
    });
    expect(violations).toEqual([]);
    fireEvent.click(within(dialog).getByRole('button', { name: 'Guardar' }));
    await waitFor(() =>
      expect(saved(fake)).toEqual([
        { name: 'Mine', screen: 'repos', filters: { search: 'alpha' } },
      ]),
    );

    await click('Vista Mine');
    await waitFor(() =>
      expect(screen.getByRole<HTMLInputElement>('searchbox', { name: 'Buscar' }).value).toBe(''),
    );
    await click('Vista Mine');
    await waitFor(() =>
      expect(screen.getByRole<HTMLInputElement>('searchbox', { name: 'Buscar' }).value).toBe(
        'alpha',
      ),
    );

    await click('Gestionar vistas');
    fireEvent.change(screen.getByRole('textbox', { name: 'Nombre de la vista Mine' }), {
      target: { value: 'Ours' },
    });
    await click('Renombrar Mine');
    await waitFor(() => expect(saved(fake).map(({ name }) => name)).toEqual(['Ours']));
    await click('Borrar Ours');
    await waitFor(() => expect(saved(fake)).toEqual([]));
  });

  it('offers the factory ones', async () => {
    renderApp(createFakeTransport(fakeData()));
    const view = await screen.findByRole('button', { name: 'Vista Solo críticos' });
    fireEvent.click(view);
    await waitFor(() => expect(view.getAttribute('aria-pressed')).toBe('true'));
    expect(screen.getByRole<HTMLSelectElement>('combobox', { name: 'Gravedad' }).value).toBe(
      'critical',
    );
  });

  it('stops at the limit', async () => {
    const data = fakeData();
    data.settings.preferences.interface.views = Array.from({ length: 20 }, (_, index) => ({
      name: `View ${index}`,
      screen: 'repos' as const,
      filters: { quick: 'ok' },
    }));
    renderApp(createFakeTransport(data));
    await type('x');
    expect(
      (await screen.findByRole<HTMLButtonElement>('button', { name: 'Guardar vista' })).disabled,
    ).toBe(true);
  });
});
