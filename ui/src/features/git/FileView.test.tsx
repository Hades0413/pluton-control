// @vitest-environment jsdom
import { cleanup, fireEvent, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { accessibilityProblems } from '../../test/axe';
import { Changes } from './Changes';
import { FileView } from './FileView';
import { renderPiece } from './FileView.harness';
import { marks, pairs } from './FileViewDiff.model';

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

const PATH = 'src/carrito/total.ts';
const view = (source: 'unstaged' | 'staged' = 'unstaged') => (
  <FileView
    file={{ path: PATH, source }}
    view="diff"
    onView={() => undefined}
    onClose={() => undefined}
  />
);
const boxes = () => screen.findAllByRole('checkbox', { name: /Línea (añadida|quitada)/ });

describe('diff model', () => {
  const line = (kind: 'context' | 'added' | 'removed', text: string) => ({
    kind,
    text,
    old: null,
    new: null,
  });
  const lines = [
    line('context', '{'),
    line('removed', '  return sum(lines);'),
    line('added', '  return round(lines);'),
    line('added', '  // otra'),
    line('context', '}'),
  ];

  it('marks only what changes inside paired lines', () => {
    const found = marks(lines);
    const cut = (at: number) => lines[at]!.text.slice(...found.get(at)!);
    expect([cut(1), cut(2)]).toEqual(['sum', 'round']);
    expect(found.has(3)).toBe(false);
    expect(marks([line('removed', 'a'.repeat(600)), line('added', 'a'.repeat(601))]).size).toBe(0);
  });

  it('pairs removed and added lines for two columns', () => {
    expect(pairs(lines)).toEqual([
      { left: 0, right: 0 },
      { left: 1, right: 2 },
      { left: null, right: 3 },
      { left: 4, right: 4 },
    ]);
  });
});

describe('lines of a diff', () => {
  it('selects with the keyboard and stages only those lines', async () => {
    const user = userEvent.setup();
    const { actions, container } = renderPiece(view());
    const [first] = await boxes();
    expect((await boxes()).filter((box) => box.tabIndex === 0)).toEqual([first]);
    first!.focus();
    await user.keyboard(' ');
    await user.keyboard('{Shift>}{ArrowDown}{/Shift}');
    expect(screen.getByText('2 líneas elegidas')).toBeTruthy();
    expect(await accessibilityProblems(container)).toEqual([]);

    await user.click(screen.getByRole('button', { name: 'Preparar 2 líneas' }));
    expect(actions.at(-1)).toEqual({
      kind: 'stageLines',
      path: PATH,
      hunk: `${PATH}#10`,
      lines: [1, 2],
    });
    await waitFor(() => expect(screen.queryByText(/líneas elegidas/)).toBeNull());
  });

  it('selects with the pointer, ranges with Shift and unstages', async () => {
    const user = userEvent.setup();
    const { actions } = renderPiece(view('unstaged'));
    const all = await boxes();
    fireEvent.pointerDown(all[0]!, { button: 0 });
    fireEvent.pointerUp(window);
    fireEvent.pointerDown(all[2]!, { button: 0, shiftKey: true });
    fireEvent.pointerUp(window);
    expect(screen.getByText('3 líneas elegidas')).toBeTruthy();
    fireEvent.pointerDown(all[1]!, { button: 0 });
    fireEvent.pointerUp(window);
    await user.click(screen.getByRole('button', { name: 'Preparar 2 líneas' }));
    expect(actions.at(-1)).toMatchObject({ kind: 'stageLines', lines: [1, 3] });
  });

  it('discards a block only after confirming, and brings it back', async () => {
    const user = userEvent.setup();
    const { actions } = renderPiece(view());
    await user.click(
      await screen.findByRole('button', { name: 'Descartar este bloque…, bloque 1' }),
    );
    const dialog = screen.getByRole('dialog', { name: '¿Descartar este bloque?' });
    expect(dialog.textContent).toContain('copia en «Guardado aparte»');
    expect(actions).toEqual([]);
    await user.click(within(dialog).getByRole('button', { name: 'Descartar bloque' }));
    await user.click(await screen.findByRole('button', { name: 'Deshacer' }));
    expect(actions.map(({ kind }) => kind)).toEqual(['discardHunk', 'stashApply']);
    await waitFor(() => expect(screen.queryByRole('button', { name: 'Deshacer' })).toBeNull());
  });

  it('wraps and, when there is room, shows two columns', async () => {
    vi.spyOn(HTMLElement.prototype, 'clientWidth', 'get').mockReturnValue(1200);
    const user = userEvent.setup();
    renderPiece(view());
    await boxes();
    await user.click(screen.getByRole('checkbox', { name: 'Dos columnas' }));
    const table = screen.getAllByRole('table')[0]!;
    expect(table.hasAttribute('data-split')).toBe(true);
    expect(within(table).getAllByRole('columnheader')).toHaveLength(6);
    expect((await boxes()).length).toBeGreaterThan(0);
  });
});

describe('a huge diff', () => {
  it('paints it in pages and keeps the line numbers of the block', async () => {
    const user = userEvent.setup();
    const { actions } = renderPiece(view(), 'bigdiff');
    const all = await boxes();
    expect(screen.getAllByRole('row').length).toBeLessThan(620);
    await user.click(screen.getByRole('button', { name: 'Ver más (quedan 4400 líneas)' }));
    expect((await boxes()).length).toBeGreaterThan(all.length);
    fireEvent.pointerDown(all[0]!, { button: 0 });
    await user.click(screen.getByRole('button', { name: 'Preparar 1 línea' }));
    expect(actions.at(-1)).toMatchObject({ kind: 'stageLines', lines: [1] });
  });
});

describe('file menu', () => {
  it('ignores a new file directly and asks first when git already follows it', async () => {
    const user = userEvent.setup();
    const { actions } = renderPiece(<Changes selected={null} />);
    await user.click(
      await screen.findByRole('button', { name: 'Acciones de src/carrito/cupones.ts' }),
    );
    await user.click(screen.getByRole('menuitem', { name: 'Ignorar los archivos .ts' }));
    expect(actions.at(-1)).toEqual({
      kind: 'ignore',
      path: 'src/carrito/cupones.ts',
      scope: 'extension',
      untrack: false,
    });

    await user.click(screen.getByRole('button', { name: 'Acciones de README.md' }));
    await user.click(screen.getByRole('menuitem', { name: 'Ignorar este archivo…' }));
    const dialog = await screen.findByRole('dialog', { name: '¿Ignorar README.md?' });
    await user.click(within(dialog).getByRole('button', { name: 'Ignorar' }));
    expect(actions.at(-1)).toEqual({
      kind: 'ignore',
      path: 'README.md',
      scope: 'file',
      untrack: true,
    });
  });

  it('opens the piece by piece editor for a conflicted file', async () => {
    const user = userEvent.setup();
    const { opened } = renderPiece(<Changes selected={null} />, 'conflict');
    await user.click(await screen.findByTitle('src/carrito/total.ts'));
    expect(opened).toEqual(['src/carrito/total.ts']);
  });
});
