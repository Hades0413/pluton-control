// @vitest-environment jsdom
import { cleanup, fireEvent, screen, waitFor, within } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';
import type { PcStatus } from '../../bindings/PcStatus';
import { accessibilityProblems } from '../../test/axe';
import { fakeData } from '../../test/fixtures';
import { renderApp } from '../../test/render';
import { createFakeTransport } from '../../transport/fake';
import { bytes, uptime } from './format';

afterEach(() => {
  cleanup();
  window.location.hash = '';
});

const status: PcStatus = {
  disks: [
    { mount: '/', total: 500e9, available: 200e9 },
    { mount: '/media/…/Datos', total: 1e12, available: 50e9 },
  ],
  memory: { total: 16e9, available: 8e9 },
  uptimeSecs: 90_000,
  rebootRequired: true,
  updates: { lines: ['<b>12 updates</b>'], writtenAt: 1_700_000_000 },
};

function open(enabled: boolean, pcStatus: PcStatus = status, hash = '#/pc') {
  const data = fakeData();
  data.settings.preferences.myPc = enabled;
  data.pcStatus = pcStatus;
  return renderApp(createFakeTransport(data), hash);
}

const menu = () =>
  within(screen.getByRole('navigation', { name: 'Secciones' }))
    .getAllByRole('link')
    .map((link) => link.textContent);

describe('this computer', () => {
  it('writes sizes and times', () => {
    expect([bytes(1.5e12, 'es'), bytes(200e9, 'es'), bytes(5e6, 'es')]).toEqual([
      '1,5 TB',
      '200 GB',
      '5 MB',
    ]);
    expect(uptime(90_000, 'en')).toBe('1 day 1 hr');
    expect(uptime(300, 'en')).toBe('5 min');
  });

  it('is off by default: not in the menu and nothing is read until it is turned on', async () => {
    const { transport } = open(false);
    await screen.findByText(/«Mi PC» está apagado/);

    expect(menu()).not.toContain('Mi PC');
    expect(transport.calls).not.toContain('pc');
    expect(screen.getByText(/\/var\/run\/reboot-required/)).toBeDefined();

    fireEvent.click(screen.getByRole('button', { name: 'Activar Mi PC' }));

    await screen.findByText('Hace falta reiniciar');
    expect(menu()).toContain('Mi PC');
    expect(transport.calls).toContain('pc');
  });

  it('shows what it read, system text as text, and says when space runs low', async () => {
    open(true);
    await screen.findByText('Hace falta reiniciar');

    expect(screen.getByText('<b>12 updates</b>')).toBeDefined();
    expect(screen.getAllByText('Queda poco')).toHaveLength(1);
    expect(screen.getAllByRole('progressbar')).toHaveLength(3);
    await expect(accessibilityProblems()).resolves.toEqual([]);
  });

  it('says what it cannot know instead of guessing', async () => {
    open(true, { disks: [], memory: null, uptimeSecs: null, rebootRequired: null, updates: null });

    expect(await screen.findAllByText('No se puede saber en este equipo.')).toHaveLength(3);
    expect(screen.getByText(/^No hay un aviso del sistema/)).toBeDefined();
    expect(screen.queryByText('No hace falta reiniciar')).toBeNull();
  });

  it('keeps nothing and asks nothing once the screen is left', async () => {
    const { client, transport } = open(true);
    await screen.findByText('Hace falta reiniciar');

    window.location.hash = '#/repos';
    await screen.findByRole('heading', { level: 1, name: 'Repos' });

    await waitFor(() => expect(client.getQueryCache().findAll({ queryKey: ['pc'] })).toEqual([]));
    const reads = transport.calls.filter((call) => call === 'pc').length;
    expect(reads).toBe(1);
  });

  it('does not read on other screens', async () => {
    const { transport } = open(true, status, '#/today');
    await screen.findByRole('heading', { level: 1, name: 'Hoy' });
    expect(transport.calls).not.toContain('pc');
  });

  it('warns below 15 % free and keeps the explanation folded', async () => {
    const disks = [
      { mount: '/bajo', total: 100e9, available: 14e9 },
      { mount: '/holgado', total: 100e9, available: 20e9 },
    ];
    open(true, { ...status, disks });
    await screen.findByText('Hace falta reiniciar');

    expect(screen.getByText('86 % ocupado')).toBeDefined();
    expect(screen.getAllByText('Queda poco')).toHaveLength(1);
    const what = screen.getByRole('button', { name: 'Qué lee Mi PC' });
    expect(what.getAttribute('aria-expanded')).toBe('false');
    expect(screen.queryByText(/reboot-required/)).toBeNull();
  });
});
