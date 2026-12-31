// @vitest-environment jsdom
import { cleanup, fireEvent, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { GitAction } from '../../../bindings/GitAction';
import type { GitDependencyReport } from '../../../bindings/GitDependencyReport';
import { accessibilityProblems } from '../../../test/axe';
import { fakeData } from '../../../test/fixtures';
import { renderApp } from '../../../test/render';
import { createFakeTransport } from '../../../transport/fake';
import { fakeDependencies } from '../../../transport/git-fake-review';
import { gitSample } from '../../../transport/git-samples';
import { TransportError } from '../../../transport/transport';
import { byPackage, updates } from './model';

afterEach(() => {
  cleanup();
  window.location.hash = '';
});

interface Options {
  always?: boolean;
  /** Git responde que lo que se sube lleva claves mientras no se permitan. */
  secrets?: boolean | string;
  report?: () => Promise<GitDependencyReport>;
}

async function open({ always = false, secrets = false, report }: Options = {}) {
  const data = { ...fakeData(), git: gitSample() };
  data.settings.preferences.interface.reviewDependencies = always;
  // Sin nada por bajar: si no, el remoto rechaza la subida de pega.
  for (const repo of data.git.repos) {
    for (const branch of repo.state.branches) {
      branch.behind = 0;
    }
  }
  const transport = createFakeTransport(data);
  const actions: GitAction[] = [];
  const gitAct = transport.gitAct.bind(transport);
  transport.gitAct = async (id, action) => {
    actions.push(action);
    const pushes = action.kind === 'push' || action.kind === 'pushTag';
    if (secrets && pushes && !action.allowSecrets) {
      const state = (await transport.gitState(id)).state!;
      return {
        kind: 'failed',
        problem: 'secrets',
        output: typeof secrets === 'string' ? secrets : 'src/pagos/cliente.ts',
        state,
      };
    }
    return gitAct(id, action);
  };
  let asked = 0;
  const check = transport.checkDependencies.bind(transport);
  transport.checkDependencies = (id) => {
    asked += 1;
    return report ? report() : check(id);
  };
  const user = userEvent.setup();
  renderApp(transport, '#/git');
  await user.click(await screen.findByRole('button', { name: 'tienda-web' }));
  await screen.findByRole('list', { name: 'Historial de commits' });
  return { user, transport, actions, asked: () => asked };
}

const button = (name: string | RegExp) => screen.getByRole('button', { name });
const view = () => screen.findByRole('region', { name: 'Revisión de seguridad' });
const status = () =>
  screen
    .getAllByRole('status')
    .map((each) => each.textContent)
    .join(' ');
const pushes = (actions: GitAction[]) => actions.filter((action) => action.kind === 'push');

describe('security review', () => {
  it('sums up what to fix, never asking about dependencies on its own', async () => {
    const { user, asked } = await open();
    await user.click(button('Revisar'));
    const review = await view();

    expect(await within(review).findByText('Hay 3 cosas que arreglar antes de subir')).toBeTruthy();
    expect(within(review).getByText('Se han mirado 2 commits sin subir.')).toBeTruthy();
    expect(within(review).getByText('Las dependencias todavía no se han comprobado.')).toBeTruthy();
    expect(within(review).getByText(/sin tu cuenta/)).toBeTruthy();
    expect(asked()).toBe(0);
    expect(await accessibilityProblems(review)).toEqual([]);

    await user.click(within(review).getByRole('button', { name: /en 499 paquetes/ }));
    expect(await within(review).findByText('4.17.15 → 4.17.21')).toBeTruthy();
    expect(within(review).getByText('pnpm update ejemplo-plantillas')).toBeTruthy();
    expect(within(review).getByText('cargo update -p ejemplo-tiempo')).toBeTruthy();
    expect(within(review).getByText(/Aún no hay una versión/)).toBeTruthy();
    expect(within(review).getByText('Hay 4 cosas que arreglar antes de subir')).toBeTruthy();
    expect(asked()).toBe(1);
    expect(await accessibilityProblems(review)).toEqual([]);
  }, 30_000);

  it('checks the whole repository and opens a file from a finding', async () => {
    const { user } = await open();
    await user.click(button('Revisar'));
    const review = await view();
    await user.selectOptions(
      await within(review).findByRole('combobox', { name: 'Mirar' }),
      'Todo el repositorio',
    );
    const flows = await within(review).findByRole('region', { name: /Flujos de GitHub/ });
    expect(await within(flows).findByText('ejemplo/accion@v2')).toBeTruthy();

    await user.click(
      within(review).getByRole('button', { name: 'src/pagos/cliente.ts, línea 12' }),
    );
    expect(await screen.findByRole('heading', { name: 'src/pagos/cliente.ts' })).toBeTruthy();
    await user.keyboard('{Escape}');
    expect(await view()).toBeTruthy();
    await user.keyboard('{Escape}');
    expect(screen.queryByRole('region', { name: 'Revisión de seguridad' })).toBeNull();
  }, 30_000);

  it('finds risky code, and with the pushed history the keys that were already uploaded', async () => {
    const { user } = await open();
    await user.click(button('Revisar'));
    const review = await view();
    const scope = await within(review).findByRole('combobox', { name: 'Mirar' });
    const code = await within(review).findByRole('region', { name: 'Código y contenedores' });
    expect(within(code).getByText('En lo mirado no se han visto patrones de riesgo.')).toBeTruthy();
    expect(within(review).queryByRole('region', { name: 'Ya subido alguna vez' })).toBeNull();

    await user.selectOptions(scope, 'Todo y el historial subido');
    const pushed = await within(review).findByRole('region', { name: 'Ya subido alguna vez' });
    expect(within(pushed).getByText('Clave que ya se subió')).toBeTruthy();
    // Reescribir lo de aquí no la recupera: no se ofrece.
    expect(within(pushed).queryByRole('button', { name: /rebase/ })).toBeNull();
    const risky = within(review).getByRole('region', { name: 'Código y contenedores' });
    expect(within(risky).getByText('Datos dentro de una consulta o una orden')).toBeTruthy();
    expect(within(risky).getByText('Contraseña escrita a mano')).toBeTruthy();
    expect(within(review).getByText(/Se han mirado 128 commits, también/)).toBeTruthy();
    expect(await accessibilityProblems(review)).toEqual([]);
  }, 30_000);

  it('offers the rebase for every key in an unpushed commit', async () => {
    const { user, transport } = await open();
    await user.click(button('Revisar'));
    const review = await view();
    const offered = await within(review).findAllByRole('button', {
      name: 'Ordenar commits desde ahí (rebase)',
    });
    expect(offered).toHaveLength(3);
    await user.click(offered[1]!);
    expect(await screen.findByRole('region', { name: /rebase/i })).toBeTruthy();
    expect(transport.calls).toContain('localCommit');
  });

  it('stops a push with keys and asks before pushing anyway', async () => {
    const { user, actions } = await open({ secrets: true });
    await user.click(button(/^Subir \(push\)/));
    const review = await view();
    expect(within(review).getByText(/La subida está parada: parece que lleva claves/)).toBeTruthy();
    expect(screen.queryByRole('alert')).toBeNull();

    await user.click(await within(review).findByRole('button', { name: 'Arreglarlo' }));
    await user.click(within(review).getByRole('button', { name: 'Subir igualmente' }));
    const dialog = await screen.findByRole('dialog', { name: 'Subir igualmente' });
    expect(pushes(actions)).toHaveLength(1);
    await user.click(within(dialog).getByRole('button', { name: 'Subir igualmente' }));
    await screen.findByText('Subido.');
    expect(pushes(actions)[1]).toEqual({
      kind: 'push',
      replace: false,
      anyKey: false,
      allowSecrets: true,
    });
  }, 30_000);

  it('stops a tag that could not be fully checked, and pushes that same tag anyway', async () => {
    const { user, actions } = await open({ secrets: '…' });
    const toggle = button(/^Etiquetas/);
    if (toggle.getAttribute('aria-expanded') !== 'true') {
      await user.click(toggle);
    }
    await user.click(screen.getAllByRole('button', { name: /^Acciones de (la etiqueta )?v/ })[0]!);
    await user.click(screen.getByRole('menuitem', { name: 'Subir etiqueta' }));
    const review = await view();
    expect(within(review).getByText(/no se ha podido mirar todo/)).toBeTruthy();
    await user.click(within(review).getByRole('button', { name: 'Subir igualmente' }));
    const dialog = await screen.findByRole('dialog', { name: 'Subir igualmente' });
    await user.click(within(dialog).getByRole('button', { name: 'Subir igualmente' }));
    await screen.findByText('Etiqueta subida.');
    const [first, second] = actions;
    expect(first).toMatchObject({ kind: 'pushTag', allowSecrets: false });
    expect(second).toEqual({ ...first, allowSecrets: true });
  }, 30_000);

  it('does not ask about dependencies when pushing without the preference', async () => {
    const { user, asked } = await open();
    await user.click(button(/^Subir \(push\)/));
    await screen.findByText('Subido.');
    expect(asked()).toBe(0);
  });

  it('holds the push for serious dependencies when the preference is on', async () => {
    const { user, actions, asked } = await open({ always: true });
    await user.click(button(/^Subir \(push\)/));
    const review = await view();
    expect(await within(review).findByText('4.17.15 → 4.17.21')).toBeTruthy();
    expect(pushes(actions)).toHaveLength(0);

    await user.click(within(review).getByRole('button', { name: 'Subir igualmente' }));
    const dialog = await screen.findByRole('dialog', { name: 'Subir igualmente' });
    await user.click(within(dialog).getByRole('button', { name: 'Subir igualmente' }));
    await screen.findByText('Subido.');
    expect(pushes(actions)).toEqual([
      { kind: 'push', replace: false, anyKey: false, allowSecrets: false },
    ]);
    expect(asked()).toBe(1);
  }, 30_000);

  it('pushes and says so when dependencies cannot be checked', async () => {
    const { user, actions } = await open({
      always: true,
      report: () => Promise.reject(new TransportError('internal')),
    });
    await user.click(button(/^Subir \(push\)/));
    await screen.findByText('Subido.');
    expect(status()).toContain('No se han podido comprobar las dependencias.');
    expect(pushes(actions)).toHaveLength(1);
  });

  it('does not wait for the answer about dependencies for ever', async () => {
    const { actions } = await open({ always: true, report: () => new Promise(() => {}) });
    vi.useFakeTimers({ shouldAdvanceTime: true });
    try {
      fireEvent.click(button(/^Subir \(push\)/));
      await vi.advanceTimersByTimeAsync(19_000);
      expect(pushes(actions)).toHaveLength(0);
      await vi.advanceTimersByTimeAsync(1_500);
    } finally {
      vi.useRealTimers();
    }
    await screen.findByText('Subido.');
    expect(status()).toContain('No se han podido comprobar las dependencias.');
  });

  it('says it too when only part of them could be checked', async () => {
    const { user } = await open({
      always: true,
      report: () =>
        Promise.resolve({ ...fakeDependencies(), vulnerabilities: [], complete: false }),
    });
    await user.click(button(/^Subir \(push\)/));
    await screen.findByText('Subido.');
    expect(status()).toContain('No se han podido comprobar las dependencias.');
  });
});

describe('update commands', () => {
  const one = (patch: object) =>
    byPackage([{ ...fakeDependencies().vulnerabilities[0]!, ...patch }])[0]!;

  it('follows the lock file and its folder', () => {
    expect(updates(one({ paths: ['web/yarn.lock'] }))).toEqual([
      { command: 'yarn upgrade ejemplo-plantillas', folder: 'web' },
    ]);
    expect(updates(one({ ecosystem: 'go', paths: ['go.sum'] }))[0]!.command).toBe(
      'go get ejemplo-plantillas@v4.17.21',
    );
  });

  it('gives no command for a harmful package or a suspicious name', () => {
    expect(updates(one({ malware: true }))).toEqual([]);
    expect(updates(one({ package: 'x; rm -rf ~' }))).toEqual([]);
    expect(updates(one({ package: '--global' }))).toEqual([]);
    expect(updates(one({ fixed: '1.0 && curl' }))).toEqual([]);
  });
});

describe('reviewing every repository', () => {
  it('ranks them, skips the broken ones and opens the review of the chosen one', async () => {
    const transport = createFakeTransport({ ...fakeData(), git: gitSample() });
    const looked: string[] = [];
    const reviewRepo = transport.reviewRepo.bind(transport);
    transport.reviewRepo = async (id, scope) => {
      looked.push(scope);
      const review = await reviewRepo(id, scope);
      return looked.length === 1 ? { ...review, findings: [] } : review;
    };
    const user = userEvent.setup();
    renderApp(transport, '#/git');
    await user.click(await screen.findByRole('button', { name: 'Revisar seguridad' }));

    const panel = await screen.findByRole('region', { name: 'Seguridad de tus repositorios' });
    // De los cuatro, uno tiene la carpeta perdida.
    expect(await within(panel).findByText('3 repositorios mirados.')).toBeTruthy();
    expect(looked).toEqual(['all', 'all', 'all']);
    expect(within(panel).getByText('En 1 repositorio no se ha visto nada.')).toBeTruthy();
    const rows = within(panel).getAllByRole('listitem');
    expect(rows).toHaveLength(2);
    expect(rows[0]!.textContent).toContain('2 críticos');
    expect(await accessibilityProblems(panel)).toEqual([]);

    // El resumen lleva nombres y números, nunca lo encontrado.
    await user.click(within(panel).getByRole('button', { name: 'Copiar resumen' }));
    const copied = await navigator.clipboard.readText();
    expect(copied.split('\n').filter((line) => line.startsWith('- '))).toHaveLength(3);
    expect(copied).toContain('Las dependencias se comprueban dentro');
    expect(copied).toContain('- tienda-web: 2 críticos');

    // Cerrado el resumen, cada fila sigue diciendo lo suyo.
    await user.click(within(panel).getByRole('button', { name: 'Cerrar' }));
    expect(screen.queryByRole('region', { name: 'Seguridad de tus repositorios' })).toBeNull();
    expect(screen.getAllByText(/^\d+ riesgos?$/)).toHaveLength(2);

    await user.click(
      screen.getByRole('button', { name: /riesgos? en tienda-web: abrir su revisión/ }),
    );
    const review = await view();
    const scope = within(review).getByRole<HTMLSelectElement>('combobox', { name: 'Mirar' });
    expect(scope.value).toBe('all');
    await user.keyboard('{Escape}');
    expect(screen.queryByRole('region', { name: 'Revisión de seguridad' })).toBeNull();
  }, 30_000);

  it('stops at once and keeps what it had seen', async () => {
    const transport = createFakeTransport({ ...fakeData(), git: gitSample() });
    const reviewRepo = transport.reviewRepo.bind(transport);
    let release = () => {};
    let looked = 0;
    transport.reviewRepo = async (id, scope) => {
      looked += 1;
      if (looked === 2) {
        await new Promise<void>((resolve) => (release = resolve));
      }
      return reviewRepo(id, scope);
    };
    const user = userEvent.setup();
    renderApp(transport, '#/git');
    await user.click(await screen.findByRole('button', { name: 'Revisar seguridad' }));
    const panel = await screen.findByRole('region', { name: 'Seguridad de tus repositorios' });
    await within(panel).findByText(/^Mirando 2 de 3/);
    await user.click(within(panel).getByRole('button', { name: 'Cancelar' }));
    expect(within(panel).getByText('1 repositorio mirado. Cancelado.')).toBeTruthy();

    // Otra revisión espera a que acabe lo que se estaba leyendo.
    await user.click(screen.getByRole('button', { name: 'Revisar seguridad' }));
    expect(looked).toBe(2);
    release();
    expect(await within(panel).findByText('3 repositorios mirados.')).toBeTruthy();
    expect(looked).toBe(5);
  }, 30_000);
});
