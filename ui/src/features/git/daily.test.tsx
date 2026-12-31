// @vitest-environment jsdom
import { cleanup, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { GitAction } from '../../bindings/GitAction';
import { accessibilityProblems } from '../../test/axe';
import { fakeData } from '../../test/fixtures';
import { renderApp } from '../../test/render';
import { createFakeTransport } from '../../transport/fake';
import { gitSample, type GitVariant } from '../../transport/git-samples';
import type { Transport } from '../../transport/transport';

afterEach(() => {
  cleanup();
  window.location.hash = '';
  window.sessionStorage.clear();
});

async function open(
  change: (transport: Transport) => void = () => undefined,
  repo: string | null = 'tienda-web',
  variant: GitVariant = 'normal',
) {
  const transport = createFakeTransport({ ...fakeData(), git: gitSample(variant) });
  change(transport);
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

const subject = () => screen.getByRole('textbox', { name: 'Qué has cambiado' });
const history = () => screen.getByRole('list', { name: 'Historial de commits' });
const rows = () => [...history().querySelectorAll<HTMLElement>('[data-sha]:not([data-sha=""])')];

async function chooseSaveAndPush(user: ReturnType<typeof userEvent.setup>) {
  await user.click(screen.getByRole('button', { name: 'Qué hacer al guardar' }));
  await user.click(screen.getByRole('menuitemcheckbox', { name: 'Guardar y subir' }));
}

describe('open in', () => {
  it('lists the apps only when asked, remembers the editor and works with the shortcut', async () => {
    const opened: unknown[][] = [];
    const { user, transport } = await open((fake) => {
      fake.openLocalIn = (...args) => {
        opened.push(args);
        return Promise.resolve();
      };
    });
    expect(transport.calls).not.toContain('localApps');
    await user.click(screen.getByRole('button', { name: 'Abrir en…' }));
    await user.click(await screen.findByRole('menuitem', { name: 'Editor: Zed' }));
    expect(opened).toEqual([['local-1', 'zed', null]]);
    await user.click(screen.getByRole('button', { name: 'Abrir en…' }));
    expect((await screen.findAllByRole('menuitem'))[0]!.textContent).toBe('Editor: Zed');
    await user.keyboard('{Escape}');

    await user.click(screen.getByRole('button', { name: 'Acciones de src/carrito/cupones.ts' }));
    await user.click(screen.getByRole('menuitem', { name: 'Abrir en…' }));
    await user.click(await screen.findByRole('menuitem', { name: 'Editor: Visual Studio Code' }));
    expect(opened.at(-1)).toEqual(['local-1', 'code', 'src/carrito/cupones.ts']);

    await user.keyboard('{Control>}ñ{/Control}');
    await waitFor(() => expect(opened.at(-1)).toEqual(['local-1', 'gnome-terminal', null]));
    await user.keyboard('{Control>}{Shift>}A{/Shift}{/Control}');
    await waitFor(() => expect(opened.at(-1)).toEqual(['local-1', 'code', null]));
  });
});

describe('commit box', () => {
  it('saves and pushes, and remembers the choice', async () => {
    const { user, actions } = await open();
    await chooseSaveAndPush(user);
    await user.type(subject(), 'Añade cupones');
    await user.click(screen.getByRole('button', { name: 'Guardar y subir main' }));
    await waitFor(() => expect(actions.map((a) => a.kind)).toEqual(['commit', 'push']));
  });

  it('does not push if the commit fails', async () => {
    const { user, actions } = await open((fake) => {
      fake.gitAct = () =>
        Promise.resolve({ kind: 'failed', problem: 'hookFailed', output: null, state: null });
    });
    await chooseSaveAndPush(user);
    await user.type(subject(), 'Algo');
    await user.click(screen.getByRole('button', { name: 'Guardar y subir main' }));
    await screen.findByRole('alert');
    expect(actions.map((a) => a.kind)).toEqual(['commit']);
  });

  it('says it is saved here when only the push fails', async () => {
    const { user } = await open((fake) => {
      const real = fake.gitAct.bind(fake);
      fake.gitAct = (id, action) =>
        action.kind === 'push'
          ? Promise.resolve({ kind: 'failed', problem: 'network', output: null, state: null })
          : real(id, action);
    });
    await chooseSaveAndPush(user);
    await user.type(subject(), 'Algo');
    await user.click(screen.getByRole('button', { name: 'Guardar y subir main' }));
    const alert = await screen.findByRole('alert');
    expect(alert.textContent).toContain('Guardado aquí; no se ha podido subir.');
  });

  it('offers the template and sends the chosen co-authors', async () => {
    const { user, actions, transport } = await open((fake) => {
      fake.commitHelp = () =>
        Promise.resolve({
          template: 'Área: qué\n\nPor qué',
          people: [
            { id: 'p1', name: 'Bruno Ejemplo' },
            { id: 'p2', name: 'Carla Ejemplo' },
          ],
        });
    });
    expect(transport.calls).not.toContain('commitHelp');
    await user.click(subject());
    await user.click(
      await screen.findByRole('button', { name: 'Usar la plantilla del repositorio' }),
    );
    expect((subject() as HTMLInputElement).value).toBe('Área: qué');
    await user.click(screen.getByRole('button', { name: 'Coautores' }));
    await user.type(screen.getByRole('searchbox', { name: 'Buscar persona' }), 'carla');
    expect(screen.queryByRole('checkbox', { name: 'Bruno Ejemplo' })).toBeNull();
    await user.click(screen.getByRole('checkbox', { name: 'Carla Ejemplo' }));
    expect(screen.getByRole('button', { name: 'Quitar a Carla Ejemplo' })).toBeTruthy();
    expect(await accessibilityProblems()).toEqual([]);
    await user.click(screen.getByRole('button', { name: /^Guardar 2 archivos/ }));
    await waitFor(() => expect(actions.at(-1)).toMatchObject({ coAuthors: ['p2'] }));
    await waitFor(() =>
      expect(screen.queryByRole('button', { name: 'Quitar a Carla Ejemplo' })).toBeNull(),
    );
  }, 60_000);
});

describe('new repository', () => {
  it('creates it and opens it, and explains why it cannot', async () => {
    let refuse = true;
    const { user } = await open(
      (fake) => {
        const real = fake.createLocalRepo.bind(fake);
        fake.createLocalRepo = (name) =>
          refuse
            ? Promise.resolve({ kind: 'failed', problem: 'notPossible', output: null })
            : real(name);
      },
      null,
      'empty',
    );
    await user.click(await screen.findByRole('button', { name: 'Repositorio nuevo' }));
    const dialog = await screen.findByRole('dialog', { name: 'Repositorio nuevo' });
    await user.type(within(dialog).getByRole('textbox', { name: 'Nombre' }), 'idea');
    await user.click(within(dialog).getByRole('button', { name: 'Elegir carpeta y crear' }));
    expect((await within(dialog).findByRole('alert')).textContent).toContain('Ya hay algo');
    refuse = false;
    await user.click(within(dialog).getByRole('button', { name: 'Elegir carpeta y crear' }));
    expect(await screen.findByText(/Todavía no hay ningún commit\. Prepara/)).toBeTruthy();
  });
});

describe('pull request preview', () => {
  const dialogOf = async (user: ReturnType<typeof userEvent.setup>) => {
    await user.click(screen.getByRole('button', { name: 'Pedir fusión…' }));
    const dialog = await screen.findByRole('dialog', { name: 'Pedir fusión de main' });
    // Desde la principal no se adivina la base.
    expect(within(dialog).getByText(/Estás en main/)).toBeTruthy();
    await user.selectOptions(
      within(dialog).getByRole('combobox', { name: 'Fusionar en' }),
      'funcion/cupones-de-descuento',
    );
    return dialog;
  };

  it('shows commits, files and clashes, and opens GitHub only when asked', async () => {
    const { user, transport } = await open();
    const links = vi.spyOn(transport, 'openLink');
    const dialog = await dialogOf(user);
    await within(dialog).findByText('3 commits');
    await user.click(await within(dialog).findByRole('button', { name: /Ver 1 archivo/ }));
    const viewer = await screen.findByRole('dialog', { name: /frente a/ });
    await user.click(within(viewer).getByRole('button', { name: 'Cerrar' }));
    expect(links).not.toHaveBeenCalled();
    await user.click(within(dialog).getByRole('button', { name: 'Abrir en GitHub' }));
    expect(links.mock.calls[0]![0]).toContain('/compare/');
  }, 60_000);

  it('asks to publish first, and can bring the base in', async () => {
    const { user, actions } = await open((fake) => {
      const real = fake.pullPreview.bind(fake);
      fake.pullPreview = async (id, base) => {
        const data = await real(id, base);
        return { ...data, target: null, merge: { ...data.merge, incoming: 2 } };
      };
    });
    const dialog = await dialogOf(user);
    await within(dialog).findByRole('button', { name: 'Publicar rama' });
    expect(within(dialog).queryByRole('button', { name: 'Abrir en GitHub' })).toBeNull();
    await user.click(within(dialog).getByRole('button', { name: /^Actualizar mi rama desde/ }));
    await waitFor(() => expect(actions.at(-1)?.kind).toBe('merge'));
  });

  it('shows the pull request that is already open instead of proposing another', async () => {
    const { user } = await open((fake) => {
      const real = fake.pulls.bind(fake);
      fake.pulls = async () => {
        const report = await real();
        const first = report.items[0]!;
        return {
          ...report,
          items: [
            {
              ...first,
              number: 41,
              branch: 'main',
              repo: { id: 'r', owner: 'example-org', name: 'tienda-web' },
            },
          ],
        };
      };
    });
    const dialog = await dialogOf(user);
    expect(await within(dialog).findByRole('button', { name: 'Ver el #41' })).toBeTruthy();
    expect(within(dialog).queryByRole('button', { name: 'Abrir en GitHub' })).toBeNull();
  });
});

describe('history', () => {
  it('shows only the nearby branches when asked', async () => {
    const asked: unknown[] = [];
    const { user } = await open((fake) => {
      const real = fake.localHistory.bind(fake);
      fake.localHistory = (id, limit, path, focused) => {
        asked.push(focused);
        return real(id, limit, path, focused);
      };
    });
    await user.click(screen.getByRole('button', { name: 'Cercanas' }));
    await waitFor(() => expect(asked.at(-1)).toBe(true));
    await user.click(screen.getByRole('button', { name: 'Todas las ramas' }));
    expect(screen.getByRole('button', { name: 'Cercanas' }).getAttribute('aria-pressed')).toBe(
      'false',
    );
  });

  it('views a continuous stretch of commits together, or says why not', async () => {
    const compared: unknown[] = [];
    const { user, transport } = await open((fake) => {
      const real = fake.compareCommits.bind(fake);
      fake.compareCommits = (id, from, to) => {
        compared.push([from, to]);
        return real(id, from, to);
      };
    });
    const [first, second, third] = rows();
    const mark = async (row: HTMLElement) => {
      await user.keyboard('{Control>}');
      await user.click(row);
      await user.keyboard('{/Control}');
    };
    await mark(first!);
    await mark(third!);
    expect(screen.getByText(/marca un tramo seguido/)).toBeTruthy();
    await mark(third!);
    await mark(second!);
    await user.click(screen.getByRole('button', { name: 'Ver los 2 juntos' }));
    const { commits } = await transport.localHistory('local-1', 100, null);
    await waitFor(() => expect(compared).toEqual([[commits[1]!.parents[0], commits[0]!.sha]]));
  });
});

describe('branch status', () => {
  it('uses what is already loaded, asks nothing, and leads to the detail', async () => {
    const { user, transport } = await open((fake) => {
      const real = fake.pulls.bind(fake);
      fake.pulls = async () => {
        const report = await real();
        return {
          ...report,
          items: [
            {
              ...report.items[0]!,
              number: 7,
              branch: 'main',
              repo: { id: 'r', owner: 'example-org', name: 'tienda-web' },
            },
          ],
        };
      };
    }, null);
    await screen.findByRole('button', { name: 'tienda-web' });
    window.location.hash = '#/pulls';
    await screen.findByRole('heading', { level: 1, name: 'Pull requests' });
    await waitFor(() => expect(transport.calls).toContain('pulls'));
    window.location.hash = '#/git';
    await user.click(await screen.findByRole('button', { name: 'tienda-web' }));
    await user.click(await screen.findByRole('button', { name: 'Ver el pull request #7' }));
    expect(window.location.hash).toBe('#/pulls');
  });
});

describe('the rest of the entry points', () => {
  it('opens a repository from its row in the list of all', async () => {
    const opened: unknown[][] = [];
    const { user } = await open((fake) => {
      fake.openLocalIn = (...args) => {
        opened.push(args);
        return Promise.resolve();
      };
    }, null);
    await user.click(await screen.findByRole('button', { name: 'Acciones de tienda-web' }));
    await user.click(screen.getByRole('menuitem', { name: 'Abrir en…' }));
    await user.click(await screen.findByRole('menuitem', { name: 'Terminal: Terminal de GNOME' }));
    expect(opened).toEqual([['local-1', 'gnome-terminal', null]]);
  });

  it('shows the latest run of the branch and leads to it', async () => {
    const { user, transport } = await open((fake) => {
      const real = fake.ci.bind(fake);
      fake.ci = async () => {
        const report = await real();
        const first = report.runs[0]!;
        return {
          ...report,
          runs: [
            {
              ...first,
              repo: { id: 'r', owner: 'example-org', name: 'tienda-web' },
              run: {
                ...first.run,
                branch: 'main',
                status: { state: 'completed', conclusion: 'failure' },
              },
            },
          ],
        };
      };
    }, null);
    await screen.findByRole('button', { name: 'tienda-web' });
    window.location.hash = '#/ci';
    await waitFor(() => expect(transport.calls).toContain('ci'));
    window.location.hash = '#/git';
    await user.click(await screen.findByRole('button', { name: 'tienda-web' }));
    await user.click(
      await screen.findByRole('button', { name: 'Última comprobación: con fallos' }),
    );
    expect(window.location.hash).toBe('#/ci');
  });
});
