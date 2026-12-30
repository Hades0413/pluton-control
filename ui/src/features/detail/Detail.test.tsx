// @vitest-environment jsdom
/** El detalle, el paso entre elementos, el foco, la paginación y el propietario. */
import { act, cleanup, fireEvent, screen, waitFor, within } from '@testing-library/react';
import axe from 'axe-core';
import { afterEach, describe, expect, it } from 'vitest';
import { renderApp } from '../../test/render';
import { REAL_SIZE, synthetic } from '../../test/synthetic';
import { createFakeTransport, type FakeTransport } from '../../transport/fake';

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

const ready = () => screen.findByRole('group', { name: 'Filtrar por prioridad' });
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

    await waitFor(() => expect(document.activeElement).toBe(panel()));
    expect(first!.getAttribute('aria-current')).toBe('true');
    expect(panel().textContent).toContain('1 de ');
    // Los pasos para un secreto, nunca su valor.
    expect(
      await within(panel()).findByText(/la clave se tapa antes de llegar a esta ventana/),
    ).toBeDefined();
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
    await waitFor(() => expect(document.activeElement).toBe(panel()));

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
    fireEvent.click(within(high).getByRole('button', { name: 'Repositorio' }));
    const [group] = within(high).getAllByRole('button', { expanded: false, name: /alertas/ });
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

  it('shows the runs and logs of a broken default branch', async () => {
    const view = open();
    await ready();

    fireEvent.click(rowButtons(region(/^CI rota/))[0]!);

    await waitFor(() => expect(view.transport.watching).toBe(1));
    // Dentro del panel: buscar por rol en todo el documento, a cada cambio, cuesta segundos.
    expect(await within(panel()).findByRole('region', { name: 'build and test' })).toBeDefined();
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
    expect(within(panel()).getByText('Rama principal y CI')).toBeDefined();
    await expect(problems()).resolves.toEqual([]);
  }, 30_000);

  it('opens a deployment from CI', async () => {
    open('#/ci');
    fireEvent.click(await screen.findByRole('button', { name: 'Despliegues' }));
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

  it('pages CI by repository', async () => {
    open('#/ci');
    fireEvent.click(await screen.findByRole('button', { name: /flujos? sin fallos/ }));
    const rest = screen.getByRole('list', { name: 'Sin fallos' });
    expect(rest.children).toHaveLength(25);

    fireEvent.click(
      within(rest.parentElement!).getAllByRole('button', { name: 'Siguiente' }).at(-1)!,
    );

    expect(screen.getByText(/^26–50 de /)).toBeDefined();
  });
});

describe('owner', () => {
  const select = () => screen.getByLabelText<HTMLSelectElement>('Viendo');
  const choose = (value: string) => fireEvent.change(select(), { target: { value } });

  it('narrows Today, Repos and CI, and says it is doing so', async () => {
    open();
    await ready();
    const total = screen.getByText('136 avisos abiertos en total');
    expect(total).toBeDefined();

    choose('example-org');

    const pending = Number(
      /^\d+/.exec(screen.getByText(/avisos? abiertos? en total/).textContent)![0],
    );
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
    const failing = await screen.findByRole('list', { name: 'Flujos que fallan' });
    expect([...failing.children].every((each) => each.textContent.includes('example-org/'))).toBe(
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
});
