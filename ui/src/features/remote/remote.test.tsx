// @vitest-environment jsdom
/** Actuar en GitHub: nada sale sin confirmarlo, y lo que sale lleva justo lo que se veía. */
import { act, cleanup, fireEvent, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { InboxItem } from '../../bindings/InboxItem';
import type { RemotePowers } from '../../bindings/RemotePowers';
import { accessibilityProblems } from '../../test/axe';
import { pullDetail } from '../../test/details';
import { fakeData } from '../../test/fixtures';
import { renderApp } from '../../test/render';
import { REAL_SIZE, synthetic } from '../../test/synthetic';
import { createFakeTransport, type FakeData } from '../../transport/fake';
import { gitSample } from '../../transport/git-samples';

afterEach(() => {
  cleanup();
  window.location.hash = '';
  window.sessionStorage.clear();
});

const NOW = Math.floor(Date.now() / 1000);

async function openPull(change: (data: FakeData) => void = () => undefined) {
  const data = synthetic({ ...REAL_SIZE, now: NOW });
  data.pullRequest = pullDetail(NOW);
  data.pullRequest.draft = false;
  data.pullRequest.mergeable = 'yes';
  data.pullRequest.mergeState = 'clean';
  const { repo, number, title, url } = data.pullRequest;
  const item: InboxItem = {
    kind: 'greenPullRequest',
    key: 'pull-1',
    repo,
    number,
    title,
    url,
    createdAt: NOW - 3600,
  };
  data.today.items = [item];
  data.today.priorities = data.today.priorities.map((each) => ({
    ...each,
    count: each.priority === 'greenPullRequest' ? 1 : 0,
  }));
  change(data);
  const transport = createFakeTransport(data);
  const user = userEvent.setup();
  renderApp(transport);
  await user.click(await screen.findByRole('button', { name: new RegExp(title) }));
  const actions = await screen.findByRole('group', { name: 'Acciones en GitHub' });
  return { transport, user, actions, pull: data.pullRequest };
}

describe('a pull request', () => {
  it('is merged only after confirming, with the commit that was seen', async () => {
    const { transport, user, actions, pull } = await openPull();
    await user.click(within(actions).getByRole('button', { name: 'Fusionar…' }));
    const dialog = await screen.findByRole('dialog', { name: `Fusionar #${pull.number}` });
    expect(transport.data.acted).toBeUndefined();
    expect(await accessibilityProblems()).toEqual([]);
    // Solo los métodos que admite el repositorio.
    const method = within(dialog).getByRole('combobox', { name: 'Cómo se fusiona' });
    expect(within(method).getAllByRole('option')).toHaveLength(2);
    await user.selectOptions(method, 'merge');
    await user.click(
      within(dialog).getByRole('button', { name: `Fusionar en ${pull.baseBranch}` }),
    );
    expect(await screen.findByText('Fusionado.')).toBeDefined();
    expect(transport.data.acted).toEqual([
      {
        repoId: pull.repo.id,
        action: {
          kind: 'merge',
          number: pull.number,
          method: 'merge',
          head: pull.headSha,
          base: pull.baseBranch,
        },
      },
    ]);
  }, 60_000);

  it('cannot be merged while GitHub sees something in the way', async () => {
    const { actions } = await openPull((data) => {
      data.pullRequest!.mergeState = 'unstable';
    });
    const merge = within(actions).getByRole<HTMLButtonElement>('button', { name: 'Fusionar…' });
    expect(merge.disabled).toBe(true);
    expect(
      within(actions).getByRole<HTMLButtonElement>('button', { name: 'Cerrar…' }).disabled,
    ).toBe(false);
  }, 60_000);

  it('asks for changes only with a reason', async () => {
    const { transport, user, actions, pull } = await openPull();
    await user.click(within(actions).getByRole('button', { name: 'Responder…' }));
    const dialog = await screen.findByRole('dialog');
    await user.click(within(dialog).getByRole('radio', { name: 'Pedir cambios' }));
    const send = within(dialog).getByRole<HTMLButtonElement>('button', { name: 'Pedir cambios' });
    expect(send.disabled).toBe(true);
    await user.type(within(dialog).getByRole('textbox', { name: 'Comentario' }), 'Faltan pruebas');
    await user.click(send);
    await screen.findByText('Cambios pedidos.');
    expect(transport.data.acted?.[0]?.action).toEqual({
      kind: 'requestChanges',
      number: pull.number,
      body: 'Faltan pruebas',
      head: pull.headSha,
    });
  }, 60_000);

  it('keeps the dialog open and says so when it is not known whether it was done', async () => {
    const { transport, user, actions } = await openPull();
    transport.failures.actOnGithub = 'remoteUncertain';
    await user.click(within(actions).getByRole('button', { name: 'Cerrar…' }));
    const dialog = await screen.findByRole('dialog');
    await user.click(within(dialog).getByRole('button', { name: 'Cerrar sin fusionar' }));
    expect((await within(dialog).findByRole('alert')).textContent).toContain('no se sabe si');
    expect(transport.calls.filter((call) => call === 'actOnGithub')).toHaveLength(1);
    // Repetirlo a ciegas podría hacerlo dos veces.
    expect(within(dialog).queryByRole('button', { name: 'Cerrar sin fusionar' })).toBeNull();
  }, 60_000);

  it('is not merged if it changes with the dialog open, and what was written stays', async () => {
    const { transport, user, actions, pull } = await openPull();
    await user.click(within(actions).getByRole('button', { name: 'Responder…' }));
    const dialog = await screen.findByRole('dialog');
    await user.type(within(dialog).getByRole('textbox'), 'Bien');
    expect(dialog.textContent).toContain(pull.headSha.slice(0, 7));
    transport.data.pullRequest = { ...pull, headSha: 'f'.repeat(40) };
    // Falla el primer intento: al releerlo, ya no es lo que se veía.
    transport.failures.actOnGithub = 'network';
    await user.click(within(dialog).getByRole('button', { name: 'Aprobar' }));
    await within(dialog).findByText(/Ha cambiado/);
    delete transport.failures.actOnGithub;
    expect(within(dialog).queryByRole('button', { name: 'Aprobar' })).toBeNull();
    // Un comentario no depende del commit.
    await user.click(within(dialog).getByRole('radio', { name: 'Solo comentar' }));
    await user.click(within(dialog).getByRole('button', { name: 'Comentar' }));
    await waitFor(() =>
      expect(transport.data.acted?.[0]?.action).toEqual({
        kind: 'comment',
        number: pull.number,
        body: 'Bien',
      }),
    );
  }, 60_000);

  it('keeps what is being written although the pull request leaves the list', async () => {
    const { transport, user, actions } = await openPull();
    await user.click(within(actions).getByRole('button', { name: 'Responder…' }));
    const dialog = await screen.findByRole('dialog');
    await user.type(within(dialog).getByRole('textbox'), 'A medias');
    transport.data.today.items = [];
    transport.emitDataChanged();
    await waitFor(() =>
      expect(screen.queryByRole('button', { name: /^Ver la? primer/ })).toBeNull(),
    );
    expect(within(dialog).getByRole<HTMLTextAreaElement>('textbox').value).toBe('A medias');
    expect(dialog.isConnected).toBe(true);
  }, 60_000);

  it('cannot be left half way while it is being sent', async () => {
    const { transport, user, actions } = await openPull();
    let answer = () => undefined as void;
    const sent = vi.spyOn(transport, 'actOnGithub').mockImplementation(
      () =>
        new Promise((resolve) => {
          answer = () => resolve({ created: null });
        }),
    );
    await user.click(within(actions).getByRole('button', { name: 'Cerrar…' }));
    const dialog = await screen.findByRole<HTMLDialogElement>('dialog');
    await user.click(within(dialog).getByRole('button', { name: 'Cerrar sin fusionar' }));
    const cancel = within(dialog).getByRole<HTMLButtonElement>('button', { name: 'Cancelar' });
    expect(cancel.disabled).toBe(true);
    dialog.close();
    fireEvent(dialog, new Event('close'));
    expect(dialog.open).toBe(true);
    expect(sent).toHaveBeenCalledTimes(1);
    act(() => answer());
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
  }, 60_000);

  it.each<[string, RemotePowers, RegExp]>([
    [
      'a token that only reads',
      { token: 'no', push: true, methods: ['merge'], labelLocked: false },
      /solo lee/,
    ],
    [
      'no write access',
      { token: 'yes', push: false, methods: ['merge'], labelLocked: false },
      /permiso de escritura/,
    ],
    [
      'a client label',
      { token: 'yes', push: true, methods: ['merge'], labelLocked: true },
      /de cliente/,
    ],
  ])(
    'explains why not with %s',
    async (_, powers, why) => {
      const { actions } = await openPull((data) => {
        data.powers = powers;
      });
      expect(screen.getByText(why)).toBeDefined();
      expect(
        within(actions).getByRole<HTMLButtonElement>('button', { name: 'Fusionar…' }).disabled,
      ).toBe(true);
    },
    60_000,
  );
});

describe('a run', () => {
  it('that failed can be run again, and is looked at once more', async () => {
    const data = fakeData();
    data.runUpdates = data.runUpdates.slice(0, 1);
    const [update] = data.runUpdates;
    if (update?.kind !== 'detail') {
      throw new Error('no detail');
    }
    update.detail.finished = true;
    update.detail.run.status = { state: 'completed', conclusion: 'failure' };
    const transport = createFakeTransport(data);
    const user = userEvent.setup();
    renderApp(transport, '#/ci');
    await user.click(await screen.findByRole('button', { name: /example-user\/alpha/ }));
    await user.click(await screen.findByRole('button', { name: 'Relanzar lo fallido…' }));
    const dialog = await screen.findByRole('dialog');
    const watched = () => transport.calls.filter((call) => call === 'watchRun').length;
    const before = watched();
    await user.click(within(dialog).getByRole('button', { name: 'Relanzar lo fallido' }));
    await screen.findByText(/^Relanzada\./);
    expect(transport.data.acted?.[0]?.action).toEqual({
      kind: 'rerun',
      runId: update.detail.run.id,
      onlyFailed: true,
    });
    await waitFor(() => expect(watched()).toBe(before + 1), { timeout: 8000 });
  }, 60_000);
});

describe('a new pull request', () => {
  it('is created from the branch of a connected repository', async () => {
    const data: FakeData = { ...fakeData(), git: gitSample('normal') };
    const mine = data.repos.repos[0]!.repo;
    mine.owner = 'example-org';
    mine.name = 'tienda-web';
    const transport = createFakeTransport(data);
    const user = userEvent.setup();
    renderApp(transport, '#/git');
    await user.click(await screen.findByRole('button', { name: 'tienda-web' }));
    await screen.findByRole('list', { name: 'Historial de commits' });
    await user.click(screen.getByRole('button', { name: 'Pedir fusión…' }));
    const dialog = await screen.findByRole('dialog', { name: /^Pedir fusión de/ });
    await user.selectOptions(
      within(dialog).getByRole('combobox', { name: 'Fusionar en' }),
      'funcion/cupones-de-descuento',
    );
    await user.click(await within(dialog).findByRole('button', { name: 'Crear aquí' }));
    await user.type(await within(dialog).findByRole('textbox', { name: 'Título' }), 'Cupones');
    await user.click(within(dialog).getByRole('checkbox', { name: 'Crear como borrador' }));
    await user.click(within(dialog).getByRole('button', { name: /^Crear hacia/ }));
    expect(await screen.findByText(/Pull request #12 creado/)).toBeDefined();
    expect(transport.data.acted).toEqual([
      {
        repoId: mine.id,
        action: {
          kind: 'create',
          title: 'Cupones',
          body: '',
          head: 'main',
          base: 'funcion/cupones-de-descuento',
          commit: expect.stringMatching(/^[0-9a-f]{40}$/) as string,
          draft: true,
        },
      },
    ]);
  }, 60_000);
});

describe('a branch that is not on GitHub as it is here', () => {
  it('is pushed before creating anything', async () => {
    const data: FakeData = { ...fakeData(), git: gitSample('normal') };
    const mine = data.repos.repos[0]!.repo;
    mine.owner = 'example-org';
    mine.name = 'tienda-web';
    const transport = createFakeTransport(data);
    const real = transport.pullPreview.bind(transport);
    transport.pullPreview = async (id, base) => {
      const found = await real(id, base);
      return { ...found, target: { ...found.target!, inSync: false } };
    };
    const user = userEvent.setup();
    renderApp(transport, '#/git');
    await user.click(await screen.findByRole('button', { name: 'tienda-web' }));
    await screen.findByRole('list', { name: 'Historial de commits' });
    await user.click(screen.getByRole('button', { name: 'Pedir fusión…' }));
    const dialog = await screen.findByRole('dialog', { name: /^Pedir fusión de/ });
    await user.selectOptions(
      within(dialog).getByRole('combobox', { name: 'Fusionar en' }),
      'funcion/cupones-de-descuento',
    );
    await within(dialog).findByText(/no es lo que hay en GitHub/);
    expect(within(dialog).queryByRole('button', { name: 'Crear aquí' })).toBeNull();
  }, 60_000);
});

describe('one token for everything', () => {
  it('offers the other owners it reaches after connecting the first', async () => {
    const data = fakeData();
    data.tokenOwners = ['example-team'];
    const transport = createFakeTransport(data);
    const user = userEvent.setup();
    renderApp(transport, '#/settings');
    await user.click(await screen.findByRole('button', { name: 'Conectar cuenta' }));
    const dialog = await screen.findByRole('dialog');
    await user.type(await within(dialog).findByLabelText('Propietario'), 'example-user');
    await user.type(within(dialog).getByLabelText('Token'), 'example');
    await user.click(within(dialog).getByRole('button', { name: 'Conectar' }));
    await user.click(await screen.findByRole('button', { name: 'Conectar example-team' }));
    expect(await screen.findByRole('button', { name: 'example-team conectada' })).toBeDefined();
    expect(transport.calls).toContain('connectSameToken');
  }, 60_000);

  it('keeps what was done in Settings', async () => {
    const data = fakeData();
    data.remoteHistory = [
      {
        id: '1',
        at: NOW - 60,
        owner: 'example-org',
        repo: 'project',
        kind: 'merge',
        target: '7',
        outcome: 'uncertain',
      },
    ];
    renderApp(createFakeTransport(data), '#/settings');
    const list = await screen.findByRole('list', { name: 'Lo hecho en GitHub' });
    expect(list.textContent).toContain('Fusionar');
    expect(list.textContent).toContain('#7');
    expect(list.textContent).toContain('Sin confirmar');
  }, 60_000);
});
