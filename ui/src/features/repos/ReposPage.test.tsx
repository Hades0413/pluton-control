// @vitest-environment jsdom
import { act, cleanup, fireEvent, screen, within } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';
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

    expect(row!.textContent).toContain('Dependabot No disponible');
    expect(row!.textContent).toContain('Secretos Sin permiso');
    expect(row!.textContent).toContain('PR 0');
    expect(row!.textContent).toContain('CI Sin consultar');
  });

  it('keeps the filters when moving between screens, and clears them', async () => {
    open();
    fireEvent.change(await screen.findByLabelText('Buscar'), { target: { value: 'atlas' } });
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

  it('opens the repository on GitHub from its detail', async () => {
    const view = open();
    const list = await screen.findByRole('list', { name: 'Repos' });

    fireEvent.click(within(list).getAllByRole('button', { name: /^example/ })[0]!);
    fireEvent.click(screen.getByRole('button', { name: /^Ver en GitHub: example/ }));

    expect(view.transport.calls).toContain('openLink');
  });
});
