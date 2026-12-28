// @vitest-environment jsdom
/** El detalle, el paso entre elementos, el foco, la paginación y el propietario. */
import { QueryClientProvider } from '@tanstack/react-query';
import { act, cleanup, fireEvent, render, screen, within } from '@testing-library/react';
import axe from 'axe-core';
import { I18nextProvider } from 'react-i18next';
import { afterEach, describe, expect, it } from 'vitest';
import { App } from '../../app/App';
import { createQueryClient } from '../../app/queries';
import { i18n } from '../../i18n';
import { renderApp } from '../../test/render';
import { REAL_SIZE, synthetic } from '../../test/synthetic';
import { createFakeTransport, type FakeTransport } from '../../transport/fake';
import { TransportContext, TransportError } from '../../transport/transport';
import { OwnerVisibilityContext, type OwnerVisibility } from '../owner/visibility';
import { DetailSourceContext } from './source';
import type { DetailSource } from './types';

afterEach(() => {
  cleanup();
  window.location.hash = '';
});

// La hora solo sirve para las antigüedades: ninguna comprobación depende de ella.
const data = () => synthetic({ ...REAL_SIZE, now: Math.floor(Date.now() / 1000) });

const go = (hash: string) =>
  act(() => {
    window.location.hash = hash;
    window.dispatchEvent(new HashChangeEvent('hashchange'));
  });

function open(hash = '', transport: FakeTransport = createFakeTransport(data())) {
  return renderApp(transport, hash);
}

function openWith(
  {
    source = null,
    visibility = null,
  }: { source?: DetailSource | null; visibility?: OwnerVisibility | null },
  hash = '',
) {
  const transport = createFakeTransport(data());
  window.location.hash = hash;
  render(
    <I18nextProvider i18n={i18n}>
      <QueryClientProvider client={createQueryClient()}>
        <TransportContext value={transport}>
          <DetailSourceContext value={source}>
            <OwnerVisibilityContext value={visibility}>
              <App />
            </OwnerVisibilityContext>
          </DetailSourceContext>
        </TransportContext>
      </QueryClientProvider>
    </I18nextProvider>,
  );
  return transport;
}

const ready = () => screen.findByRole('navigation', { name: 'Resumen por prioridad' });
const rowButtons = (within_: HTMLElement = screen.getByRole('main')) => [
  ...within_.querySelectorAll<HTMLButtonElement>('[data-row]'),
];
const panel = () => screen.getByRole('complementary', { name: /^(?!Detalle$)/ });
const region = (name: RegExp) => screen.getByRole('region', { name });
const press = (key: string, target: Element = document.activeElement!) =>
  fireEvent.keyDown(target, { key });
const problems = async () =>
  (
    await axe.run(document.body, { rules: { 'color-contrast': { enabled: false } } })
  ).violations.map(({ id }) => id);

describe('the detail panel', () => {
  it('opens from the row, takes the focus, and gives it back on Escape', async () => {
    open();
    await ready();
    const [first] = rowButtons(region(/^Secretos filtrados/));

    fireEvent.click(first!);

    expect(document.activeElement).toBe(panel());
    expect(first!.getAttribute('aria-current')).toBe('true');
    expect(panel().textContent).toContain('1 de ');
    // Sin adaptador de detalle: lo que ya se sabe, y los pasos para un secreto, nunca su valor.
    expect(await within(panel()).findByText(/no se enseña/)).toBeDefined();
    expect(within(panel()).getByText(/^Rota:/)).toBeDefined();

    press('Escape');

    expect(screen.queryByRole('button', { name: 'Cerrar detalle' })).toBeNull();
    expect(document.activeElement).toBe(first);
  });

  it('moves to the next and previous item with the arrows', async () => {
    open();
    await ready();
    const rows = rowButtons(region(/^Secretos filtrados/));
    fireEvent.click(rows[0]!);

    press('ArrowDown');
    expect(rows[1]!.getAttribute('aria-current')).toBe('true');
    expect(rows[0]!.getAttribute('aria-current')).toBeNull();
    press('ArrowDown');
    press('ArrowUp');
    expect(rows[1]!.getAttribute('aria-current')).toBe('true');

    // Con el foco en la fila, el foco acompaña a la selección.
    rows[1]!.focus();
    press('ArrowDown');
    expect(document.activeElement).toBe(rows[2]);
    // En un botón del panel las flechas no cambian de elemento.
    const close = screen.getByRole('button', { name: 'Cerrar detalle' });
    close.focus();
    press('ArrowDown');
    expect(rows[2]!.getAttribute('aria-current')).toBe('true');
  });

  it('follows the selection into closed groups and later pages', async () => {
    open();
    await ready();
    const high = region(/^Alertas altas/);
    const [group] = within(high).getAllByRole('button', { expanded: false });
    fireEvent.click(group!);
    const inGroup = () => rowButtons(high);
    fireEvent.click(inGroup()[24]!);

    fireEvent.click(screen.getByRole('button', { name: 'Elemento siguiente' }));

    expect(within(high).getByText(/^26–\d+ de \d+$/)).toBeDefined();
    expect(inGroup()[0]!.getAttribute('aria-current')).toBe('true');
  });

  it('closes on a second click of the same row', async () => {
    open();
    await ready();
    const [first] = rowButtons();

    fireEvent.click(first!);
    fireEvent.click(first!);

    expect(screen.queryByRole('button', { name: 'Cerrar detalle' })).toBeNull();
    expect(document.activeElement).toBe(first);
  });

  it('says so when the item is no longer there', async () => {
    const view = open();
    await ready();
    fireEvent.click(rowButtons()[0]!);

    view.transport.data.today.items.shift();
    view.transport.data.today.priorities[0]!.count -= 1;
    act(() => view.transport.emitDataChanged());

    expect(await screen.findByText(/Ya no existe o ya no está/)).toBeDefined();
  });

  it('draws what a connected source gives, as text', async () => {
    const source: DetailSource = {
      dependencyAlert: () =>
        Promise.resolve({
          state: 'ready',
          data: {
            packageName: 'example-package',
            ecosystem: 'npm',
            vulnerableRange: '< 2.0.0',
            patchedVersion: '2.0.0',
            manifestPath: 'web/package.json',
            cve: 'CVE-0000-0000',
            ghsa: null,
            cvss: 9.8,
            description: '<img src=x onerror=alert(1)> DESCRIPTION-MARK',
          },
        }),
      secret: () =>
        Promise.resolve({
          state: 'ready',
          data: {
            secretType: 'Example API key',
            locations: [{ path: 'config/example.env', line: 3, commit: 'abcdef0123' }],
            moreLocations: true,
          },
        }),
      pullRequest: () => Promise.reject(new TransportError('network')),
    };
    openWith({ source });
    await ready();
    const critical = region(/^Alertas críticas/);
    fireEvent.click(within(critical).getAllByRole('button', { expanded: false })[0]!);
    fireEvent.click(rowButtons(critical)[0]!);

    expect(await screen.findByText(/DESCRIPTION-MARK/)).toBeDefined();
    expect(panel().querySelector('img')).toBeNull();
    expect(panel().textContent).toContain(
      'Actualiza example-package a la versión 2.0.0 o posterior en web/package.json.',
    );
    expect(panel().textContent).toContain('9,8');
    await expect(problems()).resolves.toEqual([]);

    fireEvent.click(rowButtons(region(/^Secretos filtrados/))[0]!);
    expect(await screen.findByText('config/example.env:3')).toBeDefined();
    expect(screen.getByText('commit abcdef0')).toBeDefined();

    // Un fallo de la fuente se ve como error, con reintento.
    const green = region(/^PR en verde/);
    const [first] = rowButtons(green);
    fireEvent.click(first ?? within(green).getAllByRole('button', { expanded: false })[0]!);
    fireEvent.click(rowButtons(green)[0]!);
    expect(await screen.findByRole('button', { name: 'Reintentar' })).toBeDefined();
  }, 30_000);

  it.each([
    ['noPermission', /^Sin permiso: el token/],
    ['gone', /Ya no existe/],
  ] as const)('tells apart %s', async (state, message) => {
    const answer = () => Promise.resolve({ state });
    openWith({ source: { dependencyAlert: answer, secret: answer, pullRequest: answer } });
    await ready();

    fireEvent.click(rowButtons(region(/^Secretos filtrados/))[0]!);

    expect(await screen.findByText(message)).toBeDefined();
  });

  it('shows the error of the source and retries', async () => {
    let fail = true;
    const answer = () =>
      fail
        ? Promise.reject(new TransportError('network'))
        : Promise.resolve({ state: 'gone' as const });
    openWith({ source: { dependencyAlert: answer, secret: answer, pullRequest: answer } });
    await ready();
    fireEvent.click(rowButtons(region(/^Secretos filtrados/))[0]!);
    expect((await screen.findByRole('alert')).textContent).toContain('No se pudo conectar');

    fail = false;
    fireEvent.click(screen.getByRole('button', { name: 'Reintentar' }));

    expect(await screen.findByText(/Ya no existe/)).toBeDefined();
  });

  it('shows the runs and logs of a broken default branch', async () => {
    const view = open();
    await ready();

    fireEvent.click(rowButtons(region(/^CI rota/))[0]!);

    expect(await screen.findByRole('region', { name: 'build and test' })).toBeDefined();
    expect(view.transport.watching).toBe(1);
    press('Escape');
    expect(view.transport.watching).toBe(0);
  });

  it('opens a repository with what is pending on it', async () => {
    open('#/repos');
    const list = await screen.findByRole('list', { name: 'Repos' });

    fireEvent.click(rowButtons(list)[0]!);

    const pending = await within(panel()).findByRole('list', { name: 'Pendiente en «Hoy»' });
    fireEvent.click(within(pending).getAllByRole('button')[0]!);
    fireEvent.click(await screen.findByRole('button', { name: 'Volver al repositorio' }));
    expect(within(panel()).getByText('Rama principal')).toBeDefined();
    await expect(problems()).resolves.toEqual([]);
  }, 30_000);

  it('opens a deployment from CI', async () => {
    open('#/ci');
    const list = await screen.findByRole('list', { name: 'Despliegues' });

    fireEvent.click(rowButtons(list)[0]!);

    expect(panel().textContent).toContain('Entorno production');
    expect(within(panel()).getByText('Versión')).toBeDefined();
  });
});

describe('pages', () => {
  const list = () => screen.findByRole('list', { name: 'Repos' });
  const names = () =>
    rowButtons(screen.getByRole('list', { name: 'Repos' })).map((each) => each.textContent);

  it('shows the range, changes size, and moves the focus to the first row', async () => {
    open('#/repos');
    await list();
    expect(screen.getByText('1–25 de 113')).toBeDefined();

    fireEvent.click(screen.getByRole('button', { name: 'Siguiente' }));

    expect(screen.getByText('26–50 de 113')).toBeDefined();
    expect(document.activeElement).toBe(rowButtons(await list())[0]);

    fireEvent.change(screen.getByLabelText('Por página'), { target: { value: '100' } });
    expect(screen.getByText('1–100 de 113')).toBeDefined();
    expect(names()).toHaveLength(100);
  });

  it('keeps the page between screens and returns to the first on filtering or sorting', async () => {
    open('#/repos');
    await list();
    fireEvent.click(screen.getByRole('button', { name: 'Siguiente' }));
    go('#/settings');
    await screen.findByRole('button', { name: 'Conectar cuenta' });
    go('#/repos');
    await list();
    expect(screen.getByText('26–50 de 113')).toBeDefined();

    fireEvent.change(screen.getByLabelText('Orden'), { target: { value: 'name' } });
    expect(screen.getByText('1–25 de 113')).toBeDefined();

    fireEvent.click(screen.getByRole('button', { name: 'Siguiente' }));
    fireEvent.change(screen.getByLabelText('Buscar'), { target: { value: 'a' } });
    expect(await screen.findByText(/^1–25 de /)).toBeDefined();
  });

  it('pages CI and returns to the first page when showing only failures', async () => {
    open('#/ci');
    const latest = await screen.findByRole('list', { name: 'Última de cada flujo' });
    expect(latest.children).toHaveLength(25);
    fireEvent.click(screen.getByRole('button', { name: 'Siguiente' }));
    expect(screen.getByText('26–50 de 113')).toBeDefined();

    fireEvent.click(screen.getByLabelText('Solo las fallidas'));
    fireEvent.click(screen.getByLabelText('Solo las fallidas'));

    expect(screen.getByText('1–25 de 113')).toBeDefined();
  });
});

describe('owner', () => {
  const select = () => screen.getByLabelText<HTMLSelectElement>('Viendo');
  const choose = (value: string) => fireEvent.change(select(), { target: { value } });

  it('narrows Today, Repos and CI, and says it is doing so', async () => {
    open();
    await ready();
    const total = screen.getByText('136 cosas piden atención');
    expect(total).toBeDefined();

    choose('example-org');

    const pending = Number(/^\d+/.exec(screen.getByText(/cosas? piden? atención/).textContent)![0]);
    const elsewhere = Number(
      /Hay (\d+) más/.exec(screen.getByText(/en otros propietarios/).textContent)![1],
    );
    expect(pending).toBeLessThan(136);
    expect(pending + elsewhere).toBe(136);
    const counts = within(await ready())
      .getAllByRole('listitem')
      .map((each) => Number.parseInt(each.textContent, 10));
    expect(counts.reduce((sum, each) => sum + each, 0)).toBe(pending);
    expect(screen.getByText('Mostrando solo example-org.')).toBeDefined();

    go('#/repos');
    const repos = await screen.findByRole('list', { name: 'Repos' });
    expect(rowButtons(repos).every((each) => each.textContent.startsWith('example-org/'))).toBe(
      true,
    );
    expect(screen.getByText('38 de 38 repositorios')).toBeDefined();
    go('#/ci');
    const latest = await screen.findByRole('list', { name: 'Última de cada flujo' });
    expect(rowButtons(latest).every((each) => each.textContent.includes('example-org/'))).toBe(
      true,
    );
    expect(screen.getByText('Mostrando solo example-org.')).toBeDefined();
    fireEvent.click(screen.getByRole('button', { name: 'Ver todos' }));
    expect(select().value).toBe('');
  });

  it('never says all is well while filtering', async () => {
    const transport = createFakeTransport(data());
    transport.data.accounts.accounts.push({
      ...transport.data.accounts.accounts[0]!,
      id: '3',
      owner: 'example-empty',
    });
    open('', transport);
    await ready();

    choose('example-empty');

    expect(screen.getByText('Nada pendiente en lo que estás viendo.')).toBeDefined();
    expect(screen.queryByText('Todo bien.')).toBeNull();
    expect(screen.getByText('Hay 136 más en otros propietarios.')).toBeDefined();
  });

  it('is not offered with a single owner', async () => {
    const transport = createFakeTransport(data());
    transport.data.accounts.accounts.splice(1);

    open('', transport);
    await ready();

    expect(screen.queryByLabelText('Viendo')).toBeNull();
  });

  it('has no hide control until something can keep the choice', async () => {
    open('#/settings');
    await screen.findByRole('button', { name: 'Conectar cuenta' });

    await screen.findByText('example-org');
    expect(screen.queryByLabelText(/^Ocultar example/)).toBeNull();
  });

  it('leaves a hidden account out, and says which', async () => {
    openWith({
      visibility: { hidden: new Set(['2']), setHidden: () => Promise.resolve() },
    });
    await ready();

    expect(screen.getByText('Ocultos: example-org.')).toBeDefined();
    expect(screen.queryByText(/^example-org\//)).toBeNull();
    expect(screen.queryByLabelText('Viendo')).toBeNull();
  });

  it('asks to hide an account from settings', async () => {
    const asked: [string, boolean][] = [];
    openWith(
      {
        visibility: {
          hidden: new Set(),
          setHidden: (id, hidden) => {
            asked.push([id, hidden]);
            return Promise.resolve();
          },
        },
      },
      '#/settings',
    );

    fireEvent.click(await screen.findByLabelText('Ocultar example-org'));

    expect(asked).toEqual([['2', true]]);
  });
});
