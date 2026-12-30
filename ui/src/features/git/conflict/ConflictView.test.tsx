// @vitest-environment jsdom
import { cleanup, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { accessibilityProblems } from '../../../test/axe';
import { fakeConflict } from '../../../transport/git-fake-tools';
import { renderPiece } from '../FileView.harness';
import { ConflictView } from './ConflictView';
import { assemble, chosen, clip, conflicts, edges, restore, save } from './model';

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

const PATH = 'src/carrito/total.ts';
const file = fakeConflict(PATH);
const found = conflicts(file.pieces);

describe('conflict model', () => {
  it('builds the file only when everything is decided', () => {
    const both = { choice: 'bothReversed' as const, text: null };
    expect(assemble(file.pieces, [both])).toBeNull();
    const text = assemble(file.pieces, [both, { choice: 'current', text: null }])!;
    expect(text).toContain('return base - discount(base);\n  return round(sum(lines));\n}');
    expect(text.endsWith('return lines.length;\n}\n')).toBe(true);
  });

  it('keeps the line endings of what is written by hand', () => {
    const piece = { kind: 'conflict' as const, current: 'a\r\n', base: null, incoming: 'b\r\n' };
    expect(chosen(piece, { choice: 'manual', text: 'x\ny' })).toBe('x\r\ny\r\n');
  });

  it('follows each decision to its piece when the file changes', () => {
    const saved = save('v1', found, [
      { choice: 'manual', text: 'primero' },
      { choice: 'incoming', text: null },
    ]);
    const next = restore(saved, 'v2', [found[1]!]);
    expect(next.changed).toBe(true);
    expect(next.decisions).toEqual([{ choice: 'incoming', text: null }]);
    expect(next.orphans).toEqual(['primero']);
  });

  it('never paints a huge text whole', () => {
    const huge = 'línea igual\n'.repeat(200_000);
    expect(clip(huge).text.split('\n')).toHaveLength(401);
    expect(edges(huge).hidden).toBe(199_994);
    expect(clip('a'.repeat(100_000)).text).toHaveLength(20_000);
  });
});

function open(variant: 'conflict' | 'rebase' = 'conflict') {
  const onClose = vi.fn();
  const user = userEvent.setup();
  const view = renderPiece(<ConflictView path={PATH} onClose={onClose} />, variant);
  return { ...view, user, onClose };
}
const saveButton = () => screen.getByRole('button', { name: 'Guardar y dar por arreglado' });
const press = (user: ReturnType<typeof userEvent.setup>, name: string) =>
  user.click(screen.getByRole('button', { name }));

describe('conflict editor', () => {
  it('goes piece by piece and saves only with all decided', async () => {
    const { user, actions, onClose, container } = open();
    expect(await screen.findByText('Conflicto 1 de 2')).toBeTruthy();
    expect(screen.getByRole('heading', { name: 'Lo tuyo (main)' })).toBeTruthy();
    expect(saveButton().getAttribute('aria-disabled')).toBe('true');
    expect(await accessibilityProblems(container)).toEqual([]);

    await press(user, 'Quedarme con lo que llega');
    screen.getByRole('button', { name: 'Siguiente' }).focus();
    await user.keyboard('{Alt>}{ArrowDown}{/Alt}');
    expect(screen.getByText('Conflicto 2 de 2')).toBeTruthy();
    await press(user, 'Escribirlo a mano');
    const box = screen.getByRole('textbox', { name: 'Cómo quieres que quede este trozo' });
    await user.clear(box);
    await user.type(box, '  return 0;');
    await user.keyboard('{Control>}{Enter}{/Control}');

    expect(actions.at(-1)).toMatchObject({ kind: 'saveConflict', path: PATH, version: 'c0f11c7' });
    const { text } = actions.at(-1) as { text: string };
    expect(text).toContain('discount(base);\n}');
    expect(text).toContain('  return 0;\n}\n');
    await waitFor(() => expect(onClose).toHaveBeenCalled());
  });

  it('takes a whole side for every piece and asks before leaving', async () => {
    const { user, onClose } = open();
    await screen.findByText('Conflicto 1 de 2');
    await press(user, 'Todo lo tuyo');
    expect(saveButton().getAttribute('aria-disabled')).toBeNull();
    await press(user, 'Salir sin guardar');
    const dialog = screen.getByRole('dialog', { name: '¿Salir sin guardar?' });
    expect(onClose).not.toHaveBeenCalled();
    await user.click(within(dialog).getByRole('button', { name: 'Salir' }));
    expect(onClose).toHaveBeenCalled();
  });

  it('warns when the file changed and keeps what was decided', async () => {
    const { user, transport } = open();
    await screen.findByText('Conflicto 1 de 2');
    await press(user, 'Todo lo tuyo');
    transport.conflictFile = () => Promise.resolve({ ...file, version: 'otra' });
    transport.gitAct = async (id) => {
      const { state } = await transport.gitState(id);
      return { kind: 'failed', problem: 'changed', output: null, state: state! };
    };
    const refetch = vi.fn();
    await user.click(saveButton());
    // El arnés no tiene acción en marcha: se relee al volver a la ventana.
    window.dispatchEvent(new Event('visibilitychange'));
    expect((await screen.findByRole('alert')).textContent).toContain('ha cambiado');
    expect(saveButton().getAttribute('aria-disabled')).toBeNull();
    expect(refetch).not.toHaveBeenCalled();
  });

  it('explains why a file cannot be fixed here and offers a whole side', async () => {
    const onClose = vi.fn();
    const user = userEvent.setup();
    const view = renderPiece(<ConflictView path={PATH} onClose={onClose} />, 'rebase');
    view.transport.conflictFile = () =>
      Promise.resolve({ ...file, pieces: [], block: 'binary' as const });
    expect((await screen.findByRole('alert')).textContent).toContain('No es un archivo de texto.');
    await press(user, 'Lo de mi rama');
    await user.click(
      within(screen.getByRole('dialog')).getByRole('button', { name: 'Lo de mi rama' }),
    );
    expect(view.actions.at(-1)).toEqual({
      kind: 'resolveConflict',
      path: PATH,
      side: 'current',
    });
    await waitFor(() => expect(onClose).toHaveBeenCalled());
  });
});
