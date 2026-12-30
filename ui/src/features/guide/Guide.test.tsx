// @vitest-environment jsdom
import { act, cleanup, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, describe, expect, it } from 'vitest';
import { i18n } from '../../i18n';
import en from '../../locales/en.json';
import { renderApp } from '../../test/render';
import * as english from './content.en';
import * as spanish from './content.es';
import { GUIDE_IDS } from './types';

i18n.addResourceBundle('en', 'translation', en);

afterEach(cleanup);

describe('guide', () => {
  it.each([
    ['es', spanish],
    ['en', english],
  ] as const)('%s: covers every section with labels that exist in the app', (language, content) => {
    const fixed = i18n.getFixedT(language);
    const t = ((key: string, options: Record<string, unknown> = {}) => {
      expect(i18n.exists(key, { lng: language, ...options }), key).toBe(true);
      return fixed(key, options);
    }) as unknown as typeof i18n.t;

    expect(content.default(t).map(({ id }) => id)).toEqual(GUIDE_IDS);
  });

  it('filters the sections ignoring accents and case, and says when none matches', async () => {
    const user = userEvent.setup();
    renderApp(undefined, '#/guide');
    const search = await screen.findByRole('searchbox', { name: 'Buscar en la guía' });
    const titles = () =>
      screen.queryAllByRole('heading', { level: 2 }).map((each) => each.textContent);

    await user.type(search, 'PALETA ATAJOS');
    expect(titles()).toEqual(['Atajos de teclado']);
    await user.clear(search);
    await user.type(search, 'telemetria');
    expect(titles()).toEqual(['Privacidad y seguridad']);

    await user.clear(search);
    await user.type(search, 'zzzz');
    expect(titles()).toEqual([]);
    await user.click(screen.getByRole('button', { name: 'Ver toda la guía' }));
    expect(titles()).toHaveLength(GUIDE_IDS.length);
  });

  it('opens the screens it talks about and the asked section', async () => {
    const user = userEvent.setup();
    renderApp(undefined, '#/guide');
    const index = await screen.findByRole('navigation', { name: 'Apartados de la guía' });

    await user.click(within(index).getByRole('button', { name: 'Privacidad y seguridad' }));
    expect(document.activeElement?.textContent).toBe('Privacidad y seguridad');
    expect(screen.getByRole('link', { name: 'Ir a Repos' }).getAttribute('href')).toBe('#/repos');

    await user.click(screen.getByRole('link', { name: 'Ir a Ajustes: Datos' }));
    await act(() => new Promise((resolve) => requestAnimationFrame(() => resolve(undefined))));
    expect(window.location.hash).toBe('#/settings');
  });
});
