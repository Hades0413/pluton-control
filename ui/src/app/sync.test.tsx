// @vitest-environment jsdom
import { cleanup, fireEvent, screen, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';
import { fakeData } from '../test/fixtures';
import { renderApp } from '../test/render';
import { createFakeTransport } from '../transport/fake';

afterEach(cleanup);

const button = () => screen.findByRole<HTMLButtonElement>('button', { name: 'Actualizar ahora' });

describe('«Actualizar ahora»', () => {
  it('says when the core ignores it', async () => {
    const data = fakeData();
    data.syncRequest = { accepted: false, retryAfterSecs: 12 };
    renderApp(createFakeTransport(data));
    fireEvent.click(await button());

    expect(
      await screen.findByText('Ya se pidió hace un momento. Podrás repetirlo en 12 segundos.'),
    ).toBeDefined();
  });

  it('follows what the core says it is doing', async () => {
    const data = fakeData();
    const transport = createFakeTransport(data);
    renderApp(transport);
    const sync = await button();
    expect(sync.disabled).toBe(false);

    transport.data.syncActivity = { syncing: true, refreshing: true };
    transport.emitSyncChanged();
    await waitFor(() => expect(sync.disabled).toBe(true));

    transport.data.syncActivity = { syncing: false, refreshing: false };
    transport.emitSyncChanged();
    await waitFor(() => expect(sync.disabled).toBe(false));
  });
});
