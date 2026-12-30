// @vitest-environment jsdom
import { cleanup, fireEvent, screen, within } from '@testing-library/react';
import axe from 'axe-core';
import { afterEach, describe, expect, it } from 'vitest';
import type { BranchGraph } from '../../bindings/BranchGraph';
import { fakeData } from '../../test/fixtures';
import { renderApp } from '../../test/render';
import { createFakeTransport } from '../../transport/fake';
import { sampleBranchGraph } from '../../transport/insight-samples';

afterEach(() => {
  cleanup();
  window.location.hash = '';
});

const REPO = { id: '10', owner: 'example-user', name: 'alpha' };

async function open(graph: BranchGraph = sampleBranchGraph(REPO)) {
  const data = fakeData();
  data.branchGraph = graph;
  const transport = createFakeTransport(data);
  renderApp(transport, '#/ci');
  fireEvent.click(await screen.findByRole('button', { name: 'Ramas' }));
  const pick = await screen.findByRole('button', { name: 'example-user/alpha' });
  // No se pide nada hasta elegir repositorio.
  expect(transport.calls).not.toContain('branchGraph');
  fireEvent.click(pick);
  return transport;
}

const list = () => screen.findByRole('list', { name: /^Cambios guardados/ });
const commits = async () => within(await list()).getAllByRole('button');

describe('branch graph', () => {
  it('can be read without knowing git', async () => {
    await open();

    expect(await commits()).toHaveLength(9);
    const summary = screen.getByRole('list', { name: 'En resumen' }).textContent;
    expect(summary).toContain('feature/search va 2 cambios por delante de main');
    expect(summary).toContain('y le falta 1 de ella.');
    expect(summary).toContain('El fallo empezó en el cambio «Change the parser»');
    expect(screen.getByRole('list', { name: 'Cómo se lee' }).children).toHaveLength(3);
    expect((await list()).textContent).toContain('une la rama docs con main');
    expect((await list()).textContent).toContain('CI falla');
    expect(document.querySelector('svg[aria-hidden="true"] circle')).not.toBeNull();
    const { violations } = await axe.run(document.body, {
      rules: { 'color-contrast': { enabled: false } },
    });
    expect(violations.map(({ id }) => id)).toEqual([]);
  }, 30_000);

  it('moves with the arrows, opens a commit with its failure, and dims other branches', async () => {
    const transport = await open();
    const [first, second] = await commits();

    first!.focus();
    fireEvent.keyDown(first!, { key: 'ArrowDown' });
    expect(document.activeElement).toBe(second);

    fireEvent.click(first!);
    const panel = within(screen.getByRole('complementary', { name: 'Try another parser' }));
    expect(panel.getByRole('button', { name: /^Ver en GitHub/ })).toBeDefined();
    expect(panel.getByText('fix/parser')).toBeDefined();
    fireEvent.keyDown(screen.getByRole('complementary'), { key: 'Escape' });
    expect(screen.queryByRole('complementary')).toBeNull();
    expect(transport.watching).toBe(0);

    fireEvent.change(screen.getByLabelText('Resaltar una rama'), {
      target: { value: 'fix/parser' },
    });
    const dimmed = [...(await list()).children].filter((row) => row.hasAttribute('data-dimmed'));
    expect(dimmed.length).toBeGreaterThan(0);
    expect((await list()).children[0]!.hasAttribute('data-dimmed')).toBe(false);
  });

  it('says when it is cut and when there are more branches', async () => {
    await open({ ...sampleBranchGraph(REPO), truncated: true, moreBranches: true });

    expect(await screen.findByText('Se ven los cambios más recientes.')).toBeDefined();
    expect(screen.getByText('Hay más ramas de las que se ven.')).toBeDefined();
  });

  it('says when there is nothing, and when there is no permission', async () => {
    await open({ ...sampleBranchGraph(REPO), commits: [] });
    expect(await screen.findByText(/no tiene cambios que enseñar/)).toBeDefined();
    cleanup();
    window.location.hash = '';

    const data = fakeData();
    const transport = createFakeTransport(data);
    transport.failures.branchGraph = 'forbidden';
    renderApp(transport, '#/ci');
    fireEvent.click(await screen.findByRole('button', { name: 'Ramas' }));
    fireEvent.click(await screen.findByRole('button', { name: 'example-user/alpha' }));
    expect(await screen.findByText(/necesita el permiso «Contents»/)).toBeDefined();
  });

  it('draws only a page of a long graph', async () => {
    const graph = sampleBranchGraph(REPO);
    graph.commits = Array.from({ length: 300 }, (_, index) => ({
      ...graph.commits[0]!,
      sha: `c${index}`,
      parents: index < 299 ? [`c${index + 1}`] : [],
      message: `Change ${index}`,
      branches: [],
      ci: null,
    }));
    await open(graph);

    expect(await commits()).toHaveLength(25);
    expect(document.querySelectorAll('circle[r="5"]')).toHaveLength(25);
  });
});
