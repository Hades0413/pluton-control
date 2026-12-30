// @vitest-environment jsdom
import { cleanup, fireEvent, screen, waitFor, within } from '@testing-library/react';
import axe from 'axe-core';
import { afterEach, describe, expect, it } from 'vitest';
import type { RunDetail } from '../../bindings/RunDetail';
import { fakeData } from '../../test/fixtures';
import { renderApp } from '../../test/render';
import { createFakeTransport } from '../../transport/fake';

afterEach(() => {
  cleanup();
  window.location.hash = '';
});

/** Abre la ejecución de ejemplo con lo que `change` le ponga al detalle, que llega completo. */
async function open(change: (detail: RunDetail) => void = () => undefined) {
  const data = fakeData();
  data.runUpdates = data.runUpdates.slice(0, 1);
  const [update] = data.runUpdates;
  if (update?.kind !== 'detail') {
    throw new Error('no detail');
  }
  change(update.detail);
  const transport = createFakeTransport(data);
  renderApp(transport, '#/ci');
  fireEvent.click(await screen.findByRole('button', { name: /example-user\/alpha/ }));
  const panel = await screen.findByRole('complementary');
  await within(panel).findByText('Datos técnicos');
  return { transport, panel: within(panel), element: panel };
}

const failed = (detail: RunDetail) => {
  detail.finished = true;
  detail.run.status = { state: 'completed', conclusion: 'failure' };
  const [job] = detail.jobs;
  job!.status = { state: 'completed', conclusion: 'failure' };
  job!.durationSecs = 65;
  job!.steps[1]!.status = { state: 'completed', conclusion: 'failure' };
};

const problems = async () =>
  (
    await axe.run(document.body, { rules: { 'color-contrast': { enabled: false } } })
  ).violations.map(({ id }) => id);

describe('run detail', () => {
  it('says what happened, where, and since when, in that order', async () => {
    const { transport, panel, element } = await open((detail) => {
      failed(detail);
      detail.annotations = [
        { jobId: '7', level: 'failure', path: 'src/parser.rs', line: 12, message: 'boom' },
      ];
    });

    expect(panel.getByText('Falló el trabajo «test», en el paso «Test».')).toBeDefined();
    expect(panel.getByText('src/parser.rs, línea 12')).toBeDefined();
    await panel.findByRole('button', { name: /Comparar los cambios en GitHub/ });
    const text = element.textContent;
    const at = ['Falló el trabajo', 'boom', 'Trabajos', 'Desde cuándo falla', 'Archivo del flujo']
      .map((part) => text.indexOf(part))
      .concat(text.indexOf('Datos técnicos'));
    expect(at).toEqual([...at].sort((a, b) => a - b));
    expect(at[0]).toBeGreaterThanOrEqual(0);
    expect(panel.getAllByText('Primera fallida').length).toBeGreaterThan(0);
    expect(transport.calls).toContain('runHistory');
    // Plegado: el archivo no se pide hasta abrirlo.
    expect(transport.calls).not.toContain('workflowFile');
    await expect(problems()).resolves.toEqual([]);

    fireEvent.click(panel.getByRole('button', { name: /Comparar los cambios/ }));
    expect(transport.calls).toContain('openLink');
  }, 30_000);

  it('marks the line of an invalid workflow and says what to do', async () => {
    const { panel } = await open((detail) => {
      failed(detail);
      detail.jobs = [];
      detail.diagnosis = {
        kind: 'invalidWorkflow',
        path: '.github/workflows/ci.yml',
        line: 4,
        message: 'unexpected value',
      };
    });

    expect(
      panel.getByText(
        'El archivo del flujo tiene un error en la línea 4, así que GitHub no llegó a empezar.',
      ),
    ).toBeDefined();
    expect(
      panel.getByText('Corrige el archivo y vuelve a subirlo: se lanzará de nuevo.'),
    ).toBeDefined();
    expect(panel.queryByText('Todavía no hay trabajos.')).toBeNull();
    fireEvent.click(panel.getByRole('button', { name: 'Archivo del flujo' }));
    expect(await panel.findByRole('list', { name: /Contenido de/ })).toBeDefined();
  });

  it('claims nothing while the rest of the data has not arrived', async () => {
    const { panel } = await open((detail) => {
      failed(detail);
      detail.jobs = [];
      detail.finished = false;
      detail.info = null;
      detail.annotationsAvailable = false;
    });

    expect(panel.getByText('Leyendo más datos…')).toBeDefined();
    expect(panel.getByText('Falló.')).toBeDefined();
    expect(panel.queryByText(/No llegó a empezar|no dice en qué|avisos de esta/)).toBeNull();
  });

  it('says in one line that the rest could not be read', async () => {
    const { panel } = await open((detail) => {
      failed(detail);
      detail.info = null;
    });

    expect(panel.getByText(/No se han podido leer el resto/)).toBeDefined();
    expect(panel.queryByText('Leyendo más datos…')).toBeNull();
  });

  it('does not invent why nothing started, and mentions a missing permission quietly', async () => {
    const { panel } = await open((detail) => {
      failed(detail);
      detail.jobs = [];
      detail.annotationsAvailable = false;
      detail.diagnosis = { kind: 'neverStarted', path: '.github/workflows/ci.yml' };
    });

    expect(panel.getByText('No llegó a empezar ningún trabajo.')).toBeDefined();
    expect(panel.getByText(/no deja leer los avisos de esta/).closest('[role="alert"]')).toBeNull();
    expect(panel.queryByText('Todavía no hay trabajos.')).toBeNull();
  });

  it('draws the jobs by dependency and opens the steps of the one pressed', async () => {
    const { panel } = await open((detail) => {
      failed(detail);
      const [job] = detail.jobs;
      detail.graphAvailable = true;
      detail.jobs = [
        { ...job!, id: '8', name: 'lint', status: { state: 'completed', conclusion: 'success' } },
        { ...job!, needs: ['8'] },
      ];
    });

    expect(panel.getByRole('list', { name: 'Etapa 2' })).toBeDefined();
    expect(panel.getByText('Depende de lint')).toBeDefined();
    // Abre solo el que falla; pulsar otro cambia.
    expect(panel.getByRole('region', { name: 'test' })).toBeDefined();
    fireEvent.click(panel.getByRole('button', { name: /^lint/ }));
    expect(panel.getByRole('region', { name: 'lint' })).toBeDefined();
    expect(panel.queryByRole('region', { name: 'test' })).toBeNull();
  });

  it('goes to the graph from the run', async () => {
    const { transport, panel } = await open();

    fireEvent.click(panel.getByRole('button', { name: 'Ver en el grafo' }));

    expect(await screen.findByRole('button', { name: 'Ramas', pressed: true })).toBeDefined();
    await screen.findByRole('list', { name: /^Cambios guardados/ });
    expect(screen.queryByRole('complementary')).toBeNull();
    await waitFor(() => expect(transport.calls).toContain('branchGraph'));
  });
});
