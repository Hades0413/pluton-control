// @vitest-environment jsdom
import { act, cleanup, fireEvent, screen, waitFor, within } from '@testing-library/react';
import axe from 'axe-core';
import { afterEach, describe, expect, it } from 'vitest';
import { renderApp } from '../../test/render';
import { REAL_SIZE, synthetic, type Shape } from '../../test/synthetic';
import { createFakeTransport } from '../../transport/fake';

afterEach(() => {
  cleanup();
  window.location.hash = '';
});

const now = () => Math.floor(Date.now() / 1000);

function setup(shape: Partial<Shape> = {}, hash = '') {
  const transport = createFakeTransport(synthetic({ ...REAL_SIZE, now: now(), ...shape }));
  return renderApp(transport, hash);
}

const go = (hash: string) =>
  act(() => {
    window.location.hash = hash;
    window.dispatchEvent(new HashChangeEvent('hashchange'));
  });

const summary = () => screen.findByRole('group', { name: 'Filtrar por prioridad' });
// Las altas van por librería de serie: estas pruebas miran los grupos por repositorio.
const byRepo = () =>
  fireEvent.click(
    within(screen.getByRole('region', { name: /^Alertas altas/ })).getByRole('button', {
      name: 'Repositorio',
    }),
  );
// Sin el de «Empieza por esto», que no es una prioridad.
const headings = () =>
  screen
    .getAllByRole('heading', { level: 2 })
    .filter((each) => each.id !== 'plan')
    .map((each) => each.textContent);

describe('today with an account of real size', () => {
  it('counts every priority, in the fixed order of the specification', async () => {
    setup();

    const entries = within(await summary()).getAllByRole('listitem');

    expect(entries.map((each) => each.textContent)).toEqual([
      '5Secretos filtrados',
      '12Alertas críticas',
      '5CI rota en la rama principal',
      '1Despliegue fallido',
      '87Alertas altas',
      '25PR en verde',
      '1Caducidad o token',
    ]);
    expect(headings().map((each) => each?.trim().replace(/\s+/g, ' '))).toEqual([
      'Secretos filtrados 5',
      'Alertas críticas 12',
      'CI rota en la rama principal 5',
      'Despliegue fallido 1',
      'Alertas altas 87',
      'PR en verde 25',
      'Caducidad o token 1',
    ]);
    expect(screen.getByText('136 avisos abiertos en total')).toBeDefined();
  });

  it('groups by repository so that no list floods the page', async () => {
    setup();
    await summary();
    byRepo();

    const high = screen.getByRole('region', { name: /^Alertas altas/ });
    const groups = within(high).getAllByRole('button', { expanded: false, name: /alertas/ });
    expect(groups).toHaveLength(4);
    expect(within(high).queryByText(/denial of service/)).toBeNull();
    expect(within(high).getByText('en 4 repositorios')).toBeDefined();
    // Pocos elementos: a la vista sin abrir nada.
    const secrets = screen.getByRole('region', { name: /^Secretos filtrados/ });
    expect(within(secrets).getAllByText('Example API key')).toHaveLength(5);
  });

  it('opens a group in pages and remembers it after visiting another screen', async () => {
    setup();
    await summary();
    byRepo();
    const groups = () =>
      within(screen.getByRole('region', { name: /^Alertas altas/ })).getAllByRole('button', {
        name: /alertas/,
      });
    const [group] = groups();
    fireEvent.click(group!);
    const shown = () =>
      within(screen.getByRole('region', { name: /^Alertas altas/ })).getAllByText(
        /denial of service/,
      ).length;
    expect(shown()).toBe(25);
    // Las altas se amontonan: el primer repositorio tiene más de una página.
    fireEvent.click(screen.getByRole('button', { name: 'Siguiente' }));
    expect(screen.getByText(/^26–\d+ de \d+$/)).toBeDefined();

    go('#/repos');
    await screen.findByRole('list', { name: 'Repos' });
    go('#/today');

    await summary();
    expect(groups()[0]!.getAttribute('aria-expanded')).toBe('true');
    expect(screen.getByText(/^26–\d+ de \d+$/)).toBeDefined();
    expect(localStorage.length + sessionStorage.length).toBe(0);
  });

  it('does not present a missing figure as zero', async () => {
    const view = setup({ deployments: 0 });
    const { data } = view.transport;
    data.today.data.complete = false;
    data.today.data.gaps = [{ resource: 'deployments', reason: 'notSynced', repos: 2 }];
    act(() => view.transport.emitDataChanged());

    const nav = await summary();

    expect(within(nav).getByText('aún leyendo')).toBeDefined();
  });

  it('says which source fails, for whom, and what to do', async () => {
    const view = setup();
    const { data } = view.transport;
    const source = data.today.data.sources.find(
      (each) => each.accountId === '2' && each.resource === 'secretAlerts',
    )!;
    source.lastError = { error: 'forbidden', at: now() };
    data.today.data.complete = false;

    const failure = await screen.findByText(/Faltan las alertas de secretos de example-org\./);

    expect(failure.parentElement!.textContent).toContain('añade el de solo lectura en GitHub');
    expect(screen.getByText('Falta algo por leer')).toBeDefined();
  });

  it('has no accessibility violations with groups open', async () => {
    setup();
    await summary();
    const high = screen.getByRole('region', { name: /^Alertas altas/ });
    fireEvent.click(within(high).getAllByRole('button', { expanded: false, name: /alertas/ })[0]!);

    const { violations } = await axe.run(document.body, {
      rules: { 'color-contrast': { enabled: false } },
    });

    expect(violations.map(({ id }) => id)).toEqual([]);
  }, 30_000);
});

describe('first use', () => {
  it('guides to the first account and keeps the result in view', async () => {
    const view = setup();
    view.transport.data.today.data.sources = [];
    view.transport.data.today.items = [];
    act(() => view.transport.emitDataChanged());

    expect(await screen.findByRole('heading', { name: 'Conecta tu primera cuenta' })).toBeDefined();
    expect(screen.queryByText('Todo bien.')).toBeNull();
    expect(screen.getByText('Secret scanning alerts')).toBeDefined();
    fireEvent.click(screen.getByRole('button', { name: /^Crear el token en GitHub/ }));
    expect(view.transport.calls).toContain('openLink');
    const opener = screen.getByRole('button', { name: 'Conectar cuenta' });
    opener.focus();
    fireEvent.click(opener);
    const owner = await screen.findByLabelText('Propietario');
    await waitFor(() => expect(document.activeElement).toBe(owner));
    fireEvent.change(screen.getByLabelText('Propietario'), { target: { value: 'example-new' } });
    fireEvent.change(screen.getByLabelText('Token'), { target: { value: 'fake-token' } });
    fireEvent.submit(screen.getByLabelText('Token').closest('form')!);

    await screen.findByText(/Cuenta example-new conectada/);
    expect(document.activeElement).toBe(screen.getByRole('button', { name: 'Cerrar' }));
    fireEvent.click(screen.getByRole('button', { name: 'Cerrar' }));
    expect(document.activeElement).toBe(opener);
  });
});
