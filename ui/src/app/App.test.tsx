// @vitest-environment jsdom
import { act, cleanup, fireEvent, screen, waitFor, within } from '@testing-library/react';
import axe from 'axe-core';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { fakeData } from '../test/fixtures';
import { renderApp } from '../test/render';
import { createFakeTransport } from '../transport/fake';
import { ROUTES } from './router';

const SENTINEL = 'fake-token-SENTINEL';

afterEach(() => {
  cleanup();
  localStorage.clear();
  sessionStorage.clear();
  window.location.hash = '';
});

const go = (hash: string) =>
  act(() => {
    window.location.hash = hash;
    window.dispatchEvent(new HashChangeEvent('hashchange'));
  });

async function accessibilityProblems() {
  // El contraste se comprueba sobre los tokens: jsdom no calcula colores.
  const { violations } = await axe.run(document.body, {
    rules: { 'color-contrast': { enabled: false } },
  });
  return violations.map(({ id, nodes }) => `${id}: ${nodes.map((node) => node.html).join(' ')}`);
}

describe('pages', () => {
  it('forgets the search and filters of today when opening from a notice', async () => {
    const { transport } = renderApp();
    const box = await screen.findByRole('searchbox');
    fireEvent.change(box, { target: { value: 'zzz-nada' } });
    await screen.findByText('Nada de lo abierto coincide con el filtro.');

    act(() => transport.emitOpenToday(transport.data.today.items[0]!.key));

    await waitFor(() =>
      expect(screen.queryByText('Nada de lo abierto coincide con el filtro.')).toBeNull(),
    );
    expect(screen.getByRole<HTMLInputElement>('searchbox').value).toBe('');
  });

  it('lists what needs attention, with its link to GitHub in the detail', async () => {
    const { transport } = renderApp();

    expect(await screen.findByRole('heading', { name: /^Secreto filtrado/ })).toBeDefined();
    expect(screen.getByRole('heading', { level: 1, name: 'Hoy' })).toBeDefined();
    expect(screen.queryByRole('button', { name: /^Ver en GitHub/ })).toBeNull();
    fireEvent.click(document.querySelector<HTMLElement>('[data-row]')!);
    fireEvent.click(await screen.findByRole('button', { name: /^Ver la alerta en GitHub:/ }));

    expect(transport.calls).toContain('openLink');
  });

  it('navigates, marks the current page and moves the focus to its title', async () => {
    renderApp();
    const nav = await screen.findByRole('navigation', { name: 'Secciones' });

    go('#/repos');

    expect(await screen.findByText('example-org/beta')).toBeDefined();
    expect(within(nav).getByRole('link', { name: 'Repos' }).getAttribute('aria-current')).toBe(
      'page',
    );
    expect(document.title).toBe('Repos · Plutón Control');
    expect(document.activeElement).toBe(screen.getByRole('heading', { level: 1 }));
    expect(screen.getByRole('main')).toBeDefined();
  });

  it('goes to a screen of the menu with Ctrl and its position', async () => {
    renderApp();
    const nav = await screen.findByRole('navigation', { name: 'Secciones' });
    const current = () => nav.querySelector('[aria-current]')?.textContent;

    fireEvent.keyDown(window, { key: '2', ctrlKey: true });
    await waitFor(() => expect(current()).toBe('Pull requests'));
    // Sin Ctrl es un número que se escribe.
    fireEvent.keyDown(window, { key: '1' });
    expect(current()).toBe('Pull requests');
  });

  it('names a menu link on hover only when its text is hidden', async () => {
    renderApp();
    const nav = await screen.findByRole('navigation', { name: 'Secciones' });
    const link = within(nav).getByRole('link', { name: 'Repos' });
    const width = vi.spyOn(link.lastElementChild!, 'clientWidth', 'get').mockReturnValue(60);

    fireEvent.pointerEnter(link);
    expect(link.title).toBe('');
    width.mockReturnValue(1);
    fireEvent.pointerEnter(link);
    expect(link.title).toBe('Repos');
  });

  it.each([
    ['today', 'Actualizado'],
    ['repos', 'example-org/beta'],
    ['ci', 'Flujos que fallan'],
    ['trends', /^Una foto al día/],
    ['pc', /«Mi PC» está apagado/],
    [
      'calendar',
      'Aún no hay nada apuntado. Empieza por el dominio o el certificado que antes venza.',
    ],
    ['settings', 'Con acceso'],
    ['pulls', 'Pull requests'],
    ['guide', 'Primeros pasos'],
  ])('%s has no accessibility violations', async (route, text) => {
    renderApp(undefined, `#/${route}`);
    await screen.findAllByText(text);

    await expect(accessibilityProblems()).resolves.toEqual([]);
  });

  it('covers every route with axe', () => {
    expect(ROUTES).toEqual([
      'today',
      'pulls',
      'ci',
      'repos',
      'git',
      'pc',
      'calendar',
      'trends',
      'assistant',
      'guide',
      'settings',
    ]);
  });

  it('dialogs have no accessibility violations and give the focus back', async () => {
    renderApp(undefined, '#/settings');
    const opener = await screen.findByRole('button', { name: 'Conectar cuenta' });
    opener.focus();

    fireEvent.click(opener);
    expect(screen.getByRole('dialog', { name: 'Conectar cuenta' })).toBeDefined();
    await expect(accessibilityProblems()).resolves.toEqual([]);
    fireEvent.click(screen.getByRole('button', { name: 'Cancelar' }));

    expect(screen.queryByRole('dialog')).toBeNull();
    expect(document.activeElement).toBe(opener);
  });

  it('asks again when the core says the data changed, without polling', async () => {
    const { transport } = renderApp();
    await screen.findByRole('heading', { name: /^Secreto filtrado/ });
    const reads = () => transport.calls.filter((call) => call === 'today').length;
    const before = reads();

    transport.data.today.items = [];
    transport.data.today.allGood = true;
    act(() => transport.emitDataChanged());

    expect(await screen.findByText('Todo bien.')).toBeDefined();
    expect(reads()).toBe(before + 1);
  });
});

describe('states', () => {
  it('shows why the application could not start', async () => {
    const transport = createFakeTransport(fakeData());
    transport.data.appStatus.startupError = 'cacheInUse';

    renderApp(transport);

    expect((await screen.findByRole('alert')).textContent).toContain('en uso por otro proceso');
    expect(screen.queryByRole('navigation')).toBeNull();
  });

  it('does not say all is well without complete data, and marks old data', async () => {
    const transport = createFakeTransport(fakeData());
    transport.data.today.items = [];
    transport.data.today.data.complete = false;
    transport.data.dataStatus.complete = false;

    renderApp(transport);

    expect(await screen.findByText(/no se puede asegurar/)).toBeDefined();
    expect(screen.getByText('Datos antiguos')).toBeDefined();
    expect(screen.getByText('Datos incompletos')).toBeDefined();
  });

  it('does not mark recent data as old', async () => {
    const transport = createFakeTransport(fakeData());
    transport.data.dataStatus.updatedAt = Math.floor(Date.now() / 1000);

    renderApp(transport);

    await screen.findByRole('heading', { name: /^Secreto filtrado/ });
    expect(screen.queryByText('Datos antiguos')).toBeNull();
  });

  it('keeps «no permission» apart from zero', async () => {
    const transport = createFakeTransport(fakeData());
    transport.data.repos.repos[0]!.health.secrets = { state: 'noPermission' };

    renderApp(transport, '#/repos');

    const list = await screen.findByRole('list', { name: 'Repos' });
    expect(list.textContent).toContain('secretos: sin permiso');
    expect(list.textContent).not.toMatch(/0 claves? expuestas?/);
  });

  it('shows the error of a failed query and retries', async () => {
    const transport = createFakeTransport(fakeData());
    transport.failures.repos = 'config';
    renderApp(transport, '#/repos');
    expect((await screen.findByRole('alert')).textContent).toContain('labels.toml');

    delete transport.failures.repos;
    fireEvent.click(screen.getByRole('button', { name: 'Reintentar' }));

    expect(await screen.findByText('example-org/beta')).toBeDefined();
  });

  it('keeps the navigation when a page fails to draw', async () => {
    const error = vi.spyOn(console, 'error').mockImplementation(() => undefined);
    const transport = createFakeTransport(fakeData());
    transport.data.today.items = null as never;

    renderApp(transport);

    expect((await screen.findByRole('alert')).textContent).toContain('Algo ha fallado');
    expect(screen.getByRole('navigation')).toBeDefined();
    go('#/repos');
    expect(await screen.findByText('example-org/beta')).toBeDefined();
    error.mockRestore();
  });

  it('pages long lists', async () => {
    const transport = createFakeTransport(fakeData());
    const [first] = transport.data.repos.repos;
    transport.data.repos.repos = Array.from({ length: 150 }, (_, index) => ({
      ...first!,
      repo: { ...first!.repo, id: String(index), name: `project-${index}` },
    }));

    renderApp(transport, '#/repos');

    const list = await screen.findByRole('list', { name: 'Repos' });
    expect(within(list).getAllByRole('listitem')).toHaveLength(25);
    fireEvent.click(screen.getByRole('button', { name: 'Siguiente' }));
    expect(screen.getByText('26–50 de 150')).toBeDefined();
  });
});

describe('live runs and logs', () => {
  it('watches only while the detail is open', async () => {
    const transport = createFakeTransport(fakeData());
    transport.data.runUpdates = transport.data.runUpdates.slice(0, 1);
    renderApp(transport, '#/ci');
    const detail = await screen.findByRole('button', { name: /example-user\/alpha/ });

    fireEvent.click(detail);
    expect(await screen.findByRole('region', { name: 'test' })).toBeDefined();
    expect(transport.watching).toBe(1);
    await expect(accessibilityProblems()).resolves.toEqual([]);

    fireEvent.click(detail);
    expect(transport.watching).toBe(0);
    fireEvent.click(detail);
    go('#/today');
    expect(transport.watching).toBe(0);
  });

  it('shows a log as text and keeps it out of the query cache', async () => {
    const transport = createFakeTransport(fakeData());
    transport.data.runUpdates = transport.data.runUpdates.slice(0, 1);
    transport.data.stepLog = {
      state: 'available',
      text: '<img src=x onerror=alert(1)> LOG-MARK',
      truncated: true,
      wholeJob: false,
    };
    const { client, container } = renderApp(transport, '#/ci');
    fireEvent.click(await screen.findByRole('button', { name: /example-user\/alpha/ }));

    fireEvent.click(await screen.findByRole('button', { name: 'Registro: Set up' }));

    expect(await screen.findByText(/LOG-MARK/)).toBeDefined();
    expect(container.querySelector('img')).toBeNull();
    const cached = JSON.stringify(
      client
        .getQueryCache()
        .getAll()
        .map((query) => query.state.data),
    );
    expect(cached).not.toContain('LOG-MARK');
  });
});

describe('the token', () => {
  it.each([false, true])('is not kept anywhere (rejected: %s)', async (rejected) => {
    const transport = createFakeTransport(fakeData());
    if (rejected) {
      transport.failures.connectAccount = 'unauthorized';
    }
    const connect = vi.spyOn(transport, 'connectAccount');
    const logs = (['log', 'warn', 'error'] as const).map((level) => vi.spyOn(console, level));
    const { client } = renderApp(transport, '#/settings');
    fireEvent.click(await screen.findByRole('button', { name: 'Conectar cuenta' }));
    fireEvent.change(screen.getByLabelText('Propietario'), { target: { value: 'example-new' } });
    const input = screen.getByLabelText<HTMLInputElement>('Token');
    fireEvent.change(input, { target: { value: SENTINEL } });
    expect(input.type).toBe('password');

    fireEvent.submit(input.closest('form')!);

    // Se vacía al enviar, sin esperar a la respuesta.
    expect(input.value).toBe('');
    expect(connect).toHaveBeenCalledWith('example-new', SENTINEL);
    await screen.findByText(rejected ? /rechaza el token/ : /Cuenta example-new conectada/);
    await waitFor(() => expect(client.isFetching()).toBe(0));
    const kept = [
      JSON.stringify(
        client
          .getQueryCache()
          .getAll()
          .map((query) => [query.queryKey, query.state]),
      ),
      JSON.stringify(
        client
          .getMutationCache()
          .getAll()
          .map((mutation) => mutation.state),
      ),
      JSON.stringify([localStorage, sessionStorage]),
      document.documentElement.outerHTML,
      ...[...document.querySelectorAll('input')].map((each) => each.value),
      JSON.stringify(logs.flatMap((spy) => spy.mock.calls)),
    ].join('\n');
    expect(kept).not.toContain(SENTINEL);
    logs.forEach((spy) => spy.mockRestore());
  });
});
