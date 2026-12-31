// @vitest-environment jsdom
import { cleanup, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, describe, expect, it } from 'vitest';
import type { GitAction } from '../../bindings/GitAction';
import { accessibilityProblems } from '../../test/axe';
import { fakeData } from '../../test/fixtures';
import { renderApp } from '../../test/render';
import { createFakeTransport } from '../../transport/fake';
import { gitSample } from '../../transport/git-samples';

afterEach(() => {
  cleanup();
  window.location.hash = '';
  window.sessionStorage.clear();
});

async function start(change: (sample: ReturnType<typeof gitSample>) => void = () => undefined) {
  const git = gitSample('groups');
  change(git);
  const transport = createFakeTransport({ ...fakeData(), git });
  const actions: [string, GitAction][] = [];
  const gitAct = transport.gitAct.bind(transport);
  transport.gitAct = (id, action) => {
    actions.push([id, action]);
    return gitAct(id, action);
  };
  const user = userEvent.setup();
  renderApp(transport, '#/git');
  await screen.findByRole('region', { name: 'Aurora' });
  return { user, actions, transport };
}

const region = (name: string) => screen.getByRole('region', { name });
const names = (name: string) =>
  [...region(name).querySelectorAll('[data-repo]')].map((row) => row.getAttribute('data-label'));
const openRepo = async (user: ReturnType<typeof userEvent.setup>, name: string) => {
  await user.click(screen.getByRole('button', { name }));
  await screen.findByRole('list', { name: 'Historial de commits' });
};

describe('local git by groups', () => {
  it('shows each project together, with the loose ones at the end, and no accessibility problems', async () => {
    await start();
    expect(names('Aurora')).toEqual(['aurora-backend', 'aurora-frontend', 'aurora-movil']);
    expect(names('Nube')).toEqual(['back', 'front']);
    expect(names('Sin grupo')).toEqual(['guiones-sueltos', 'notas', 'prototipo-antiguo']);
    expect(await accessibilityProblems()).toEqual([]);
  }, 60_000);

  it('filters with the summary and the search, and folds a group', async () => {
    const { user } = await start();
    await user.click(screen.getByRole('button', { name: 'Por bajar 2' }));
    expect(names('Aurora')).toEqual(['aurora-backend', 'aurora-frontend']);
    expect(screen.queryByRole('region', { name: 'Nube' })).toBeNull();
    await user.click(screen.getByRole('button', { name: 'Todos 8' }));
    await user.type(screen.getByRole('searchbox'), 'nube');
    expect(screen.queryByRole('region', { name: 'Aurora' })).toBeNull();
    expect(names('Nube')).toEqual(['back', 'front']);
    await user.clear(screen.getByRole('searchbox'));
    await user.click(within(region('Aurora')).getByRole('button', { name: 'Aurora' }));
    expect(names('Aurora')).toEqual([]);
  });

  it('moves a repository, renames and dissolves a group', async () => {
    const { user } = await start();
    await user.click(screen.getByRole('button', { name: 'Acciones de notas' }));
    await user.click(screen.getByRole('menuitem', { name: 'Mover a grupo…' }));
    await user.click(await screen.findByRole('menuitem', { name: 'Nube' }));
    await waitFor(() => expect(names('Nube')).toContain('notas'));

    await user.click(screen.getByRole('button', { name: 'Acciones de Nube' }));
    await user.click(screen.getByRole('menuitem', { name: 'Cambiar nombre…' }));
    const dialog = await screen.findByRole('dialog', { name: 'Cambiar el nombre del grupo' });
    const field = within(dialog).getByRole('textbox');
    await user.clear(field);
    await user.type(field, 'Cielo{Enter}');
    await screen.findByRole('region', { name: 'Cielo' });
    expect(names('Cielo')).toHaveLength(3);

    await user.click(screen.getByRole('button', { name: 'Acciones de Cielo' }));
    await user.click(screen.getByRole('menuitem', { name: 'Deshacer grupo' }));
    await waitFor(() => expect(screen.queryByRole('region', { name: 'Cielo' })).toBeNull());
    expect(names('Sin grupo')).toContain('notas');
  });

  it('jumps between the repositories of a group with a click and with Alt+number', async () => {
    const { user } = await start();
    await openRepo(user, 'aurora-backend');
    const siblings = await screen.findByRole('navigation', { name: 'Repositorios de Aurora' });
    const front = within(siblings).getByRole('button', { name: /^Front, 2 cambios/ });
    await user.click(front);
    expect(front.getAttribute('aria-current')).toBe('page');
    await user.keyboard('{Alt>}[Digit3]{/Alt}');
    await waitFor(() =>
      expect(
        within(siblings)
          .getByRole('button', { name: /^Móvil/ })
          .getAttribute('aria-current'),
      ).toBe('page'),
    );
    const picker = screen.getByRole('combobox', { name: 'Repositorio' });
    expect([...picker.querySelectorAll('optgroup')].map((each) => each.label)).toEqual([
      'Aurora',
      'Nube',
      'Sin grupo',
    ]);
  });

  it('fetches a whole group one by one and reports it', async () => {
    const { user, actions } = await start();
    await user.click(screen.getByRole('button', { name: 'Traer todos (fetch) de Aurora' }));
    await waitFor(() => expect(region('Aurora').textContent).toContain('Traídos: 3 de 3.'));
    expect(actions.map(([id, action]) => [id, action.kind])).toEqual([
      ['local-1', 'fetch'],
      ['local-2', 'fetch'],
      ['local-3', 'fetch'],
    ]);
  });

  it('brings everything up to date, but only where nothing of the person is in the way', async () => {
    const { user, actions } = await start(({ repos }) => {
      const set = (at: number, ahead: number, behind: number, clean: boolean) => {
        const entry = repos[at]!;
        Object.assign(
          entry.state.branches.find((each) => each.current)!,
          { ahead, behind },
        );
        if (clean) {
          entry.files = [];
        }
      };
      set(0, 0, 2, true);
      set(1, 0, 1, false);
      set(2, 1, 1, true);
    });
    await user.click(screen.getByRole('button', { name: 'Poner al día' }));
    const left = await screen.findByText('Con novedades, pero sin tocar:');
    const said = left.parentElement!.textContent;
    expect(said).toContain('aurora-frontend tiene cambios sin guardar.');
    expect(said).toContain('aurora-movil tiene commits propios sin subir');
    expect(actions.filter(([, { kind }]) => kind !== 'fetch')).toEqual([
      ['local-1', { kind: 'pull', mode: 'fastForward', anyKey: false }],
    ]);
    expect(await accessibilityProblems()).toEqual([]);
  }, 60_000);

  it('stops after the first one if the SSH key is missing', async () => {
    const { user, actions } = await start((sample) => {
      sample.agentEmpty = true;
    });
    await user.click(screen.getByRole('button', { name: 'Traer todos (fetch) de Aurora' }));
    await waitFor(() => expect(region('Aurora').textContent).toContain('Se ha parado'));
    expect(within(region('Aurora')).getByRole('alert').textContent).toContain('aurora-backend');
    expect(actions).toHaveLength(1);
    expect(actions[0]![1]).toEqual({ kind: 'fetch', anyKey: false });
  });

  it('shows what is left when there is nothing to save, and still lets amend', async () => {
    const { user, actions } = await start();
    await openRepo(user, 'aurora-backend');
    // El de al lado con nada que guardar.
    await user.click(await screen.findByRole('button', { name: /^Móvil/ }));
    expect(await screen.findByRole('heading', { name: 'Todo guardado' })).toBeTruthy();
    expect(screen.queryByRole('textbox', { name: 'Qué has cambiado' })).toBeNull();
    await user.click(screen.getByRole('button', { name: 'Corregir el último commit' }));
    const subject = screen.getByRole<HTMLInputElement>('textbox', { name: 'Qué has cambiado' });
    expect(subject.value).not.toBe('');
    expect(document.activeElement).toBe(subject);
    await user.click(screen.getByRole('checkbox', { name: 'Corregir el último commit' }));
    expect(screen.getByRole('heading', { name: 'Todo guardado' })).toBeTruthy();
    expect(actions).toEqual([]);
  });

  it('cleans up branches, warning about the ones that would lose commits', async () => {
    const { user, actions } = await start();
    await openRepo(user, 'aurora-backend');
    await user.click(screen.getByRole('button', { name: 'Limpiar ramas…' }));
    const dialog = await screen.findByRole('dialog', { name: 'Limpiar ramas' });
    expect(within(dialog).getAllByRole('checkbox').length).toBe(6);
    // La que perdería commits no viene marcada.
    const unsafe = within(dialog).getByRole('checkbox', { name: 'feature/informe-mensual' });
    expect((unsafe as HTMLInputElement).checked).toBe(false);
    await user.click(within(dialog).getByRole('checkbox', { name: 'Marcar todas' }));
    expect(dialog.textContent).toContain('Tiene commits que no están en main');
    await user.click(within(dialog).getByRole('checkbox', { name: 'release/2.4' }));
    expect(await accessibilityProblems()).toEqual([]);
    await user.click(within(dialog).getByRole('button', { name: 'Borrar 4 ramas' }));
    await waitFor(() => expect(dialog.textContent).toContain('4 ramas borradas.'));
    expect(actions.map(([, action]) => action)).toEqual([
      { kind: 'deleteBranch', name: 'arreglo/recibo', force: false },
      { kind: 'deleteBranch', name: 'feature/avisos-por-correo', force: false },
      { kind: 'deleteBranch', name: 'feature/informe-mensual', force: true },
      { kind: 'deleteBranch', name: 'release/2.3', force: false },
    ]);
  }, 60_000);

  it('groups branches in folders that fold, and search opens them', async () => {
    const { user } = await start();
    await openRepo(user, 'aurora-backend');
    const folder = screen.getByRole('button', { name: /^feature\s*2 ramas/ });
    expect(folder.getAttribute('aria-expanded')).toBe('true');
    await user.click(folder);
    expect(
      screen.queryByRole('button', { name: 'Acciones de feature/informe-mensual' }),
    ).toBeNull();
    await user.type(screen.getByRole('searchbox', { name: 'Rama o etiqueta' }), 'informe');
    expect(
      screen.getByRole('button', { name: 'Acciones de feature/informe-mensual' }),
    ).toBeTruthy();
  });

  it('resizes a side with the arrows and goes back with Enter', async () => {
    const { user } = await start();
    await openRepo(user, 'aurora-backend');
    const separator = await screen.findByRole('separator', { name: 'Ancho de las ramas' });
    separator.focus();
    await user.keyboard('{ArrowRight}');
    expect(window.sessionStorage.length + separator.parentElement!.style.cssText.length).not.toBe(
      0,
    );
    await user.keyboard('{Enter}');
    expect(separator.parentElement!.style.getPropertyValue('--pane-refs')).toBe('');
  });
});
