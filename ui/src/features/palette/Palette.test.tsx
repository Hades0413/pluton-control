// @vitest-environment jsdom
import { act, cleanup, fireEvent, screen, waitFor, within } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';
import { accessibilityProblems } from '../../test/axe';
import { fakeData } from '../../test/fixtures';
import { renderApp } from '../../test/render';
import { createFakeTransport } from '../../transport/fake';
import { score } from './match';

afterEach(() => {
  cleanup();
  window.location.hash = '';
});

const ctrlK = () => fireEvent.keyDown(window, { key: 'k', ctrlKey: true });

async function openPalette(transport = createFakeTransport(fakeData()), hash = '') {
  renderApp(transport, hash);
  const button = await screen.findByRole('button', { name: /^Buscar/ });
  button.focus();
  fireEvent.click(button);
  const input = await screen.findByRole<HTMLInputElement>('combobox', { name: /^Buscar una/ });
  return { transport, button, input };
}

const options = () => within(screen.getByRole('listbox')).queryAllByRole('option');
const labels = () => options().map((option) => option.textContent);
const active = (input: HTMLInputElement) =>
  document.getElementById(input.getAttribute('aria-activedescendant') ?? '')?.textContent;
const type = (input: HTMLInputElement, value: string) =>
  fireEvent.change(input, { target: { value } });
const press = (input: HTMLInputElement, key: string) => fireEvent.keyDown(input, { key });
const dialog = () => screen.queryByRole('dialog', { name: 'Ir a o hacer' });

describe('matching', () => {
  it('ignores accents and capitals, needs every word and ranks the start first', () => {
    expect(score('Tema: Claro', 'CLÁRO teMA')).not.toBeNull();
    expect(score('Tema: Claro', 'claro oscuro')).toBeNull();
    expect(score('Repos', 'rep')).toBe(0);
    expect(score('Ir a Repos', 'rep')).toBe(1);
    expect(score('Ir a Repos', 'po')).toBe(2);
  });
});

describe('command palette', () => {
  it('names no repository nor owner while the labels file is broken', async () => {
    const transport = createFakeTransport(fakeData());
    transport.data.settings.labelsProblem = {
      file: 'labels',
      kind: 'syntax',
      line: 1,
      key: null,
    };
    await openPalette(transport, '#/settings');
    // Los ajustes llegan antes que la paleta; los repositorios se piden al abrirla.
    await waitFor(() => expect(transport.calls).toContain('repos'));
    await act(() => new Promise((resolve) => setTimeout(resolve, 50)));

    const names = screen.getAllByRole('option').map((option) => option.textContent);

    expect(names.filter((name) => /example-(org|user)/.test(name ?? ''))).toEqual([]);
  });

  it('opens with Ctrl+K and closes with it, giving the focus back', async () => {
    renderApp();
    const button = await screen.findByRole('button', { name: /^Buscar/ });
    button.focus();

    ctrlK();
    const input = await screen.findByRole('combobox', { name: /^Buscar una/ });
    expect(document.activeElement).toBe(input);
    await expect(accessibilityProblems()).resolves.toEqual([]);
    ctrlK();

    await waitFor(() => expect(dialog()).toBeNull());
    expect(document.activeElement).toBe(button);
  });

  it('does not open over another dialog', async () => {
    renderApp(undefined, '#/settings');
    fireEvent.click(await screen.findByRole('button', { name: 'Conectar cuenta' }));

    ctrlK();
    await act(() => new Promise((resolve) => setTimeout(resolve, 50)));

    expect(dialog()).toBeNull();
  });

  it('moves with the arrows, wraps around and runs with Enter', async () => {
    const { input } = await openPalette();
    const [first, second] = labels();
    expect(active(input)).toBe(first);

    press(input, 'ArrowDown');
    expect(active(input)).toBe(second);
    press(input, 'ArrowUp');
    press(input, 'ArrowUp');
    expect(active(input)).toBe(labels().at(-1));

    type(input, 'ir a ci');
    press(input, 'Enter');

    await screen.findByRole('heading', { level: 1, name: 'CI/CD' });
    expect(dialog()).toBeNull();
    await waitFor(() =>
      expect(document.activeElement).toBe(screen.getByRole('heading', { level: 1 })),
    );
  });

  it('offers only going, looking, refreshing and appearance: nothing destructive', async () => {
    const { input } = await openPalette();
    type(input, 'a');

    expect(labels().join(' ')).not.toMatch(
      /borr|elimin|desconect|exclu|quitar|restablec|cerrar sesión|pospon/i,
    );
    expect(labels()).not.toHaveLength(0);
  });

  it('opens a repository with its detail, whatever was filtered or selected', async () => {
    const data = fakeData();
    data.settings.preferences.interface.selectedOwner = 'example-user';
    const { input } = await openPalette(createFakeTransport(data));

    await waitFor(() => expect(labels()).toContain('example-org/beta'));
    type(input, 'BÉTA');
    fireEvent.click(screen.getByRole('option', { name: 'example-org/beta' }));

    await waitFor(() => expect(window.location.hash).toBe('#/repos'));
    await waitFor(() => expect(document.activeElement?.hasAttribute('data-panel')).toBe(true));
    expect(document.activeElement?.textContent).toContain('beta');
  });

  it('applies a saved view and a factory view', async () => {
    const data = fakeData();
    data.settings.preferences.interface.views = [
      { screen: 'repos', name: 'Míos alfa', filters: { search: 'alpha' } },
    ];
    const { input } = await openPalette(createFakeTransport(data));

    type(input, 'mios alfa');
    press(input, 'Enter');

    await screen.findByRole('heading', { level: 1, name: 'Repos' });
    const search = await screen.findByRole<HTMLInputElement>('searchbox');
    expect(search.value).toBe('alpha');
  });

  it('stays open and says why when GitHub was just asked', async () => {
    const data = fakeData();
    data.syncRequest = { accepted: false, retryAfterSecs: 30 };
    const { input, transport } = await openPalette(createFakeTransport(data));

    type(input, 'actualizar ahora');
    press(input, 'Enter');

    expect(await within(dialog()!).findByText(/30/)).toBeDefined();
    expect(transport.calls).toContain('syncNow');
    expect(dialog()).not.toBeNull();
  });

  it('shows the failure and stays open if an action fails', async () => {
    const transport = createFakeTransport(fakeData());
    transport.failures.syncNow = 'network';
    const { input } = await openPalette(transport);

    type(input, 'actualizar ahora');
    press(input, 'Enter');

    expect(await within(dialog()!).findByRole('alert')).toBeDefined();
  });

  it('changes the theme and the owner', async () => {
    const { input, transport, button } = await openPalette();
    type(input, 'tema claro');
    press(input, 'Enter');
    await waitFor(() => expect(transport.data.settings.preferences.theme).toBe('light'));
    await waitFor(() => expect(document.activeElement).toBe(button));

    fireEvent.click(button);
    const again = await screen.findByRole<HTMLInputElement>('combobox', { name: /^Buscar una/ });
    type(again, 'ver solo example-user');
    press(again, 'Enter');
    await waitFor(() =>
      expect(transport.data.settings.preferences.interface.selectedOwner).toBe('example-user'),
    );
  });

  it('says how many repositories are left out', async () => {
    const data = fakeData();
    const [first] = data.repos.repos;
    data.repos.repos = Array.from({ length: 8 }, (_, index) => ({
      ...structuredClone(first!),
      repo: { ...first!.repo, id: String(100 + index), name: `repo-${index}` },
    }));
    const { input } = await openPalette(createFakeTransport(data));

    expect(await screen.findByText('Hay 3 repositorios más: escribe su nombre.')).toBeDefined();
    expect(labels().filter((label) => label?.includes('/repo-'))).toHaveLength(5);
    type(input, 'repo-7');
    expect(labels()).toEqual([`${first!.repo.owner}/repo-7`]);
    type(input, 'nada de nada');
    expect(screen.getByText(/^Nada coincide/)).toBeDefined();
    expect(input.getAttribute('aria-expanded')).toBe('false');
  });
});
