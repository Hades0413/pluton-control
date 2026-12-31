// @vitest-environment jsdom
/** El visor de cambios, abierto desde la ficha de un repositorio. */
import { cleanup, fireEvent, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, describe, expect, it } from 'vitest';
import { accessibilityProblems } from '../../test/axe';
import { fakeData } from '../../test/fixtures';
import { renderApp } from '../../test/render';
import { createFakeTransport } from '../../transport/fake';
import { findMatches } from './search';
import { buildTree, treeOrder } from './tree';
import { sampleChangedFiles } from '../../transport/overview-samples';

const width = window.innerWidth;

afterEach(() => {
  cleanup();
  window.location.hash = '';
  window.innerWidth = width;
  Reflect.deleteProperty(HTMLElement.prototype, 'clientWidth');
});

/** jsdom no mide: se le dice que la ventana es ancha. */
function wide() {
  window.innerWidth = 1600;
  Object.defineProperty(HTMLElement.prototype, 'clientWidth', {
    configurable: true,
    get: () => 1200,
  });
}

async function open(title = 'Add the parser') {
  const transport = createFakeTransport(fakeData());
  const user = userEvent.setup();
  renderApp(transport, '#/repos');
  const [repo] = (await transport.repos()).repos.map((report) => report.repo);
  await user.click(await screen.findByRole('button', { name: new RegExp(repo!.name) }));
  const row = await screen.findByRole('button', { name: new RegExp(title) });
  await user.click(row);
  const dialog = await screen.findByRole('dialog');
  await within(dialog).findByRole('button', { name: 'Plegar todo' });
  return { transport, user, dialog: within(dialog), element: dialog, row };
}

type Queries = Awaited<ReturnType<typeof open>>['dialog'];

const toggle = (dialog: Queries, path: string) =>
  within(dialog.getByRole('region', { name: path })).getAllByRole('button')[0]!;

describe('file tree and search', () => {
  it('joins single folder chains and lists folders first', () => {
    const tree = buildTree(['z.md', 'a/b/c/one.ts', 'a/b/c/two.ts', 'd/three.ts']);

    expect(tree.map((node) => node.name)).toEqual(['a/b/c', 'd', 'z.md']);
    expect(treeOrder(tree)).toEqual([1, 2, 3, 0]);
  });

  it('finds every occurrence, whatever the case, and skips hidden files', () => {
    const found = findMatches(sampleChangedFiles(), 'RESULT1');

    expect(found.length).toBeGreaterThan(1);
    expect(found.every(({ file }) => sampleChangedFiles()[file]!.diff.kind === 'lines')).toBe(true);
    expect(findMatches(sampleChangedFiles(), '')).toEqual([]);
  });
});

describe('changes viewer', () => {
  it('opens from the repository card without leaving the app, and gives the focus back', async () => {
    const { transport, user, dialog, row } = await open();

    expect(dialog.getByRole('heading', { name: 'Add the parser' })).toBeDefined();
    expect(dialog.getByText('7 archivos cambiados')).toBeDefined();
    expect(dialog.getByText('Firma verificada')).toBeDefined();
    expect(dialog.getByText(/suele guardar claves/)).toBeDefined();
    expect(transport.calls).not.toContain('openLink');
    expect(await accessibilityProblems()).toEqual([]);

    await user.click(dialog.getByRole('button', { name: 'Cerrar' }));

    expect(screen.queryByRole('dialog')).toBeNull();
    expect(document.activeElement).toBe(row);
  });

  it('moves along the list and into the parent, and back', async () => {
    const { user, dialog } = await open();
    expect(dialog.getByText('3 de 4')).toBeDefined();

    await user.click(dialog.getByRole('button', { name: 'Cambio siguiente' }));
    expect(await dialog.findByText('4 de 4')).toBeDefined();
    fireEvent.keyDown(dialog.getByRole('button', { name: 'Cerrar' }), { key: '[' });
    expect(await dialog.findByText('3 de 4')).toBeDefined();

    await user.click(await dialog.findByRole('button', { name: /Abrir el cambio/ }));
    await user.click(await dialog.findByRole('button', { name: 'Volver' }));
    expect(await dialog.findByText('3 de 4')).toBeDefined();
  });

  it('filters the tree and folds files', async () => {
    wide();
    const { user, dialog } = await open();
    const tree = within(dialog.getByRole('navigation', { name: 'Archivos' }));
    expect(tree.getByRole('button', { name: 'api/src/main/java/org/example' })).toBeDefined();

    await user.type(tree.getByRole('searchbox', { name: 'Filtrar archivos' }), 'filters');
    expect(tree.getByRole('button', { name: /filters\.ts/ })).toBeDefined();
    expect(tree.queryByRole('button', { name: /query\.ts/ })).toBeNull();

    const file = toggle(dialog, 'src/search/filters.ts');
    await user.click(file);
    expect(file.getAttribute('aria-expanded')).toBe('false');
    await user.click(tree.getByRole('button', { name: /filters\.ts/ }));
    expect(file.getAttribute('aria-expanded')).toBe('true');

    await user.click(dialog.getByRole('button', { name: 'Plegar todo' }));
    expect(file.getAttribute('aria-expanded')).toBe('false');
    await user.click(dialog.getByRole('button', { name: 'Desplegar todo' }));
    expect(file.getAttribute('aria-expanded')).toBe('true');
  });

  it('shows two columns when they fit, and one on request', async () => {
    wide();
    const { user, dialog, element } = await open();
    const table = () => element.querySelector('table')!;
    expect(table().hasAttribute('data-split')).toBe(true);
    expect(dialog.queryByRole('checkbox', { name: 'Ajustar líneas' })).toBeNull();

    await user.click(dialog.getByRole('button', { name: 'Una columna' }));

    expect(table().hasAttribute('data-split')).toBe(false);
    expect(dialog.getByRole('checkbox', { name: 'Ajustar líneas' })).toBeDefined();
  });

  it('searches inside the code, and Escape clears before closing', async () => {
    const { user, dialog, element } = await open();
    fireEvent.keyDown(dialog.getByRole('button', { name: 'Cerrar' }), {
      key: 'f',
      ctrlKey: true,
    });
    const field = dialog.getByRole('searchbox', { name: 'Buscar en el código' });
    expect(document.activeElement).toBe(field);
    await user.click(toggle(dialog, 'src/search/filters.ts'));

    await user.type(field, 'found');

    await waitFor(() => expect(element.querySelector('mark[data-current]')).not.toBeNull());
    expect(dialog.getByText(/^1 de \d+$/)).toBeDefined();
    // El archivo de la coincidencia se despliega solo.
    expect(toggle(dialog, 'src/search/filters.ts').getAttribute('aria-expanded')).toBe('true');
    await user.keyboard('{Enter}');
    expect(dialog.getByText(/^2 de \d+$/)).toBeDefined();

    fireEvent.keyDown(field, { key: 'Escape' });
    await waitFor(() => expect(element.querySelector('mark[data-current]')).toBeNull());
    expect(screen.getByRole('dialog')).toBeDefined();
  });
});
