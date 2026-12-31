// @vitest-environment jsdom
import { cleanup, fireEvent, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, describe, expect, it } from 'vitest';
import type { GitAction } from '../../../bindings/GitAction';
import { accessibilityProblems } from '../../../test/axe';
import { fakeData } from '../../../test/fixtures';
import { renderApp } from '../../../test/render';
import { createFakeTransport } from '../../../transport/fake';
import { gitSample, type GitSample } from '../../../transport/git-samples';
import { lineOf, visibleCommits } from './graph';

afterEach(() => {
  cleanup();
  window.location.hash = '';
});

async function open(change?: (sample: GitSample) => void) {
  const git = gitSample();
  change?.(git);
  const transport = createFakeTransport({ ...fakeData(), git });
  const actions: GitAction[] = [];
  const gitAct = transport.gitAct.bind(transport);
  transport.gitAct = (id, action) => {
    actions.push(action);
    return gitAct(id, action);
  };
  const user = userEvent.setup();
  renderApp(transport, '#/git');
  await user.click(await screen.findByRole('button', { name: 'tienda-web' }));
  await screen.findByRole('list', { name: 'Historial de commits' });
  return { transport, user, actions, git };
}

const button = (name: string | RegExp) => screen.getByRole('button', { name });
const history = () => screen.getByRole('list', { name: 'Historial de commits' });
const rows = () => [...history().querySelectorAll<HTMLElement>('[data-sha]')];
const row = (index: number) => rows()[index]!;
const status = () =>
  screen
    .getAllByRole('status')
    .map((each) => each.textContent)
    .join(' ');
const subjectBox = () =>
  screen.getByRole<HTMLInputElement>('textbox', { name: 'Qué has cambiado' });
const menuItem = (name: string | RegExp) => screen.getByRole('menuitem', { name });

/** Arrastra la etiqueta o fila de una rama sobre la de otra. */
function drag(source: string, target: string) {
  const at = (name: string) =>
    document.querySelector<HTMLElement>(`button[data-branch="${name}"]`)!;
  fireEvent.pointerDown(at(source), { button: 0, clientX: 10, clientY: 10, pointerType: 'mouse' });
  fireEvent.pointerMove(at(target), { clientX: 60, clientY: 60 });
  fireEvent.pointerUp(at(target), { clientX: 60, clientY: 60 });
}

describe('graph labels', () => {
  it('keeps the current branch in sight when a commit has many', async () => {
    await open(({ repos }) => {
      const { repo, history: commits } = repos[0]!;
      const at = commits.find(({ branches }) => branches.includes(repo.branch!))!;
      at.branches = ['aaa', 'bbb', 'ccc', ...at.branches];
    });
    const label = history().querySelector('[data-current]')!;
    expect(label.parentElement!.firstElementChild).toBe(label);
  });
});

describe('history views', () => {
  const state = () => {
    const sample = gitSample().repos[0]!;
    return { sample, state: { ...sample.state, head: sample.history[0]!.sha } as never };
  };

  it('hides what only a hidden branch reaches and keeps the rest', () => {
    const { sample, state: open } = state();
    const all = visibleCommits(sample.history, open, { hidden: [], solo: null });
    expect(all).toBe(sample.history);
    const solo = visibleCommits(sample.history, open, { hidden: [], solo: 'arreglo/recibo' });
    expect(solo[0]!.sha).toBe(sample.history[5]!.sha);
  });

  it('follows the first parent to draw the line of a branch', () => {
    const { sample } = state();
    const line = lineOf(sample.history, sample.history[2]!.sha);
    expect(line.has(sample.history[2]!.sha)).toBe(true);
    expect(line.has(sample.history[0]!.sha)).toBe(false);
  });
});

describe('local git tools', () => {
  it('says what it undoes, undoes it with Ctrl+Z and redoes it', async () => {
    const { user, actions } = await open();
    expect(button('Deshacer').getAttribute('aria-disabled')).toBe('true');
    await user.type(subjectBox(), 'Ajusta');
    await user.keyboard('{Control>}{Enter}{/Control}');
    await screen.findByRole('button', { name: 'Deshacer: commit en main' });

    // Escribiendo, Ctrl+Z es del texto.
    subjectBox().focus();
    await user.keyboard('{Control>}z{/Control}');
    expect(actions).toHaveLength(1);

    subjectBox().blur();
    await user.keyboard('{Control>}z{/Control}');
    await screen.findByRole('button', { name: 'Rehacer: commit en main' });
    expect(actions.at(-1)!.kind).toBe('undo');
    await waitFor(() => expect(status()).toContain('Deshecho.'));

    await user.keyboard('{Control>}{Shift>}z{/Shift}{/Control}');
    await waitFor(() => expect(actions.at(-1)!.kind).toBe('redo'));
  });

  it('asks before undoing something already pushed', async () => {
    const { user, actions } = await open((sample) => {
      sample.repos[0]!.state.undo = { token: 't', step: 'merge', subject: 'x', pushed: true };
    });
    await user.click(button('Deshacer: mezcla de x'));
    const dialog = await screen.findByRole('dialog', { name: 'Deshacer: mezcla de x' });
    expect(dialog.textContent).toContain('ya está en el remoto');
    expect(actions).toEqual([]);
  });

  it('hides a branch, shows only one and brings them all back', async () => {
    const { user } = await open();
    const total = () => Number(within(history()).getAllByRole('listitem')[0]!.ariaSetSize);
    const all = total();
    await user.click(button('Ocultar funcion/cupones-de-descuento del historial'));
    expect(screen.getByText('1 rama oculta')).toBeTruthy();
    expect(within(history()).queryByTitle('funcion/cupones-de-descuento')).toBeNull();
    await user.click(button('Mostrar todas'));
    expect(total()).toBe(all);

    await user.click(button('Acciones de arreglo/recibo'));
    await user.click(menuItem('Ver solo esta'));
    expect(screen.getByText('Se ve solo arreglo/recibo')).toBeTruthy();
    expect(total()).toBeLessThan(all);
  });

  it('dims the rest while a branch is pointed at', async () => {
    await open();
    const name = document.querySelector('button[data-branch="arreglo/recibo"]')!;
    fireEvent.focus(name);
    await waitFor(() => expect(history().querySelector('[data-dim]')).toBeTruthy());
    fireEvent.blur(name);
    await waitFor(() => expect(history().querySelector('[data-dim]')).toBeNull());
  });

  it('searches by author and lets choose the columns', async () => {
    const { user } = await open();
    await user.type(screen.getByRole('searchbox', { name: /Buscar commit|Buscar/ }), 'autor:bruno');
    await waitFor(() => expect(history().querySelector('[data-dim]')).toBeTruthy());
    const match = history().querySelector('[data-match]')!;
    expect(match.textContent).toContain('Bruno');

    await user.click(button('Columnas del historial'));
    const author = screen.getByRole('menuitemcheckbox', { name: 'Autor' });
    expect(author.getAttribute('aria-checked')).toBe('true');
    await user.click(author);
    expect(history().closest('[data-hide]')!.getAttribute('data-hide')).toBe('author');
  });

  it('offers, on dropping a branch, what git can do and shows the conflicts first', async () => {
    const { user, actions } = await open();
    drag('funcion/cupones-de-descuento', 'main');
    const menu = await screen.findByRole('menu', {
      name: 'funcion/cupones-de-descuento sobre main',
    });
    await user.click(within(menu).getByRole('menuitem', { name: /^Mezclar/ }));
    const dialog = await screen.findByRole('dialog', {
      name: 'Mezclar funcion/cupones-de-descuento en main',
    });
    expect(await within(dialog).findByText('src/carrito/total.ts')).toBeTruthy();
    expect(await accessibilityProblems()).toEqual([]);
    await user.click(within(dialog).getByRole('button', { name: 'Mezclar' }));
    await waitFor(() =>
      expect(actions).toEqual([{ kind: 'merge', branch: 'funcion/cupones-de-descuento' }]),
    );
  }, 60_000);

  it('rebases the current branch when it is the one dragged', async () => {
    const { user, actions } = await open();
    drag('main', 'arreglo/recibo');
    await user.click(await screen.findByRole('menuitem', { name: /^Recolocar main sobre/ }));
    const dialog = await screen.findByRole('dialog');
    await within(dialog).findByText(/Se moverán 2 commits tuyos/);
    await user.click(within(dialog).getByRole('button', { name: 'Recolocar' }));
    await waitFor(() => expect(actions).toEqual([{ kind: 'rebase', onto: 'arreglo/recibo' }]));
  });

  it('only offers to switch when neither branch is the current one', async () => {
    await open();
    drag('arreglo/recibo', 'funcion/cupones-de-descuento');
    const menu = await screen.findByRole('menu');
    expect(menu.textContent).toContain('la rama en la que estás (main)');
    expect(within(menu).queryByRole('menuitem', { name: /^Mezclar|^Recolocar/ })).toBeNull();
  });

  it('squashes from the branch menu', async () => {
    const { user, actions } = await open((sample) => {
      sample.repos[0]!.files = [];
    });
    await user.click(button('Acciones de arreglo/recibo'));
    await user.click(menuItem(/como un solo cambio/));
    const dialog = await screen.findByRole('dialog');
    await within(dialog).findByText('Llegan 3 commits.');
    await user.click(within(dialog).getByRole('button', { name: 'Unir' }));
    await waitFor(() => expect(status()).toContain('falta guardarlos'));
    expect(actions[0]).toEqual({ kind: 'squashMerge', branch: 'arreglo/recibo' });
  });

  it('compares with the folder, with another commit and with Shift and a click', async () => {
    const { user, transport } = await open();
    const asked: (string | null)[][] = [];
    const compare = transport.compareCommits.bind(transport);
    transport.compareCommits = (id, from, to) => {
      asked.push([from, to]);
      return compare(id, from, to);
    };
    const shas = rows().map((each) => each.dataset['sha']!);
    const sha = (index: number) => shas[index]!;
    fireEvent.contextMenu(row(2));
    await user.click(menuItem('Comparar con la carpeta'));
    await screen.findByRole('heading', { name: `${sha(2).slice(0, 7)} → la carpeta` });
    expect(await accessibilityProblems()).toEqual([]);
    await user.keyboard('{Escape}');

    fireEvent.contextMenu(row(2));
    await user.click(menuItem('Comparar con otro commit…'));
    expect(screen.getByText(/elige el otro commit/)).toBeTruthy();
    await user.click(row(4));
    await screen.findByRole('heading', { name: /→/ });
    expect(asked.at(-1)).toEqual([sha(2), sha(4)]);
    await user.click(button('Volver al historial'));

    await user.click(row(2));
    fireEvent.click(row(5), { shiftKey: true });
    await screen.findByRole('heading', { name: /→/ });
    // La más antigua primero.
    expect(asked.at(-1)).toEqual([sha(5), sha(2)]);
  }, 60_000);

  it('copies several marked commits, oldest first', async () => {
    const { user, actions } = await open();
    const sha = (index: number) => row(index).dataset['sha']!;
    const picked = [sha(4), sha(6)];
    fireEvent.click(row(4), { ctrlKey: true });
    fireEvent.click(row(6), { ctrlKey: true });
    expect(screen.getByText('2 commits marcados')).toBeTruthy();
    await user.click(button('Copiar a main (cherry-pick)'));
    await waitFor(() =>
      expect(actions).toEqual([{ kind: 'cherryPickMany', shas: picked.reverse() }]),
    );
  });

  it('walks with J and K and marks with Shift and the arrows', async () => {
    const { user } = await open();
    row(0).focus();
    await user.keyboard('jj');
    expect(document.activeElement).toBe(row(2));
    await user.keyboard('k');
    expect(document.activeElement).toBe(row(1));
    await user.keyboard('{Shift>}{ArrowDown}{ArrowDown}{/Shift}');
    expect(screen.getByText('3 commits marcados')).toBeTruthy();
  });

  it('opens the interactive rebase from a commit with its parent', async () => {
    const { user, transport, git } = await open();
    const asked: string[] = [];
    const plan = transport.rebasePlan.bind(transport);
    transport.rebasePlan = (id, base) => {
      asked.push(base);
      return plan(id, base);
    };
    fireEvent.contextMenu(row(2));
    await user.click(menuItem(/Rebase interactivo desde aquí/));
    await waitFor(() => expect(asked).toContain(git.repos[0]!.history[1]!.parents[0]));
  });

  it('restores a file as it was in a commit, asking if there are changes', async () => {
    const { user, actions } = await open();
    await user.click(row(3));
    const panel = await screen.findByRole('region', { name: 'Commit elegido' });
    await user.click(
      await within(panel).findByRole('button', {
        name: 'Acciones de src/carrito/total.ts',
      }),
    );
    await user.click(menuItem('Dejarlo como estaba aquí'));
    const dialog = await screen.findByRole('dialog', { name: '¿Dejarlo como estaba?' });
    expect(actions).toEqual([]);
    await user.click(within(dialog).getByRole('button', { name: 'Reemplazar' }));
    await waitFor(() => expect(actions[0]!.kind).toBe('restoreFile'));
  });

  it('names the remote branch before deleting it', async () => {
    const { user, actions } = await open();
    await user.click(button('Acciones de origin/arreglo/fechas'));
    await user.click(menuItem(/Borrar origin\/arreglo\/fechas del remoto/));
    const dialog = await screen.findByRole('dialog', {
      name: '¿Borrar la rama origin/arreglo/fechas del remoto?',
    });
    await user.click(within(dialog).getByRole('button', { name: 'Borrar del remoto' }));
    await waitFor(() =>
      expect(actions).toEqual([
        { kind: 'deleteRemoteBranch', name: 'origin/arreglo/fechas', anyKey: false },
      ]),
    );
  });

  it('adds a worktree, opens it and removes it', async () => {
    const { user, actions } = await open();
    expect(screen.queryByRole('button', { name: /Carpetas de trabajo/ })).toBeNull();
    await user.click(button('Acciones de arreglo/recibo'));
    await user.click(menuItem('Abrir en otra carpeta…'));
    await screen.findByRole('button', { name: /Carpetas de trabajo 2/ });

    await user.click(button('Acciones de tienda-web-arreglo-recibo'));
    await user.click(menuItem('Quitar carpeta…'));
    await user.click(
      within(await screen.findByRole('dialog')).getByRole('button', { name: 'Quitar carpeta' }),
    );
    await waitFor(() => expect(actions.at(-1)!.kind).toBe('removeWorktree'));
  });

  it('recovers a lost commit with a branch', async () => {
    const { user, actions } = await open();
    await user.click(button('Más'));
    await user.click(menuItem('Recuperar commits perdidos…'));
    const dialog = await screen.findByRole('dialog', { name: 'Recuperar commits perdidos' });
    await within(dialog).findByText('Prueba de cupones');
    expect(await accessibilityProblems()).toEqual([]);
    await user.click(within(dialog).getAllByRole('button', { name: /Crear rama en/ })[0]!);
    const form = await screen.findByRole('dialog', { name: 'Rama nueva' });
    await user.type(within(form).getByRole('textbox'), 'recuperada{Enter}');
    await waitFor(() => expect(actions[0]).toMatchObject({ kind: 'createBranch' }));
  }, 60_000);

  it('has shortcuts and a sheet that lists them', async () => {
    const { user, actions } = await open();
    await user.keyboard('?');
    const sheet = await screen.findByRole('dialog', { name: 'Atajos de «Git local»' });
    expect(sheet.textContent).toContain('Preparar todo y guardar');
    expect(await accessibilityProblems()).toEqual([]);
    await user.click(within(sheet).getByRole('button', { name: 'Cerrar' }));

    await user.keyboard('{Control>}b{/Control}');
    await user.click(
      within(await screen.findByRole('dialog', { name: 'Rama nueva' })).getByRole('button', {
        name: 'Cancelar',
      }),
    );
    await user.keyboard('{Control>}{Shift>}s{/Shift}{/Control}');
    await waitFor(() => expect(actions).toEqual([{ kind: 'stageAll' }]));
  }, 60_000);

  it('stages everything and commits with Ctrl+Shift+Enter', async () => {
    const { user, actions } = await open((sample) => {
      sample.repos[0]!.files = sample.repos[0]!.files.filter((file) => !file.sensitive);
    });
    await user.type(subjectBox(), 'Todo junto');
    await user.keyboard('{Control>}{Shift>}{Enter}{/Shift}{/Control}');
    await waitFor(() => expect(actions.map(({ kind }) => kind)).toEqual(['stageAll', 'commit']));
  });

  it('has the actions of the open repository in the palette', async () => {
    const { user, actions } = await open();
    await user.keyboard('{Control>}k{/Control}');
    const palette = await screen.findByRole('dialog');
    await user.type(within(palette).getByRole('combobox'), 'traer en tienda');
    await user.keyboard('{Enter}');
    await waitFor(() => expect(actions).toEqual([{ kind: 'fetch', anyKey: false }]));
  });

  it('shows what arrives before pulling', async () => {
    const { user, actions } = await open();
    await user.click(button(/^Bajar \(pull\)/));
    const dialog = await screen.findByRole('dialog', { name: 'Bajar en main' });
    await within(dialog).findByText('Según lo último que se trajo del remoto.');
    await user.click(within(dialog).getByRole('button', { name: 'Cancelar' }));
    expect(actions).toEqual([]);
  });
});

describe('code search and patches', () => {
  it('finds commits by the code they touched and goes back to messages', async () => {
    const { user, transport } = await open();
    const asked: string[] = [];
    const wanted = rows()[4]!.dataset['sha']!;
    transport.searchLocalCode = (_, text) => {
      asked.push(text);
      return Promise.resolve({ shas: [wanted, 'f'.repeat(40)], searched: 10, complete: false });
    };
    await user.type(screen.getByRole('searchbox', { name: 'Buscar un cambio' }), 'total(');
    expect(asked).toEqual([]);
    await user.click(button('Buscar «total(» en el código'));
    await waitFor(() => expect(status()).toContain('2 commits añadieron o quitaron «total(».'));
    expect(status()).toContain('1 está en ramas que ahora no se ven.');
    expect(status()).toContain('Solo ha dado tiempo a mirar los 10 más recientes.');
    expect(status()).toContain('1 de 1');
    expect(asked).toEqual(['total(']);
    expect(await accessibilityProblems()).toEqual([]);
    await user.click(button('Buscar por mensaje'));
    expect(button('Buscar «total(» en el código')).toBeTruthy();
  }, 60_000);

  it('saves a commit as a patch and says how it is called', async () => {
    const { user } = await open();
    fireEvent.contextMenu(row(2));
    await user.click(menuItem('Guardar como parche…'));
    await waitFor(() => expect(status()).toContain('Guardado como suma-el-iva-al-total.patch.'));
  });

  it('applies a patch, says when it does not fit and ignores a closed picker', async () => {
    const { user, transport } = await open();
    const applies = transport.applyPatch.bind(transport);
    const apply = async () => {
      await user.click(button('Más'));
      await user.click(menuItem('Aplicar un parche…'));
    };
    transport.applyPatch = () =>
      Promise.resolve({ kind: 'failed', problem: 'cancelled', output: null, state: null });
    await apply();
    expect(screen.queryByRole('alert')).toBeNull();
    transport.applyPatch = () =>
      Promise.resolve({ kind: 'failed', problem: 'patchRejected', output: 'x', state: null });
    await apply();
    expect(await screen.findByText('El parche no encaja con lo que tienes.')).toBeTruthy();
    transport.applyPatch = applies;
    await apply();
    await waitFor(() => expect(status()).toContain('Parche aplicado'));
  });
});
