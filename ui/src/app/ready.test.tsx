// @vitest-environment jsdom
import { cleanup, render, screen } from '@testing-library/react';
import { afterEach, expect, it, vi } from 'vitest';
import { ErrorBoundary } from './ErrorBoundary';
import { ready } from './ready';

afterEach(cleanup);

const Hello = ({ name }: { name: string }) => <p>{name}</p>;
const show = (Piece: ReturnType<typeof ready<{ name: string }>>) => render(<Piece name="Ada" />);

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
  const Piece = ready(load, () => 'hueco');
  await expect(Piece.preload()).resolves.toBeUndefined();

  show(Piece);

  expect(screen.getByText('hueco')).toBeDefined();
  expect(await screen.findByText('Ada')).toBeDefined();
  expect(load).toHaveBeenCalledTimes(2);
});

it('does not hold back what comes after it, as `lazy` would for 300 ms', async () => {
  const Piece = ready(() => Promise.resolve(Hello));
  const started = performance.now();
  show(Piece);
  await screen.findByText('Ada', undefined, { interval: 5 });
  expect(performance.now() - started).toBeLessThan(250);
});

it('leaves what cannot be loaded to the error boundary', async () => {
  const silence = vi.spyOn(console, 'error').mockImplementation(() => undefined);
  const Piece = ready<{ name: string }>(() => Promise.reject(new Error('gone')));
  render(
    <ErrorBoundary>
      <Piece name="Ada" />
    </ErrorBoundary>,
  );
  expect(await screen.findByRole('alert')).toBeDefined();
  silence.mockRestore();
});
