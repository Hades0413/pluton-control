/**
 * El punto por el que la apariencia llega al documento. En WebKitGTK `prefers-color-scheme` no sigue al sistema (medido
 * en T0): el esquema llega desde Rust (portal de escritorio). Antes de pintar, la ventana ya trae estos atributos.
 */
import type { ColorScheme } from '../bindings/ColorScheme';
import type { Preferences } from '../bindings/Preferences';
import type { Theme } from '../bindings/Theme';

export type ThemeName = Exclude<Theme, 'system'>;

/** El tamaño con el que las medidas de `tokens.css` valen lo que dicen. */
export const BASE_FONT_SIZE = 14;

export function resolveTheme(preference: Theme, system: ColorScheme | null): ThemeName {
  if (preference !== 'system') {
    return preference;
  }
  return system ?? 'hades';
}

/** Con comillas y con la del sistema detrás: si la elegida desaparece, se ve esa. */
function family(name: string, fallback: string): string {
  return `"${name.replace(/["\\]/g, '')}", ${fallback}`;
}

export function applyAppearance(preferences: Preferences, system: ColorScheme | null): void {
  const root = document.documentElement;
  root.dataset['theme'] = resolveTheme(preferences.theme, system);
  root.dataset['density'] = preferences.density;
  root.lang = preferences.language;
  // Todo está en `rem`: escalar la raíz escala el resto en proporción.
  root.style.fontSize = `${(preferences.fontSize * 100) / BASE_FONT_SIZE}%`;
  for (const [token, name, fallback] of [
    ['--font-ui', preferences.fontUi, 'system-ui, sans-serif'],
    ['--font-mono', preferences.fontMono, 'ui-monospace, monospace'],
  ] as const) {
    if (name === null) {
      root.style.removeProperty(token);
    } else {
      root.style.setProperty(token, family(name, fallback));
    }
  }
}
