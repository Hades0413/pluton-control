// @vitest-environment jsdom
import { cleanup, fireEvent, screen, waitFor } from '@testing-library/react';
import axe from 'axe-core';
import { afterEach, describe, expect, it } from 'vitest';
import { fakeData } from '../../test/fixtures';
import { renderApp } from '../../test/render';
import { createFakeTransport } from '../../transport/fake';

afterEach(cleanup);

function newer(supported: boolean) {
  const data = fakeData();
  data.updateStatus = {
    currentVersion: '0.2.0',
    automatic: true,
    checkedAt: null,
    result: {
      state: 'available',
      version: '9.0.0',
      publishedAt: null,
      notes: '',
      notesTruncated: false,
      url: 'https://github.com/example-org/alpha/releases/tag/v9.0.0',
    },
  };
  data.updateInstall = { supported, downloading: false, ready: null };
  return createFakeTransport(data);
}

const download = () => screen.findByRole('button', { name: 'Descargar 9.0.0' });

describe('updating the application', () => {
  it('downloads only when asked, then opens with the installer and says what was checked', async () => {
    const transport = newer(true);
    renderApp(transport);
    const action = await download();
    expect(transport.calls).not.toContain('downloadUpdate');

    action.focus();
    fireEvent.click(action);

    const open = await screen.findByRole('button', { name: 'Abrir con el instalador' });
    // El mismo botón: el foco sigue en él.
    expect(document.activeElement).toBe(open);
    expect(screen.getByText(/No demuestra quién lo compiló/)).toBeDefined();
    expect(screen.getByText(/^gh attestation verify ~\/\.cache.*9\.0\.0_amd64\.deb/)).toBeDefined();
    const { violations } = await axe.run(document.body, {
      rules: { 'color-contrast': { enabled: false } },
    });
    expect(violations).toEqual([]);

    fireEvent.click(open);
    await waitFor(() => expect(transport.calls).toContain('openUpdate'));
  });

  it('offers no download when the application was not installed from the package', async () => {
    renderApp(newer(false));
    expect(await screen.findByText(/no se instaló desde el paquete/)).toBeDefined();
    expect(screen.queryByRole('button', { name: 'Descargar 9.0.0' })).toBeNull();
  });

  it('says why a download was discarded, and nothing when it was cancelled', async () => {
    const transport = newer(true);
    transport.failures.downloadUpdate = 'updateUnverified';
    renderApp(transport);
    fireEvent.click(await download());
    expect(await screen.findByRole('alert')).toBeDefined();

    transport.failures.downloadUpdate = 'cancelled';
    fireEvent.click(await download());
    await waitFor(() => expect(screen.queryByRole('alert')).toBeNull());
  });

  it('can be cancelled while it downloads', async () => {
    const transport = newer(true);
    transport.downloadUpdate = (onProgress) => {
      onProgress({ received: 40, total: 100 });
      return new Promise(() => undefined);
    };
    renderApp(transport);
    fireEvent.click(await download());

    expect(await screen.findByText('40 %')).toBeDefined();
    fireEvent.click(screen.getByRole('button', { name: 'Cancelar descarga' }));
    await waitFor(() => expect(transport.calls).toContain('cancelUpdateDownload'));
    expect(await download()).toBeDefined();
  });
});
