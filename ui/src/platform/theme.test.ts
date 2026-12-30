// @vitest-environment jsdom
import { defaultInterface } from '../transport/fake';
import { afterEach, expect, it } from 'vitest';
import type { Preferences } from '../bindings/Preferences';
import { applyAppearance, resolveTheme } from './theme';

afterEach(() => {
  document.documentElement.removeAttribute('style');
});

it('follows the system only when asked to', () => {
  expect(resolveTheme('system', 'light')).toBe('light');
  expect(resolveTheme('system', 'dark')).toBe('dark');
  expect(resolveTheme('system', null)).toBe('hades');
  expect(resolveTheme('hades', 'light')).toBe('hades');
});

it('applies the preferences to the document', () => {
  const root = document.documentElement;
  const preferences: Preferences = {
    theme: 'light',
    language: 'en',
    density: 'compact',
    fontSize: 16,
    fontUi: 'Example "Sans"',
    fontMono: null,
    hiddenOwners: [],
    customTheme: null,
    myPc: false,
    checkUpdates: true,
    notices: { enabled: true, muted: [], repoNames: false, quiet: null },
    interface: defaultInterface(),
  };

  applyAppearance(preferences, null);

  expect(root.dataset).toMatchObject({ theme: 'light', density: 'compact' });
  expect(root.lang).toBe('en');
  expect(Number.parseFloat(root.style.fontSize)).toBeCloseTo(114.29, 1);
  expect(root.style.getPropertyValue('--font-ui')).toBe('"Example Sans", system-ui, sans-serif');

  applyAppearance({ ...preferences, fontUi: null }, null);
  expect(root.style.getPropertyValue('--font-ui')).toBe('');
});
