// @vitest-environment jsdom
import { cleanup, fireEvent, screen, within } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';
import { renderApp } from '../../test/render';
import { REAL_SIZE, synthetic } from '../../test/synthetic';
import { createFakeTransport } from '../../transport/fake';

afterEach(() => {
  cleanup();
  window.location.hash = '';
});

const open = () =>
  renderApp(createFakeTransport(synthetic({ ...REAL_SIZE, now: Math.floor(Date.now() / 1000) })));

describe('the detail panel', () => {
  it('does not exist until something is chosen, and returns to the button that opened it', async () => {
    open();
    const plan = await screen.findByRole('region', { name: 'Empieza por esto' });
    expect(screen.queryByRole('complementary')).toBeNull();
    const [button] = within(plan).getAllByRole('button', { name: /^Ver/ });
    button!.focus();

    fireEvent.click(button!);
    fireEvent.click(await screen.findByRole('button', { name: 'Cerrar detalle' }));

    expect(screen.queryByRole('complementary')).toBeNull();
    expect(document.activeElement).toBe(button);
  });

  it('knows whether it is being used with a pointer or a keyboard', async () => {
    open();
    await screen.findByRole('region', { name: 'Empieza por esto' });

    fireEvent.pointerDown(document.body);
    expect(document.documentElement.dataset['input']).toBe('pointer');
    fireEvent.keyDown(document.body, { key: 'ArrowDown' });
    expect(document.documentElement.dataset['input']).toBe('keyboard');
  });
});
