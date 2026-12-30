// @vitest-environment jsdom
import { cleanup, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { accessibilityProblems } from '../../../test/axe';
import { fakeSha } from '../../../transport/git-samples';
import { renderPiece } from '../FileView.harness';
import { initial, move, orphan, preview, steps } from './model';
import { RebaseView } from './RebaseView';

afterEach(cleanup);

const commit = (sha: string, message: string) => ({
  sha,
  message,
  author: 'Ada Ejemplo',
  date: 0,
  pushed: false,
});

describe('rebase model', () => {
  const items = initial([commit('a', 'Uno\n'), commit('b', 'Dos'), commit('c', 'Tres')]);

  it('previews joins, drops and new messages', () => {
    const next = [
      { ...items[0]!, choice: 'reword' as const, message: 'Primero\n\nMás' },
      { ...items[1]!, choice: 'squash' as const },
      { ...items[2]!, choice: 'drop' as const },
    ];
    expect(preview(next)).toEqual([{ sha: 'a', title: 'Primero', joined: 1, reworded: true }]);
    expect(steps(next).map(({ message }) => message)).toEqual(['Primero\n\nMás', null, null]);
  });

  it('does not let the oldest kept commit join', () => {
    expect(
      orphan([
        { ...items[0]!, choice: 'drop' },
        { ...items[1]!, choice: 'fixup' },
      ]),
    ).toBe(true);
    expect(orphan(move(items, 2, 0))).toBe(false);
  });
});

/** Los dos commits más nuevos, por encima del tercero. */
function open(base = fakeSha(2)) {
  const onClose = vi.fn();
  const user = userEvent.setup();
  const view = renderPiece(<RebaseView base={base} onClose={onClose} />);
  return { ...view, user, onClose };
}
const rows = () =>
  within(screen.getByRole('list', { name: 'Commits, el más nuevo arriba' })).getAllByRole(
    'listitem',
  );
const handle = (row: HTMLElement) => within(row).getByRole('button', { name: /^Mover/ });

describe('interactive rebase', () => {
  it('works with the keyboard and sends the oldest first', async () => {
    const { user, actions, onClose, container } = open();
    await screen.findByRole('list', { name: 'Commits, el más nuevo arriba' });
    const [newest, oldest] = rows();
    const names = [newest!, oldest!].map((row) => handle(row).getAttribute('aria-label'));
    const run = () => screen.getByRole('button', { name: 'Aplicar a 2 commits' });
    expect(run().getAttribute('aria-disabled')).toBe('true');
    expect(await accessibilityProblems(container)).toEqual([]);

    // El más antiguo no se puede unir.
    handle(oldest!).focus();
    await user.keyboard('s');
    expect(within(oldest!).getByRole('button', { name: /Dejar/, pressed: true })).toBeTruthy();

    handle(newest!).focus();
    await user.keyboard('s');
    await user.keyboard('{Alt>}{ArrowDown}{/Alt}');
    expect(handle(rows()[1]!).getAttribute('aria-label')).toBe(names[0]);
    expect(document.activeElement).toBe(handle(rows()[1]!));
    // Abajo del todo y unido: no vale.
    expect(screen.getByRole('alert').textContent).toContain('no puede unirse');
    expect(run().getAttribute('aria-disabled')).toBe('true');
    await user.keyboard('p');
    await user.keyboard('r');
    const subject = within(rows()[1]!).getByRole('textbox', { name: 'Qué has cambiado' });
    await user.clear(subject);
    await user.type(subject, 'Mensaje nuevo');
    expect(screen.getByRole('list', { name: 'Cómo quedará' }).textContent).toContain(
      'Mensaje nuevo',
    );

    await user.click(run());
    expect(actions.at(-1)).toMatchObject({
      kind: 'rebaseInteractive',
      base: fakeSha(2),
      steps: [
        { sha: fakeSha(0), choice: 'reword', message: 'Mensaje nuevo\n\nCon su explicación.' },
        { sha: fakeSha(1), choice: 'pick', message: null },
      ],
    });
    await waitFor(() => expect(onClose).toHaveBeenCalled());
  });

  it('moves with the buttons, resets and asks before leaving', async () => {
    const { user, onClose } = open();
    await screen.findByRole('list', { name: 'Commits, el más nuevo arriba' });
    await user.click(within(rows()[0]!).getByRole('button', { name: /^Bajar/ }));
    await user.click(screen.getByRole('button', { name: 'Salir' }));
    const dialog = screen.getByRole('dialog', { name: '¿Salir sin rehacer?' });
    await user.click(within(dialog).getByRole('button', { name: 'Cancelar' }));
    expect(onClose).not.toHaveBeenCalled();
    await user.click(screen.getByRole('button', { name: 'Restablecer' }));
    await user.click(screen.getByRole('button', { name: 'Salir' }));
    expect(onClose).toHaveBeenCalled();
  });

  it('warns about pushed commits', async () => {
    const view = open();
    view.transport.rebasePlan = () =>
      Promise.resolve({ block: null, commits: [{ ...commit('a1', 'Uno'), pushed: true }] });
    expect(await screen.findByText(/ya están en el remoto/)).toBeTruthy();
  });

  it('explains why it cannot be done', async () => {
    open(fakeSha(0));
    expect((await screen.findByRole('alert')).textContent).toContain('no hay nada que ordenar');
  });
});
