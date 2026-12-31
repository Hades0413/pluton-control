// @vitest-environment jsdom
import { cleanup, fireEvent, screen, waitFor, within } from '@testing-library/react';
import axe from 'axe-core';
import { afterEach, describe, expect, it } from 'vitest';
import { fakeData } from '../test/fixtures';
import { renderApp } from '../test/render';
import { createFakeTransport } from '../transport/fake';
import type { InterfacePreferences } from '../bindings/InterfacePreferences';
import type { Module } from '../bindings/Module';
import { groupStarts, orderedModules } from './remember';

afterEach(cleanup);

function remembering(change: Partial<InterfacePreferences> = {}) {
  const data = fakeData();
  Object.assign(data.settings.preferences.interface, change);
  return createFakeTransport(data);
}

const saved = (transport: ReturnType<typeof remembering>) =>
  transport.data.settings.preferences.interface;
const links = () =>
  within(screen.getByRole('navigation', { name: 'Secciones' }))
    .getAllByRole('link')
    .map((link) => link.textContent);

describe('what is remembered', () => {
  it('starts on the chosen screen, but an address already given wins', async () => {
    renderApp(remembering({ startScreen: 'repos' }));
    expect(await screen.findByRole('heading', { level: 1, name: 'Repos' })).toBeDefined();
  });

  it('keeps the address over the start screen', async () => {
    renderApp(remembering({ startScreen: 'repos' }), '#/ci');
    expect(await screen.findByRole('heading', { level: 1, name: 'CI/CD' })).toBeDefined();
  });

  it('does not start on a hidden section', async () => {
    renderApp(remembering({ startScreen: 'repos', hiddenModules: ['repos'] }));
    expect(await screen.findByRole('heading', { level: 1, name: 'Hoy' })).toBeDefined();
  });

  it('orders and hides the menu, never «Hoy» nor «Ajustes»', async () => {
    renderApp(remembering({ moduleOrder: ['ci'], hiddenModules: ['repos', 'today', 'settings'] }));
    await screen.findByRole('heading', { level: 1, name: 'Hoy' });
    expect(links()).toEqual([
      'CI/CD',
      'Hoy',
      'Pull requests',
      'Git local',
      'Caducidades',
      'Tendencias',
      'Guía',
      'Ajustes',
    ]);
  });

  it('titles the groups of the menu only while each one is whole', () => {
    const titled = (...first: Module[]) => [...groupStarts(orderedModules(first)).values()];
    expect(titled()).toEqual(['github', 'local', 'follow']);
    expect(titled('git')).toEqual([]);
    expect(titled('git', 'pc')).toEqual(['local', 'github', 'follow']);
  });

  it('restores the chosen owner and saves a new one', async () => {
    const transport = remembering({ selectedOwner: 'example-org' });
    renderApp(transport, '#/repos');
    const select = await screen.findByRole<HTMLSelectElement>('combobox', { name: 'Viendo' });
    await waitFor(() => expect(select.value).toBe('example-org'));

    fireEvent.change(select, { target: { value: 'example-user' } });

    await waitFor(() => expect(saved(transport).selectedOwner).toBe('example-user'));
  });

  it('lets the menu and the start screen be changed from Settings, with the keyboard', async () => {
    const transport = remembering();
    renderApp(transport, '#/settings');
    fireEvent.click(await screen.findByRole('button', { name: 'Bajar Hoy' }));
    await waitFor(() => expect(links()?.slice(0, 2)).toEqual(['Pull requests', 'Hoy']));

    fireEvent.click(screen.getByRole('checkbox', { name: 'CI/CD' }));
    await waitFor(() => expect(saved(transport).hiddenModules).toEqual(['ci']));
    expect(screen.getByRole<HTMLInputElement>('checkbox', { name: /^Hoy/ }).disabled).toBe(true);

    fireEvent.change(screen.getByRole('combobox', { name: 'Pantalla de inicio' }), {
      target: { value: 'repos' },
    });
    await waitFor(() => expect(saved(transport).startScreen).toBe('repos'));

    const section = document.querySelector<HTMLElement>('[aria-labelledby="menu"]')!;
    const { violations } = await axe.run(section, {
      rules: { 'color-contrast': { enabled: false } },
    });
    expect(violations).toEqual([]);
  });

  it('puts back what could not be saved and says it', async () => {
    const transport = remembering();
    transport.failures.setPreference = 'configNotSaved';
    renderApp(transport, '#/settings');
    fireEvent.click(await screen.findByRole('checkbox', { name: 'CI/CD' }));

    expect(await screen.findByRole('alert')).toBeDefined();
    await waitFor(() => expect(links()).toContain('CI/CD'));
  });
});
