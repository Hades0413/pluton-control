/**
 * El punto por el que entra el tema. En WebKitGTK `prefers-color-scheme` no sigue al sistema (medido en T0): en T10 el
 * esquema del sistema llegará desde Rust (portal de escritorio) como `system` de `resolveTheme`.
 */
export type ThemeName = 'hades' | 'light' | 'dark';
export type ColorScheme = 'light' | 'dark';
export type ThemePreference = ThemeName | 'system';

export function resolveTheme(preference: ThemePreference, system: ColorScheme | null): ThemeName {
  if (preference !== 'system') {
    return preference;
  }
  return system ?? 'hades';
}

export function applyTheme(theme: ThemeName): void {
  document.documentElement.dataset['theme'] = theme;
}
