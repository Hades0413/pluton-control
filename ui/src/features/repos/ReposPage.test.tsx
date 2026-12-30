// @vitest-environment jsdom
import { act, cleanup, fireEvent, screen, within } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';
import { fakeData } from '../../test/fixtures';
import { renderApp } from '../../test/render';
import { REAL_SIZE, synthetic } from '../../test/synthetic';
import { createFakeTransport } from '../../transport/fake';

afterEach(() => {
  cleanup();
  window.location.hash = '';
});

const go = (hash: string) =>
  act(() => {
    window.location.hash = hash;
    window.dispatchEvent(new HashChangeEvent('hashchange'));
  });

const open = () =>
  renderApp(
    createFakeTransport(synthetic({ ...REAL_SIZE, now: Math.floor(Date.now() / 1000) })),
    '#/repos',
  );

describe('repositories', () => {
  it('tells apart no permission, unavailable, not read and zero', async () => {
    const view = open();
    const [first] = view.transport.data.repos.repos;
    view.transport.data.repos.repos = [
      {
        ...first!,
        health: {
          ...first!.health,
          dependabot: { state: 'unavailable' },
          secrets: { state: 'noPermission' },
          openPullRequests: { state: 'known', value: 0 },
          defaultBranchCi: { state: 'notSynced' },
        },
      },
    ];

    const [row] = within(await screen.findByRole('list', { name: 'Repos' })).getAllByRole(
      'listitem',
    );

    // El veredicto y su motivo; lo que no se sabe se dice y los ceros no se enseñan.
    expect(row!.textContent).toContain('Sin vigilar: Dependabot está apagado');
    expect(row!.textContent).toContain('secretos: sin permiso');
    expect(row!.textContent).toContain('datos sin consultar');
    expect(row!.textContent).not.toMatch(/PR abierto|0 alerta/);
  });

  it('keeps the filters when moving between screens, and clears them', async () => {
    open();
    fireEvent.change(await screen.findByLabelText('Buscar'), { target: { value: 'atlas' } });
    fireEvent.click(screen.getByRole('button', { name: 'Más filtros' }));
    fireEvent.change(screen.getByLabelText('Etiqueta'), { target: { value: 'work' } });
    const result = () => screen.getByText(/de 113 repositorios/).textContent;
    const filtered = result();
    expect(filtered).not.toBe('113 de 113 repositorios');

    go('#/settings');
    await screen.findByRole('button', { name: 'Conectar cuenta' });
    go('#/repos');

    expect((await screen.findByLabelText<HTMLInputElement>('Buscar')).value).toBe('atlas');
    expect(result()).toBe(filtered);
    fireEvent.click(screen.getByRole('button', { name: 'Quitar filtros' }));
    expect(result()).toBe('113 de 113 repositorios');
    expect(localStorage.length + sessionStorage.length).toBe(0);
  });

  it('closes the unwatched notice until the app is opened again', async () => {
    open();
    const notice = () => screen.queryByRole('button', { name: /^Ver los .* sin vigilar$/ });
    fireEvent.click(await screen.findByRole('button', { name: 'Cerrar este aviso' }));
    expect(notice()).toBeNull();

    go('#/settings');
    await screen.findByRole('button', { name: 'Conectar cuenta' });
    go('#/repos');

    await screen.findByRole('list', { name: 'Repos' });
    expect(notice()).toBeNull();
  });

  it('opens the repository on GitHub from its detail', async () => {
    const view = open();
    const list = await screen.findByRole('list', { name: 'Repos' });

    fireEvent.click(within(list).getAllByRole('button', { name: /^example/ })[0]!);
    fireEvent.click(screen.getByRole('button', { name: /^Ver en GitHub: example/ }));

    expect(view.transport.calls).toContain('openLink');
  });
});

describe('filters and views', () => {
  it('keeps one row of filters and only the views that add something', async () => {
    const data = fakeData();
    data.settings.preferences.interface.views = [
      { name: 'Urgent', screen: 'repos', filters: { quick: 'critical' } },
      { name: 'Mine', screen: 'repos', filters: { search: 'alpha' } },
    ];
    renderApp(createFakeTransport(data), '#/repos');

    const views = within(await screen.findByRole('group', { name: 'Vistas' }));
    expect(views.getByRole('button', { name: 'Vista Clientes' })).toBeDefined();
    expect(views.getByRole('button', { name: 'Vista Mine' })).toBeDefined();
    expect(views.queryByRole('button', { name: /críticos|Sin vigilar|Urgent/ })).toBeNull();
    // La guardada que repite un filtro sigue ahí: se puede renombrar o borrar.
    fireEvent.click(views.getByRole('button', { name: 'Gestionar vistas' }));
    expect(screen.getByRole('textbox', { name: 'Nombre de la vista Urgent' })).toBeDefined();
  });
});
