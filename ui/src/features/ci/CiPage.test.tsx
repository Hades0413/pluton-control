// @vitest-environment jsdom
import { act, cleanup, fireEvent, screen, waitFor, within } from '@testing-library/react';
import axe from 'axe-core';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { renderApp } from '../../test/render';
import { REAL_SIZE, synthetic } from '../../test/synthetic';
import { createFakeTransport } from '../../transport/fake';
import { SETTLE_MS } from '../detail/remote';

afterEach(() => {
  cleanup();
  vi.useRealTimers();
  window.location.hash = '';
});

const open = () =>
  renderApp(
    createFakeTransport(synthetic({ ...REAL_SIZE, now: Math.floor(Date.now() / 1000) })),
    '#/ci',
  );

const running = () => screen.findByRole('list', { name: 'En marcha y en cola' });
const rows = async () => within(await running()).getAllByRole('button');

describe('runs', () => {
  it('shows running ones first with all the specification asks for', async () => {
    open();

    const list = await running();

    const items = [...list.children].map((each) => each.textContent ?? '');
    expect(items).toHaveLength(3);
    expect(items[2]).toContain('En cola');
    const text = items.join('\n');
    for (const part of [
      'example-user/',
      'main',
      'a1b2c3d',
      'lanzada por example-dev',
      'Runner propio: example-runner',
      'Runner de GitHub: GitHub Actions 7',
      'paso 3 de 4: Run tests',
      'lleva ',
      'estimado 5 min',
      'más que lo estimado',
      'sin historial para estimar',
      'Más de 20 min',
    ]) {
      expect(text).toContain(part);
    }
  });

  it('advances the elapsed time alone, touching nothing else, and warns at 20 minutes', async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    const view = open();
    const { data } = view.transport;
    const [first] = data.ci.runs;
    // Con margen: el reloj también avanza mientras se dibuja la pantalla.
    first!.run.elapsedSecs = 1190;
    first!.run.longRunning = false;
    // Sin pasar lo estimado, que es cuando hay barra.
    first!.run.estimatedSecs = 3600;
    first!.run.longRunningAfter = data.ci.data.generatedAt + 11;
    const [row] = [...(await running()).children];
    expect(row!.textContent).toContain('lleva 19 min');
    expect(row!.textContent).not.toContain('Más de 20 min');
    const touched: Node[] = [];
    const observer = new MutationObserver((records) =>
      touched.push(...records.map((record) => record.target)),
    );
    observer.observe(screen.getByRole('main'), {
      subtree: true,
      childList: true,
      characterData: true,
      attributes: true,
    });

    await act(() => vi.advanceTimersByTimeAsync(12_000));

    expect(row!.textContent).toContain('lleva 20 min');
    expect(row!.textContent).toContain('Más de 20 min');
    const timings = [...document.querySelectorAll('progress')].map((each) => each.parentElement!);
    expect(touched.length).toBeGreaterThan(0);
    const outside = touched.filter((node) => {
      const element = node instanceof Element ? node : node.parentElement;
      // La cola no tiene barra: su párrafo es el de «lleva».
      return !element?.closest('p')?.textContent?.startsWith('lleva ');
    });
    expect(timings.length).toBeGreaterThan(0);
    expect(outside).toEqual([]);
    observer.disconnect();
  });

  it('opens the detail taking the focus, and gives it back on Escape', async () => {
    const view = open();
    const [toggle] = await rows();
    const first = view.transport.data.ci.runs[0]!.run.workflow;

    fireEvent.click(toggle!);

    const panel = screen.getByRole('complementary', { name: first });
    expect(document.activeElement).toBe(panel);
    expect(await within(panel).findByRole('region', { name: 'build and test' })).toBeDefined();
    expect(view.transport.watching).toBe(1);
    const { violations } = await axe.run(document.body, {
      rules: { 'color-contrast': { enabled: false } },
    });
    expect(violations.map(({ id }) => id)).toEqual([]);

    fireEvent.keyDown(panel, { key: 'Escape' });

    expect(screen.queryByRole('complementary')).toBeNull();
    expect(document.activeElement).toBe(toggle);
    expect(view.transport.watching).toBe(0);
  }, 30_000);

  it('watches one run at a time', async () => {
    const view = open();
    const [first, second] = await rows();

    fireEvent.click(first!);
    fireEvent.click(second!);

    expect(screen.getAllByRole('complementary')).toHaveLength(1);
    await waitFor(() => expect(view.transport.watching).toBe(1));
    // La primera, por la que solo se pasó, no se llegó a mirar.
    expect(view.transport.calls.filter((call) => call === 'watchRun')).toHaveLength(1);
  });

  it('does not start watching a run that is only passed by', async () => {
    const view = open();
    const [first, second] = await rows();
    const watched = () => view.transport.calls.filter((call) => call === 'watchRun').length;
    vi.useFakeTimers();

    fireEvent.click(first!);
    await act(() => vi.advanceTimersByTimeAsync(SETTLE_MS - 1));
    expect(watched()).toBe(0);
    fireEvent.click(second!);
    await act(() => vi.advanceTimersByTimeAsync(SETTLE_MS));
    vi.useRealTimers();

    expect(watched()).toBe(1);
  });

  it.each([
    ['notYet', 'Todavía en marcha'],
    ['noPermission', 'Sin permiso para leer el registro'],
    ['unavailable', 'El registro no está disponible'],
  ] as const)('says why there is no log: %s', async (state, message) => {
    const view = open();
    view.transport.data.stepLog = { state };
    const id = view.transport.data.ci.runs[0]!.repo.id;
    view.transport.data.repos.repos[0]!.repo.id = id;
    fireEvent.click((await rows())[0]!);

    fireEvent.click(await screen.findByRole('button', { name: 'Registro: Run tests' }));

    expect(await screen.findByText(new RegExp(message))).toBeDefined();
  });

  it('says when the log is the whole job or only its end', async () => {
    const view = open();
    view.transport.data.stepLog = {
      state: 'available',
      text: 'LOG-MARK',
      truncated: true,
      wholeJob: true,
    };
    view.transport.data.repos.repos[0]!.repo.id = view.transport.data.ci.runs[0]!.repo.id;
    fireEvent.click((await rows())[0]!);

    fireEvent.click(await screen.findByRole('button', { name: 'Registro: Set up job' }));

    expect(await screen.findByText('Registro del trabajo entero.')).toBeDefined();
    expect(screen.getByText('Solo se muestra el final.')).toBeDefined();
  });

  it('groups failures by repository and keeps what works folded away', async () => {
    open();
    await running();
    const failing = screen.getByRole('list', { name: 'Flujos que fallan' });
    // Con dos o más, el repositorio una vez y debajo sus flujos; con uno solo, una fila.
    for (const group of failing.children) {
      const buttons = within(group as HTMLElement).getAllByRole('button');
      expect(buttons.length === 1 || /fallos/.test(buttons[0]!.textContent)).toBe(true);
    }
    expect(screen.queryByRole('list', { name: 'Sin fallos' })).toBeNull();

    fireEvent.click(screen.getByRole('button', { name: /flujos? sin fallos/ }));

    expect(screen.getByRole('list', { name: 'Sin fallos' }).textContent).not.toContain('Fallida');
  });

  it('lists only the deployments there are, and counts the rest by reason', async () => {
    open();
    fireEvent.click(await screen.findByRole('button', { name: 'Despliegues' }));

    const list = await screen.findByRole('list', { name: 'Despliegues' });

    expect(list.children).toHaveLength(9);
    expect(list.children[0]!.textContent).toContain('production: fallido');
    const rest = screen.getByRole('button', { name: /sin despliegues/ });
    expect(rest.textContent).toContain('sin permiso');
    fireEvent.click(rest);
    expect(screen.getByText('Sin permiso', { selector: 'dt' })).toBeDefined();
  });
});

describe('tabs and filters', () => {
  it('filters from the summary cards and takes the filter off on a second press', async () => {
    open();
    await running();
    const cards = screen.getByRole('group', { name: 'Filtros rápidos' });
    const failing = within(cards).getByRole('button', { name: /Fallan/ });

    fireEvent.click(failing);
    expect(failing.getAttribute('aria-pressed')).toBe('true');
    fireEvent.click(failing);
    expect(failing.getAttribute('aria-pressed')).toBe('false');
  });

  it('remembers the tab and sums up in one line', async () => {
    const data = synthetic({ ...REAL_SIZE, now: Math.floor(Date.now() / 1000) });
    const broken = data.ci.runs.find(
      ({ run }) => run.status.state === 'completed' && run.status.conclusion === 'failure',
    );
    broken!.run.workflow = 'npm_and_yarn in /. for glob - Update #1';
    renderApp(createFakeTransport(data), '#/ci');
    await running();
    expect(screen.getByText(/^\d+ flujos tuyos fallan, 1 fallo de Dependabot$/)).toBeDefined();
    fireEvent.click(screen.getByRole('button', { name: 'Despliegues' }));
    expect(screen.queryByRole('list', { name: 'Flujos que fallan' })).toBeNull();

    act(() => {
      window.location.hash = '#/settings';
      window.dispatchEvent(new HashChangeEvent('hashchange'));
    });
    await screen.findByRole('button', { name: 'Conectar cuenta' });
    act(() => {
      window.location.hash = '#/ci';
      window.dispatchEvent(new HashChangeEvent('hashchange'));
    });

    expect(await screen.findByRole('list', { name: 'Despliegues' })).toBeDefined();
  });

  it('searches and keeps one kind of run', async () => {
    open();
    await running();

    fireEvent.click(screen.getByRole('button', { name: /^Fallan\s*\d+/ }));
    expect(screen.queryByRole('list', { name: 'En marcha y en cola' })).toBeNull();
    expect(screen.getByRole('list', { name: 'Flujos que fallan' })).toBeDefined();

    fireEvent.click(screen.getByRole('button', { name: /^Correctas\s*\d+/ }));
    expect(screen.getByRole('list', { name: 'Correctas' }).textContent).not.toContain('Fallida');

    fireEvent.change(screen.getByRole('searchbox', { name: /^Buscar por repositorio/ }), {
      target: { value: 'nothing like this' },
    });
    expect(await screen.findByText('Ninguna ejecución coincide.')).toBeDefined();
  });

  it('opens on what works when nothing fails or runs', async () => {
    const data = synthetic({ ...REAL_SIZE, now: Math.floor(Date.now() / 1000) });
    data.ci.runs = data.ci.runs.filter(
      ({ run }) => run.status.state === 'completed' && run.status.conclusion === 'success',
    );
    renderApp(createFakeTransport(data), '#/ci');

    expect(await screen.findByText('Ningún flujo propio falla.')).toBeDefined();
    expect(screen.getByRole('list', { name: 'Sin fallos' })).toBeDefined();
  });

  it('says nothing is running in one line, and never that something lasted 0 s', async () => {
    const data = synthetic({ ...REAL_SIZE, now: Math.floor(Date.now() / 1000) });
    data.ci.runs = data.ci.runs.filter(({ run }) => run.status.state === 'completed');
    for (const { run } of data.ci.runs) {
      run.elapsedSecs = 0;
    }
    renderApp(createFakeTransport(data), '#/ci');

    expect(await screen.findByText('No hay nada en marcha.')).toBeDefined();
    expect(screen.queryByRole('heading', { name: /En marcha y en cola/ })).toBeNull();
    expect(screen.getByRole('main').textContent).not.toContain('duró');
  });
});
