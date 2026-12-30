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
    // Una sola frase, la que importa.
    expect(
      screen.getByRole('button', { name: /El fallo empezó en el cambio «Change the parser»/ }),
    ).toBeDefined();
    const refs = within(screen.getByRole('navigation', { name: 'Ramas' }));
    expect(
      refs.getByRole('button', { name: /feature\/search.*2 cambios por delante de main/ }),
    ).toBeDefined();
    expect(refs.getByRole('button', { name: /v1\.4\.0/ })).toBeDefined();
    expect((await list()).textContent).toContain('une la rama docs con main');
    expect((await list()).textContent).toContain('CI falla');
    expect((await list()).textContent).toContain('Autor: example-user');
    expect(document.querySelector('svg[aria-hidden="true"] path')).not.toBeNull();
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

    const branch = screen.getByRole('button', { name: /^fix\/parser/ });
    fireEvent.click(branch);
    expect(branch.getAttribute('aria-pressed')).toBe('true');
    const dimmed = [...(await list()).children].filter((row) => row.hasAttribute('data-dimmed'));
    expect(dimmed.length).toBeGreaterThan(0);
    expect((await list()).children[0]!.hasAttribute('data-dimmed')).toBe(false);
    fireEvent.click(branch);
    expect((await list()).querySelectorAll('[data-dimmed]')).toHaveLength(0);
  });

  it('lights the history of a branch that shares its tip with another', async () => {
    const graph = sampleBranchGraph(REPO);
    const main = graph.branches.find((branch) => branch.isDefault)!;
    await open({
      ...graph,
      branches: [...graph.branches, { ...main, name: 'develop', isDefault: false }],
    });

    fireEvent.click(await screen.findByRole('button', { name: /^develop/ }));

    const rows = [...(await list()).children];
    const dimmed = rows.filter((row) => row.hasAttribute('data-dimmed'));
    expect(dimmed.length).toBeGreaterThan(0);
    expect(dimmed.length).toBeLessThan(rows.length);
  });

  it('finds commits and walks the results, and `/` goes to the search', async () => {
    await open();
    await commits();
    const search = screen.getByRole('searchbox', { name: 'Buscar un cambio' });
    fireEvent.keyDown(document.body, { key: '/' });
    expect(document.activeElement).toBe(search);

    fireEvent.change(search, { target: { value: 'the parser' } });
    expect(await screen.findByText('1 de 2')).toBeDefined();
    fireEvent.keyDown(search, { key: 'Enter' });
    expect(await screen.findByText('2 de 2')).toBeDefined();
    expect((await list()).querySelectorAll('[data-current]')).toHaveLength(1);

    fireEvent.change(search, { target: { value: 'nada de esto' } });
    expect(await screen.findByText('Ningún cambio coincide')).toBeDefined();
  });

  it('asks for a commit only when it is opened and shows its differences as text', async () => {
    const transport = await open();
    const [first] = await commits();
    expect(transport.calls).not.toContain('commit');
    fireEvent.click(first!);
    const panel = within(screen.getByRole('complementary'));
    expect(await panel.findByText('Firma verificada')).toBeDefined();

    fireEvent.click(panel.getByRole('button', { name: /src\/search\/filters\.ts/ }));
    const diff = panel.getByRole('region', { name: 'Diferencias de src/search/filters.ts' });
    expect(diff.textContent).toContain('// <b>Text, never markup</b>');
    expect(diff.querySelector('b')).toBeNull();

    fireEvent.click(panel.getByRole('button', { name: /config\/example\.env/ }));
    expect(panel.getByText('Es un archivo que suele guardar claves.')).toBeDefined();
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
    expect(document.querySelectorAll('li svg[preserveAspectRatio="none"]')).toHaveLength(25);
  });
});
