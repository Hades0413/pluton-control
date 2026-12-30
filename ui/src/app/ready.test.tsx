// @vitest-environment jsdom
import { cleanup, render, screen } from '@testing-library/react';
import { Suspense } from 'react';
import { afterEach, expect, it, vi } from 'vitest';
import { ready } from './ready';

afterEach(cleanup);

const Hello = ({ name }: { name: string }) => <p>{name}</p>;
const show = (Piece: ReturnType<typeof ready<{ name: string }>>) =>
  render(
    <Suspense fallback="hueco">
      <Piece name="Ada" />
    </Suspense>,
  );

it('draws at once what has already arrived', async () => {
  const load = vi.fn(() => Promise.resolve(Hello));
  const Piece = ready(load);
  await Piece.preload();
  await Piece.preload();

  show(Piece);

  expect(screen.getByText('Ada')).toBeDefined();
  expect(load).toHaveBeenCalledTimes(1);
});

it('waits for what has not, also after a failed attempt', async () => {
  const load = vi.fn(() => Promise.resolve(Hello)).mockRejectedValueOnce(new Error('gone'));
  const Piece = ready(load);
  await expect(Piece.preload()).resolves.toBeUndefined();

  show(Piece);

  expect(screen.getByText('hueco')).toBeDefined();
  expect(await screen.findByText('Ada')).toBeDefined();
  expect(load).toHaveBeenCalledTimes(2);
});
