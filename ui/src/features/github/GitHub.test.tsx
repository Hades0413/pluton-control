// @vitest-environment jsdom
/** «Conectar con GitHub» con el transporte falso: sin configurar, código, instalaciones, sesión y cada fallo. */
import { act, cleanup, fireEvent, screen, waitFor, within } from '@testing-library/react';
import axe from 'axe-core';
import { afterEach, describe, expect, it, vi } from 'vitest';
import es from '../../locales/es.json';
import { fakeData } from '../../test/fixtures';
import { renderApp } from '../../test/render';
import { createFakeTransport, type FakeData } from '../../transport/fake';
import type { GitHubApp } from '../../bindings/GitHubApp';
import { TransportError } from '../../transport/transport';

afterEach(() => {
  vi.useRealTimers();
  cleanup();
  window.location.hash = '';
});

const app = (session: GitHubApp['session']): GitHubApp => ({
  configured: true,
  session,
  installUrl: 'https://github.com/apps/example-app/installations/new',
});

function fake(change: Partial<FakeData> = {}) {
  return createFakeTransport({
    ...fakeData(),
    githubApp: app('none'),
    deviceCode: {
      userCode: 'ABCD-1234',
      verificationUri: 'https://github.com/login/device',
      expiresIn: 900,
    },
    githubInstallations: [
      {
        owner: 'example-new',
        ownerType: 'organization',
        allRepositories: true,
        suspended: false,
        repos: ['site'],
      },
      {
        owner: 'example-paused',
        ownerType: 'user',
        allRepositories: false,
        suspended: true,
        repos: [],
      },
    ],
    ...change,
  });
}

const click = async (name: string | RegExp) =>
  fireEvent.click(await screen.findByRole('button', { name }));

async function dialog(transport = fake()) {
  renderApp(transport, '#/settings');
  await click('Conectar cuenta');
  return transport;
}

/** GitHub no contesta hasta que la prueba quiera. */
function waiting(transport: ReturnType<typeof fake>) {
  const control = {
    fail: (() => undefined) as (code: ConstructorParameters<typeof TransportError>[0]) => void,
  };
  transport.waitGithubLogin = () =>
    new Promise((_resolve, reject) => {
      control.fail = (code) => reject(new TransportError(code));
    });
  return control;
}

describe('not configured', () => {
  it('says so in one sentence and offers the token', async () => {
    await dialog(fake({ githubApp: { configured: false, session: 'none', installUrl: null } }));

    expect(await screen.findByText(es.github.unavailable)).toBeDefined();
    expect(document.activeElement).toBe(screen.getByLabelText('Propietario'));
    expect(screen.queryByRole('button', { name: 'Conectar con GitHub' })).toBeNull();
  });
});

describe('device flow', () => {
  it('is offered first, with the token as the advanced option', async () => {
    const transport = await dialog();
    expect(await screen.findByRole('button', { name: 'Conectar con GitHub' })).toBeDefined();
    expect(transport.calls).not.toContain('startGithubLogin');
    await click('Usar un token (opción avanzada)');

    expect(screen.getByLabelText('Token')).toBeDefined();
  });

  it('shows the code, opens GitHub and cancels', async () => {
    const transport = fake();
    waiting(transport);
    await dialog(transport);
    await click('Conectar con GitHub');

    expect(await screen.findByText('ABCD-1234')).toBeDefined();
    expect(screen.getByText('El código caduca en 15:00.')).toBeDefined();
    const violations = (
      await axe.run(document.body, { rules: { 'color-contrast': { enabled: false } } })
    ).violations.map((each) => each.id);
    expect(violations).toEqual([]);
    await click(/^Abrir GitHub/);
    expect(transport.calls).toContain('openLink');

    await click('Cancelar');
    expect(transport.calls).toContain('cancelGithubLogin');
    expect(await screen.findByText(es.errors.githubAppCancelled)).toBeDefined();
  });

  it('stops asking when the dialog is closed', async () => {
    const transport = fake();
    waiting(transport);
    await dialog(transport);
    await click('Conectar con GitHub');
    await screen.findByText('ABCD-1234');
    cleanup();

    expect(transport.calls).toContain('cancelGithubLogin');
  });

  it('expires when the countdown ends', async () => {
    const transport = fake();
    waiting(transport);
    await dialog(transport);
    await screen.findByRole('button', { name: 'Conectar con GitHub' });
    vi.useFakeTimers();
    fireEvent.click(screen.getByRole('button', { name: 'Conectar con GitHub' }));
    // La cuenta atrás empieza cuando se pinta el código.
    await act(() => vi.advanceTimersByTimeAsync(0));
    expect(screen.getByText('ABCD-1234')).toBeDefined();
    await act(() => vi.advanceTimersByTimeAsync(901_000));

    expect(screen.getByText(es.errors.githubAppExpired)).toBeDefined();
    expect(screen.getByRole('button', { name: 'Pedir otro código' })).toBeDefined();
    expect(transport.calls).toContain('cancelGithubLogin');
  });

  it.each(['githubAppExpired', 'githubAppDenied', 'githubAppRejected', 'network'] as const)(
    'explains %s and offers another code',
    async (code) => {
      const transport = fake();
      const control = waiting(transport);
      await dialog(transport);
      await click('Conectar con GitHub');
      await screen.findByText('ABCD-1234');
      act(() => control.fail(code));

      expect(await screen.findByText(es.errors[code])).toBeDefined();
      expect(screen.getByRole('button', { name: 'Pedir otro código' })).toBeDefined();
    },
  );

  it('explains that there is no network when asking for the code', async () => {
    const transport = fake();
    transport.failures.startGithubLogin = 'network';
    await dialog(transport);
    await click('Conectar con GitHub');

    expect(await screen.findByText(es.errors.network)).toBeDefined();
  });

  it('then lists where it is installed and connects each owner', async () => {
    const transport = await dialog();
    await click('Conectar con GitHub');

    await click('Conectar example-new');
    expect(await screen.findByText(/Cuenta .* conectada/)).toBeDefined();
    expect(transport.calls).toContain('connectWithGithub');
    expect(screen.getByText(es.github.installations.suspendedHelp)).toBeDefined();
    expect(screen.queryByRole('button', { name: /example-paused/ })).toBeNull();
    expect(screen.getByRole('button', { name: /^Instalar en otra cuenta/ })).toBeDefined();
  });

  it('says when it is not installed anywhere', async () => {
    await dialog(fake({ githubApp: app('active'), githubInstallations: [] }));
    await click('Conectar con GitHub');

    expect(await screen.findByText(es.github.installations.none)).toBeDefined();
  });

  it('offers to sign in again if the session no longer works', async () => {
    const transport = fake({ githubApp: app('active') });
    transport.failures.githubInstallations = 'missingToken';
    await dialog(transport);
    await click('Conectar con GitHub');

    expect(await screen.findByRole('button', { name: 'Volver a entrar con GitHub' })).toBeDefined();
  });
});

describe('session', () => {
  it('signs out explaining that the authorization remains on GitHub', async () => {
    const transport = fake({ githubApp: app('active') });
    renderApp(transport, '#/settings');
    await click('Cerrar sesión de GitHub');
    const confirm = screen.getByRole('dialog');
    expect(confirm.textContent).toContain('En GitHub la autorización sigue');
    expect(transport.calls).not.toContain('signOutGithub');
    fireEvent.click(within(confirm).getByRole('button', { name: 'Cerrar sesión de GitHub' }));

    await click(/^Quitar la autorización en GitHub/);
    await waitFor(() => expect(transport.calls).toContain('openLink'));
  });

  it('says when it expired and offers to sign in again', async () => {
    renderApp(fake({ githubApp: app('expired') }), '#/settings');

    expect(await screen.findByText(es.github.session.expired)).toBeDefined();
    await click('Volver a entrar con GitHub');
    expect(await screen.findByRole('dialog', { name: 'Conectar cuenta' })).toBeDefined();
  });
});
