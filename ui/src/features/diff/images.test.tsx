// @vitest-environment jsdom
/** Comparar imágenes e ignorar espacios en «Git local». */
import { cleanup, fireEvent, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { accessibilityProblems } from '../../test/axe';
import { FileView } from '../git/FileView';
import { renderPiece } from '../git/FileView.harness';
import { CompareView } from '../git/tools/CompareView';
import { isImage } from './image';
import { fromLocalCommit } from './viewer';

const PATH = 'assets/logo.png';
const SHA = 'a'.repeat(40);
const close = vi.fn();
const TITLE = `3 commits seguidos`;

/** jsdom no decodifica imágenes. */
beforeEach(() => {
  vi.stubGlobal(
    'createImageBitmap',
    vi.fn(() => Promise.resolve({ width: 32, height: 16, close })),
  );
});

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
  close.mockClear();
});

const image = { kind: 'image', mime: 'image/png', data: btoa('xxxx') } as const;

function openImage(before: 'image' | 'missing' | 'tooBig' | 'other' = 'image') {
  const view = renderPiece(
    <FileView
      file={{ path: PATH, source: { sha: SHA } }}
      view="diff"
      onView={() => undefined}
      onClose={() => undefined}
    />,
  );
  view.transport.localCommit = () =>
    Promise.resolve({
      sha: SHA,
      parents: [],
      title: 'Logo',
      body: '',
      author: 'example-user',
      date: 0,
      moreFiles: false,
      url: null,
      files: [
        {
          path: PATH,
          previousPath: null,
          status: 'modified',
          additions: 0,
          deletions: 0,
          diff: { kind: 'withheld', reason: 'binary' },
        },
      ],
    });
  const asked = vi.fn(() =>
    Promise.resolve({ before: before === 'image' ? image : { kind: before }, after: image }),
  );
  view.transport.localImages = asked;
  return { ...view, asked };
}

describe('images', () => {
  it('knows which files are images', () => {
    expect(['a.PNG', 'b.jpeg', 'c.webp', 'd.gif', 'e.jpg'].every(isImage)).toBe(true);
    expect(['a.svg', 'b.pdf', 'png'].some(isImage)).toBe(false);
  });

  it('compares both versions in three ways, on canvases', async () => {
    const user = userEvent.setup();
    const view = openImage();

    const before = await screen.findByRole('img', { name: `Antes: ${PATH}` });
    expect(before.tagName).toBe('CANVAS');
    expect(screen.getByRole('img', { name: `Ahora: ${PATH}` })).toBeDefined();
    expect(screen.getAllByText(/32 × 16 píxeles/)).toHaveLength(2);
    expect(view.asked).toHaveBeenCalledWith('local-1', { kind: 'commit', sha: SHA }, PATH, null);
    expect(await accessibilityProblems()).toEqual([]);

    await user.click(screen.getByRole('button', { name: 'Deslizar' }));
    const range = screen.getByRole('slider');
    fireEvent.change(range, { target: { value: '20' } });
    const curtain = screen.getByRole('img', { name: `Ahora: ${PATH}` }).parentElement!;
    expect(curtain.style.clipPath).toContain('20%');

    await user.click(screen.getByRole('button', { name: 'Superponer' }));
    fireEvent.change(screen.getByRole('slider'), { target: { value: '30' } });
    expect(screen.getByRole('img', { name: `Ahora: ${PATH}` }).parentElement!.style.opacity).toBe(
      '0.3',
    );

    view.unmount();
    expect(close).toHaveBeenCalledTimes(2);
  });

  it.each([
    ['missing', 'No está en esta versión.'],
    ['tooBig', 'Es demasiado grande para enseñarla.'],
    ['other', 'No es una imagen que se pueda enseñar.'],
  ] as const)('says why one side is %s', async (kind, text) => {
    openImage(kind);

    expect(await screen.findByText(text)).toBeDefined();
    expect(screen.queryByRole('button', { name: 'Deslizar' })).toBeNull();
  });

  it('marks local commits so the viewer can ask for their images', () => {
    const local = fromLocalCommit({
      sha: SHA,
      parents: [],
      title: 'Logo',
      body: '',
      author: 'example-user',
      date: 0,
      files: [],
      moreFiles: false,
      url: null,
    });

    expect(local.local).toBe(true);
  });
});

describe('ignoring whitespace', () => {
  it('asks again for the diff and takes away the block actions, saying why', async () => {
    const user = userEvent.setup();
    const view = renderPiece(
      <FileView
        file={{ path: 'src/carrito/total.ts', source: 'unstaged' }}
        view="diff"
        onView={() => undefined}
        onClose={() => undefined}
      />,
    );
    const asked = vi.spyOn(view.transport, 'localDiff');
    await screen.findAllByRole('button', { name: /Preparar este bloque/ });
    const box = screen.getByRole('checkbox', { name: 'Ignorar espacios' });

    await user.click(box);

    expect(await screen.findByText(/no se puede preparar por bloques/)).toBeDefined();
    await waitFor(() =>
      expect(asked).toHaveBeenLastCalledWith('local-1', 'unstaged', 'src/carrito/total.ts', false),
    );
    expect(screen.queryByRole('button', { name: /Preparar este bloque/ })).toBeNull();
  });

  it('compares with the tree of the viewer, with its own title and option', async () => {
    const user = userEvent.setup();
    const view = renderPiece(
      <CompareView from={SHA} to={null} title={TITLE} onClose={() => undefined} />,
    );
    const asked = vi.spyOn(view.transport, 'compareCommits');
    expect(await screen.findByRole('heading', { name: TITLE })).toBeDefined();
    const tree = await screen.findByRole('navigation', { name: 'Archivos' });
    expect(within(tree).getByRole('button', { name: /total\.ts/ })).toBeDefined();

    await user.click(screen.getByRole('checkbox', { name: 'Ignorar espacios' }));

    await waitFor(() => expect(asked).toHaveBeenLastCalledWith('local-1', SHA, null, false));
  });
});
