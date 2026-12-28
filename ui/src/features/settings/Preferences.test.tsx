// @vitest-environment jsdom
import { cleanup, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, describe, expect, it } from 'vitest';
import { i18n } from '../../i18n';
import { fakeData } from '../../test/fixtures';
import { renderApp } from '../../test/render';
import { createFakeTransport } from '../../transport/fake';

afterEach(async () => {
  cleanup();
  document.documentElement.removeAttribute('style');
  await i18n.changeLanguage('es');
});

const root = document.documentElement;

describe('preferences', () => {
  it('saves and applies each change at once, with the keyboard', async () => {
    const user = userEvent.setup();
    const { transport } = renderApp(undefined, '#/settings');
    const theme = await screen.findByRole('combobox', { name: 'Tema' });
    theme.focus();
    expect(document.activeElement).toBe(theme);

    await user.selectOptions(theme, 'light');
    await waitFor(() => expect(root.dataset['theme']).toBe('light'));
    await user.selectOptions(screen.getByRole('combobox', { name: 'Tamaño de letra' }), '16');
    await waitFor(() => expect(Number.parseFloat(root.style.fontSize)).toBeGreaterThan(114));
    await user.selectOptions(screen.getByRole('combobox', { name: 'Densidad' }), 'compact');
    await waitFor(() => expect(root.dataset['density']).toBe('compact'));
    await user.selectOptions(screen.getByRole('combobox', { name: 'Idioma' }), 'en');
    expect(await screen.findByRole('heading', { name: 'Appearance' })).toBeTruthy();
    expect(root.lang).toBe('en');
    expect(transport.data.settings.preferences).toMatchObject({ theme: 'light', fontSize: 16 });

    await user.click(screen.getByRole('button', { name: 'Reset appearance' }));
    await waitFor(() => expect(root.dataset['theme']).toBe('hades'));
  });

  it('shows the error of a change that was not saved and keeps the value', async () => {
    const user = userEvent.setup();
    const transport = createFakeTransport(fakeData());
    transport.failures = { setPreference: 'configNotSaved' };
    renderApp(transport, '#/settings');

    const theme = await screen.findByRole('combobox', { name: 'Tema' });
    await user.selectOptions(theme, 'light');

    expect(await screen.findByText(/No se ha guardado/)).toBeTruthy();
    expect((theme as HTMLSelectElement).value).toBe('hades');
  });

  it('keeps a font that is no longer installed', async () => {
    const data = fakeData();
    data.settings.preferences.fontUi = 'Gone Sans';
    renderApp(createFakeTransport(data), '#/settings');

    const font = await screen.findByRole('combobox', { name: 'Fuente de la interfaz' });
    expect((font as HTMLSelectElement).value).toBe('Gone Sans');
    expect(screen.getByRole('option', { name: 'Gone Sans (no instalada)' })).toBeTruthy();
  });

  it('follows the system scheme that arrives later', async () => {
    const data = fakeData();
    data.settings.preferences.theme = 'system';
    data.settings.systemScheme = 'dark';
    const { transport } = renderApp(createFakeTransport(data), '#/settings');
    await waitFor(() => expect(root.dataset['theme']).toBe('dark'));

    transport.data.settings.systemScheme = 'light';
    transport.emitDataChanged();

    await waitFor(() => expect(root.dataset['theme']).toBe('light'));
  });
});

describe('startup', () => {
  it('offers starting hidden only when there is a tray', async () => {
    const user = userEvent.setup();
    const { transport } = renderApp(undefined, '#/settings');
    const autostart = await screen.findByRole<HTMLInputElement>('checkbox', {
      name: 'Abrir al iniciar sesión',
    });
    expect(autostart.checked).toBe(false);
    expect(screen.getByText(/al cerrar la ventana, la aplicación se cierra/)).toBeTruthy();

    await user.click(autostart);
    await waitFor(() => expect(autostart.checked).toBe(true));
    expect(screen.queryByRole('checkbox', { name: /quedarse en la bandeja/ })).toBeNull();

    transport.data.settings.trayAvailable = true;
    transport.emitDataChanged();
    const hidden = await screen.findByRole('checkbox', { name: /quedarse en la bandeja/ });
    await user.click(hidden);
    await waitFor(() => expect(transport.data.settings.autostart.mode).toBe('hidden'));
    await user.click(autostart);
    await waitFor(() => expect(transport.data.settings.autostart.mode).toBe('off'));
  });
});

describe('a broken labels file', () => {
  const broken = () => {
    const data = fakeData();
    data.settings.labelsProblem = { file: 'labels', kind: 'unknownKey', line: 3, key: 'exlude' };
    return createFakeTransport(data);
  };

  it.each(['', '#/repos', '#/ci'])('hides every datum on %s and says what to fix', async (hash) => {
    renderApp(broken(), hash);

    const alert = await screen.findByRole('alert');
    expect(alert.textContent).toContain('labels.toml, línea 3: clave desconocida (exlude).');
    expect(screen.queryByText(/example-org/)).toBeNull();
  });

  it('lists it in settings, next to the ignored preferences', async () => {
    const transport = broken();
    transport.data.settings.warnings = [
      { file: 'preferences', kind: 'invalidValue', line: 1, key: 'theme' },
    ];
    renderApp(transport, '#/settings');

    const list = await screen.findByRole('list', { name: 'Problemas en la configuración' });
    expect(within(list).getAllByRole('listitem')).toHaveLength(2);
    expect(list.textContent).toContain('config.toml, línea 1: valor no admitido (theme).');
  });

  it('does not keep showing what was there when the error arrives', async () => {
    const { transport } = renderApp(undefined, '#/repos');
    expect((await screen.findAllByText(/example-org/)).length).toBeGreaterThan(0);

    transport.failures = { repos: 'config' };
    transport.emitDataChanged();

    // En la cabecera siguen los nombres de las cuentas conectadas; del contenido no queda nada.
    await waitFor(() =>
      expect(within(screen.getByRole('main')).queryByText(/example-org/)).toBeNull(),
    );
  });
});
