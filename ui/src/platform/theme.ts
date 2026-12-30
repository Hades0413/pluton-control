/**
 * El punto por el que la apariencia llega al documento. En WebKitGTK `prefers-color-scheme` no sigue al sistema (medido
 * en T0): el esquema llega desde Rust (portal de escritorio). Antes de pintar, la ventana ya trae estos atributos.
 */
import type { ColorScheme } from '../bindings/ColorScheme';
import type { Preferences } from '../bindings/Preferences';
import type { Theme } from '../bindings/Theme';
import type { ThemeColors } from '../bindings/ThemeColors';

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

/** Los colores de un tema propio sobre los de serie; `null` los quita. Ya vienen comprobados por el núcleo. */
export function applyColors(custom: ThemeColors | null): void {
  const { style } = document.documentElement;
  for (const property of [...style].filter((name) => name.startsWith('--color-'))) {
    style.removeProperty(property);
  }
  for (const [token, color] of Object.entries(custom?.colors ?? {})) {
    style.setProperty(`--color-${token}`, color ?? '');
  }
}

/**
 * `custom`: el tema propio en uso, `null` si no hay, o `undefined` mientras se lee (se deja lo que la ventana ya traía,
 * para que no parpadee).
 */
export function applyAppearance(
  preferences: Preferences,
  system: ColorScheme | null,
  custom: ThemeColors | null | undefined = null,
): void {
  const root = document.documentElement;
  if (custom !== undefined) {
    applyColors(custom);
    root.dataset['theme'] = custom?.base ?? resolveTheme(preferences.theme, system);
  }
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
