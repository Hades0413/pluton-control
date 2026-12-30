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

    const list = await screen.findByRole('list', { name: 'Despliegues' });

    expect(list.children).toHaveLength(9);
    expect(list.children[0]!.textContent).toContain('production: fallido');
    const rest = screen.getByRole('button', { name: /sin despliegues/ });
    expect(rest.textContent).toContain('sin permiso');
    fireEvent.click(rest);
    expect(screen.getByText('Sin permiso', { selector: 'dt' })).toBeDefined();
  });
});
