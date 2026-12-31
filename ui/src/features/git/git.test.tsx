// @vitest-environment jsdom
import { cleanup, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, describe, expect, it } from 'vitest';
import type { GitAction } from '../../bindings/GitAction';
import { accessibilityProblems } from '../../test/axe';
import { fakeData } from '../../test/fixtures';
import { renderApp } from '../../test/render';
import { createFakeTransport } from '../../transport/fake';
import { TransportError } from '../../transport/transport';
import { gitSample, type GitVariant } from '../../transport/git-samples';

afterEach(() => {
  cleanup();
  window.location.hash = '';
});

/** La pantalla con `tienda-web` abierto (salvo que no haya repositorios). */
async function open(variant: GitVariant = 'normal', repo: string | null = 'tienda-web') {
  const transport = createFakeTransport({ ...fakeData(), git: gitSample(variant) });
  const actions: GitAction[] = [];
  const gitAct = transport.gitAct.bind(transport);
  transport.gitAct = (id, action) => {
    actions.push(action);
    return gitAct(id, action);
  };
  const user = userEvent.setup();
  renderApp(transport, '#/git');
  if (repo) {
    await user.click(await screen.findByRole('button', { name: repo }));
    await screen.findByRole('list', { name: 'Historial de commits' });
  }
  return { transport, user, actions };
}

const button = (name: string | RegExp) => screen.getByRole('button', { name });
const status = () =>
  screen
    .getAllByRole('status')
    .map((each) => each.textContent)
    .join(' ');
const group = (name: string) => screen.getByRole('region', { name: new RegExp(`^${name}`) });

describe('local git', () => {
  it('without repositories explains itself and adds the ones found', async () => {
    const { user } = await open('empty', null);
    await user.click(await screen.findByRole('button', { name: 'Buscar en mi equipo' }));
    const dialog = await screen.findByRole('dialog', { name: 'Buscar en mi equipo' });
    await user.click(await within(dialog).findByRole('checkbox', { name: /tienda-web/ }));
    await user.click(within(dialog).getByRole('button', { name: 'Añadir 1 repositorio' }));

    expect(await screen.findByRole('list', { name: 'Historial de commits' })).toBeTruthy();
  });

  it('clones a repository from the known ones', async () => {
    const { user, transport } = await open('empty', null);
    await user.click(await screen.findByRole('button', { name: 'Clonar de GitHub' }));
    const dialog = await screen.findByRole('dialog', { name: 'Clonar de GitHub' });
    const [first] = await within(dialog).findAllByRole('radio');
    await user.click(first!);
    await user.click(within(dialog).getByRole('button', { name: 'Elegir carpeta y clonar' }));

    await screen.findByRole('list', { name: 'Historial de commits' });
    expect(transport.calls).toContain('cloneRepo');
  });

  it('says git is missing', async () => {
    await open('nogit', null);
    expect(await screen.findByText(/No se ha encontrado git/)).toBeTruthy();
  });

  it('lists every repository with what is pending, and why one cannot be opened', async () => {
    const { user } = await open('normal', null);
    const list = await screen.findByRole('region', { name: 'Sin grupo' });
    const row = within(list).getByRole('button', { name: 'tienda-web' }).closest('li')!;
    expect(row.textContent).toContain('main');
    expect(row.textContent).toContain('6 cambios');
    expect(row.textContent).toContain('2 commits por subir');
    expect(within(list).getByText('La carpeta ya no está.')).toBeTruthy();

    await user.click(within(list).getByRole('button', { name: 'prototipo-antiguo' }));
    const alert = await screen.findByRole('alert');
    expect(alert.textContent).toContain('No se puede abrir el repositorio.');
    await user.click(within(alert).getByRole('button', { name: 'Quitar de la lista' }));
    await screen.findByRole('region', { name: 'Sin grupo' });
    expect(screen.queryByRole('button', { name: 'prototipo-antiguo' })).toBeNull();
  });

  it('stages a file, commits with Ctrl+Enter and uses the state the action returns', async () => {
    const { user, actions, transport } = await open();
    await user.click(button('Preparar src/carrito/cupones.ts'));
    await waitFor(() => expect(status()).toContain('Preparado.'));
    const asked = transport.calls.filter((call) => call === 'gitState').length;

    await user.type(screen.getByRole('textbox', { name: 'Qué has cambiado' }), 'Añade cupones');
    expect(button('Guardar 3 archivos en main')).toBeTruthy();
    await user.keyboard('{Control>}{Enter}{/Control}');

    await waitFor(() => expect(status()).toContain('Commit guardado.'));
    expect(actions.at(-1)).toEqual({
      kind: 'commit',
      message: 'Añade cupones',
      amend: false,
      allowSecrets: false,
      coAuthors: [],
    });
    expect(transport.calls.filter((call) => call === 'gitState').length).toBe(asked);
    const history = screen.getByRole('list', { name: 'Historial de commits' });
    expect(await within(history).findByText('Añade cupones')).toBeTruthy();
    expect(screen.getByRole<HTMLInputElement>('textbox', { name: 'Qué has cambiado' }).value).toBe(
      '',
    );
  });

  it('warns about keys and lets unstage them or go on deliberately', async () => {
    const { user, actions } = await open();
    await user.click(button('Preparar .env.local'));
    await user.type(screen.getByRole('textbox', { name: 'Qué has cambiado' }), 'Ajustes');
    await user.click(button(/Guardar 3 archivos/));

    const alert = await screen.findByRole('alert');
    expect(alert.textContent).toContain('.env.local');
    await user.click(within(alert).getByRole('button', { name: 'Quitar de lo preparado' }));
    await waitFor(() => expect(screen.queryByRole('alert')).toBeNull());
    expect(actions.at(-1)).toEqual({ kind: 'unstage', paths: ['.env.local'] });
  });

  it('discards only after confirming, and offers to undo it', async () => {
    const { user, actions } = await open();
    await user.click(button('Acciones de src/carrito/cupones.ts'));
    await user.click(screen.getByRole('menuitem', { name: 'Descartar cambios…' }));
    const dialog = await screen.findByRole('dialog', { name: '¿Descartar los cambios?' });
    expect(dialog.textContent).toContain('copia en «Guardado aparte»');
    expect(actions).toEqual([]);

    await user.click(within(dialog).getByRole('button', { name: 'Descartar' }));
    await user.click(await screen.findByRole('button', { name: /Deshacer \(recuperar/ }));

    await waitFor(() => expect(status()).toContain('Cambios recuperados.'));
    expect(button('Preparar src/carrito/cupones.ts')).toBeTruthy();
  });

  it('undoes a discard of changed and new files at once', async () => {
    const { user, actions } = await open();
    await user.click(
      within(group('Sin preparar')).getByRole('button', {
        name: /^Más acciones|^Acciones de (todo|lo)/,
      }),
    );
    await user.click(screen.getByRole('menuitem', { name: 'Descartar todo…' }));
    await user.click(
      within(await screen.findByRole('dialog')).getByRole('button', { name: 'Descartar' }),
    );
    await user.click(await screen.findByRole('button', { name: /Deshacer \(recuperar/ }));

    await waitFor(() =>
      expect(actions.filter(({ kind }) => kind === 'stashApply')).toHaveLength(2),
    );
    expect(
      await screen.findByRole('button', { name: 'Preparar src/carrito/cupones.ts' }),
    ).toBeTruthy();
    expect(button('Preparar src/carrito/total.ts')).toBeTruthy();
  });

  it('lists the ignored files that would be lost', async () => {
    const { user, transport } = await open();
    transport.gitAct = () =>
      Promise.resolve({ kind: 'failed', problem: 'ignoredFiles', output: '.env', state: null });
    await user.click(button('Traer (fetch)'));

    const alert = await screen.findByRole('alert');
    expect(alert.textContent).toContain('Se perderían archivos que git ignora.');
    expect(within(alert).getByText('.env')).toBeTruthy();
  });

  it('creates a branch and switches to it', async () => {
    const { user } = await open();
    await user.click(button('Rama nueva'));
    const dialog = await screen.findByRole('dialog', { name: 'Rama nueva' });
    await user.type(within(dialog).getByRole('textbox'), 'funcion/nueva{Enter}');

    await waitFor(() => expect(status()).toContain('Rama creada.'));
    expect(button(/Guardar 2 archivos en funcion\/nueva/)).toBeTruthy();
  });

  it('opens a branch menu with the keyboard and confirms deleting an unmerged one', async () => {
    const { user, actions } = await open();
    const trigger = button('Acciones de funcion/cupones-de-descuento');
    trigger.focus();
    await user.keyboard('{Enter}');
    expect(document.activeElement?.textContent).toBe('Cambiar a esta rama');
    await user.keyboard('{Escape}');
    expect(document.activeElement).toBe(trigger);

    await user.keyboard('{Enter}{End}{Enter}');
    const dialog = await screen.findByRole('dialog', { name: /Borrar la rama/ });
    await user.click(within(dialog).getByRole('button', { name: 'Borrar rama' }));
    await waitFor(() =>
      expect(actions).toEqual([
        { kind: 'deleteBranch', name: 'funcion/cupones-de-descuento', force: true },
      ]),
    );
  });

  it('switches with a double click and offers to stash when the changes are in the way', async () => {
    const { user } = await open();
    await user.dblClick(
      screen.getAllByTitle('arreglo/recibo').find((each) => each.tagName === 'BUTTON')!,
    );
    const alert = await screen.findByRole('alert');
    expect(alert.textContent).toContain('cambios sin guardar que se perderían');
    await user.click(within(alert).getByRole('button', { name: 'Guardar aparte' }));
    await user.click(
      within(await screen.findByRole('dialog')).getByRole('button', { name: 'Guardar aparte' }),
    );
    await waitFor(() => expect(status()).toContain('Cambios guardados aparte.'));
  });

  it('offers to pull when the remote is ahead, and to merge or rebase when both moved', async () => {
    const { user, actions } = await open();
    await user.click(button(/^Subir \(push\)/));
    await user.click(
      within(await screen.findByRole('alert')).getByRole('button', { name: 'Bajar (pull)' }),
    );
    await user.click(
      within(await screen.findByRole('alert')).getByRole('button', { name: 'Mezclar (merge)' }),
    );
    // Antes de mezclar se enseña qué llega.
    const preview = await screen.findByRole('dialog', { name: 'Bajar en main' });
    await within(preview).findByText('Llegan 3 commits.');
    await user.click(within(preview).getByRole('button', { name: 'Bajar' }));
    await waitFor(() => expect(status()).toContain('Bajado.'));
    expect(actions.at(-1)).toEqual({ kind: 'pull', mode: 'merge', anyKey: false });
  });

  it('explains a locked SSH agent and can connect anyway', async () => {
    const { user, actions } = await open('agent');
    await user.click(button('Traer (fetch)'));
    const alert = await screen.findByRole('alert');
    expect(alert.textContent).toContain('Desbloquea tu llavero SSH');
    await user.click(within(alert).getByRole('button', { name: 'Conectar igualmente' }));
    await waitFor(() => expect(status()).toContain('Traído lo nuevo'));
    expect(actions.at(-1)).toEqual({ kind: 'fetch', anyKey: true });
  });

  it('asks before pushing over the remote', async () => {
    const { user, actions } = await open();
    await user.click(button('Otras formas de subir'));
    await user.click(screen.getByRole('menuitem', { name: /reemplazando/ }));
    expect(actions).toEqual([]);
    await user.click(
      within(await screen.findByRole('dialog')).getByRole('button', { name: 'Reemplazar' }),
    );
    await waitFor(() =>
      expect(actions).toEqual([
        { kind: 'push', replace: true, anyKey: false, allowSecrets: false },
      ]),
    );
  });

  it('resolves a merge file by file and then continues', async () => {
    const { user, actions } = await open('conflict');
    const banner = await screen.findByRole('region', { name: /^Mezcla a medias/ });
    const next = within(banner).getByRole('button', { name: 'Continuar' });
    expect(next.getAttribute('aria-disabled')).toBe('true');

    await user.click(within(banner).getAllByRole('button', { name: 'Con lo mío (main)' })[0]!);
    await user.click(await within(banner).findByRole('button', { name: 'Con lo que llega' }));
    await waitFor(() => expect(next.getAttribute('aria-disabled')).toBeNull());
    await user.click(next);

    await waitFor(() => expect(status()).toContain('Operación terminada.'));
    expect(actions.map((action) => action.kind)).toEqual([
      'resolveConflict',
      'resolveConflict',
      'continueOperation',
    ]);
  });

  it('names the sides of a rebase after whose work they are', async () => {
    const { user, actions } = await open('rebase');
    const banner = await screen.findByRole('region', { name: /^Recolocación/ });
    await user.click(within(banner).getAllByRole('button', { name: 'Lo de mi rama' })[0]!);
    // El núcleo ya da la vuelta a los lados de git: «current» es el trabajo propio.
    expect(actions[0]).toMatchObject({ side: 'current' });
  });

  it('stages one block from the differences and goes back with Escape', async () => {
    const { user, actions } = await open();
    await user.click(screen.getByTitle('src/carrito/total.ts'));
    await user.click(await screen.findByRole('button', { name: /bloque, bloque 1/ }));
    await waitFor(() => expect(status()).toContain('Bloque preparado.'));
    expect(actions[0]).toMatchObject({ kind: 'stageHunk', path: 'src/carrito/total.ts' });

    await user.click(button('Quién y cuándo'));
    expect(await screen.findByRole('region', { name: /quién las escribió/ })).toBeTruthy();
    await user.click(button('Historia del archivo'));
    expect(await screen.findByRole('list', { name: 'Historia del archivo' })).toBeTruthy();
    await user.keyboard('{Escape}');
    expect(screen.queryByRole('button', { name: 'Volver al historial' })).toBeNull();
  });

  it('walks the history with the arrows and shows the chosen commit', async () => {
    const { user } = await open();
    const history = screen.getByRole('list', { name: 'Historial de commits' });
    const rows = () => within(history).getAllByRole('button');
    expect(rows().filter((row) => row.tabIndex === 0)).toHaveLength(1);

    rows()[0]!.focus();
    await user.keyboard('{ArrowDown}{ArrowDown}{Enter}');

    const panel = await screen.findByRole('region', { name: 'Commit elegido' });
    expect(await within(panel).findByText('3 archivos cambiados')).toBeTruthy();
    await user.click(within(panel).getByRole('button', { name: 'Más acciones' }));
    await user.click(screen.getByRole('menuitem', { name: 'Volver a este commit…' }));
    expect((await screen.findByRole('dialog')).textContent).toContain('Cómo quedan los cambios');
  });

  it('draws only a few rows of a long history', async () => {
    await open('many');
    const history = screen.getByRole('list', { name: 'Historial de commits' });
    await waitFor(() => expect(within(history).getAllByRole('button').length).toBeGreaterThan(10));
    expect(within(history).getAllByRole('button').length).toBeLessThan(80);
    expect(within(history).getAllByRole('listitem')[0]!.getAttribute('aria-setsize')).toBe('2001');
  });

  it('offers no discard for a whole folder and keeps the message when amending empty', async () => {
    const { user, actions, transport } = await open();
    const read = transport.gitState.bind(transport);
    transport.gitState = async (id) => {
      const outcome = await read(id);
      return outcome.state
        ? {
            ...outcome,
            state: {
              ...outcome.state,
              lastMessage: null,
              lastPushed: false,
              unstaged: [
                { path: 'borradores/', previousPath: null, status: 'untracked', sensitive: false },
              ],
            },
          }
        : outcome;
    };
    window.dispatchEvent(new Event('focus'));
    await user.click(await screen.findByRole('button', { name: 'Acciones de borradores/' }));
    expect(screen.queryByRole('menuitem', { name: 'Descartar cambios…' })).toBeNull();
    await user.keyboard('{Escape}');
    expect(screen.queryByRole('button', { name: 'Más acciones con lo no preparado' })).toBeNull();

    await user.click(screen.getByRole('checkbox', { name: 'Corregir el último commit' }));
    expect(screen.getByText(/llevaba una credencial/)).toBeTruthy();
    await user.click(button(/Corregir el último commit de main/));
    await waitFor(() => expect(actions.at(-1)).toMatchObject({ amend: true, message: '' }));
  });

  it('draws thousands of changes in batches and never calls a cut list complete', async () => {
    const { user, transport } = await open();
    const read = transport.gitState.bind(transport);
    const staged = Array.from({ length: 450 }, (_, at) => ({
      path: `m/f${at}.txt`,
      previousPath: null,
      status: 'modified' as const,
      sensitive: false,
    }));
    transport.gitState = async (id) => {
      const outcome = await read(id);
      return outcome.state
        ? { ...outcome, state: { ...outcome.state, staged, unstaged: [], truncated: true } }
        : outcome;
    };
    window.dispatchEvent(new Event('focus'));
    const rows = () => screen.getAllByRole('button', { name: /^Quitar de lo preparado/ });
    await screen.findByText('450+');
    expect(rows()).toHaveLength(200);
    expect(screen.queryByText('Todo está preparado.')).toBeNull();
    expect(button(/Guardar todo lo preparado en main/)).toBeTruthy();

    await user.click(button('Ver más (quedan 250 archivos)'));
    expect(rows()).toHaveLength(400);
  });

  it('cancels a clone by the GitHub repository id', async () => {
    const { user, transport } = await open('empty', null);
    const cancelled: string[] = [];
    transport.cloneRepo = () => new Promise(() => undefined);
    transport.cancelGit = (id) => {
      cancelled.push(id);
      return Promise.resolve();
    };
    await user.click(await screen.findByRole('button', { name: 'Clonar de GitHub' }));
    const dialog = await screen.findByRole('dialog');
    const [first] = await within(dialog).findAllByRole('radio');
    await user.click(first!);
    await user.click(within(dialog).getByRole('button', { name: 'Elegir carpeta y clonar' }));
    await user.click(within(dialog).getByRole('button', { name: 'Cancelar el clonado' }));
    expect(cancelled).toHaveLength(1);
    expect(screen.queryByRole('dialog')).toBeNull();
  });

  it('says in git words why something cannot be read', async () => {
    const { user, transport } = await open('normal', null);
    transport.gitState = () => Promise.reject(new TransportError('sourceUnavailable'));
    await user.click(await screen.findByRole('button', { name: 'tienda-web' }));
    expect((await screen.findByRole('alert')).textContent).toContain('git está instalado');
  });

  it('looks again when the window gets the focus back', async () => {
    const { transport } = await open();
    const before = transport.calls.filter((call) => call === 'gitState').length;
    window.dispatchEvent(new Event('focus'));
    await waitFor(() =>
      expect(transport.calls.filter((call) => call === 'gitState').length).toBeGreaterThan(before),
    );
  });

  it('is reachable from the palette', async () => {
    const { user } = await open('normal', null);
    await screen.findByRole('region', { name: 'Sin grupo' });
    await user.keyboard('{Control>}k{/Control}');
    const palette = await screen.findByRole('dialog');
    await user.type(within(palette).getByRole('combobox'), 'git local api-pagos');
    await user.keyboard('{Enter}');
    expect(await screen.findByRole('list', { name: 'Historial de commits' })).toBeTruthy();
  });

  it.each(['normal', 'conflict', 'empty'] as const)(
    'has no accessibility problems (%s)',
    async (variant) => {
      await open(variant, variant === 'empty' ? null : 'tienda-web');
      await screen.findByRole('heading', { level: 1, name: 'Git local' });
      await waitFor(() => expect(screen.queryByText('Cargando…')).toBeNull());
      expect(await accessibilityProblems()).toEqual([]);
    },
    60_000,
  );
});
