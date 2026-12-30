/** Lleva las preferencias guardadas al documento y al idioma, también cuando cambian desde fuera. */
import { useEffect } from 'react';
import { useTranslation } from 'react-i18next';
import { setLanguage } from '../i18n';
import { applyAppearance } from '../platform/theme';
import { useSettings, useThemes } from './queries';

export function useAppearance(): void {
  const { data } = useSettings();
  const { i18n } = useTranslation();
  const chosen = data?.preferences.customTheme ?? null;
  const themes = useThemes(chosen !== null);
  // Mientras se lee no se toca; si no está o ya no vale, el de serie.
  const custom =
    chosen === null || themes.isError
      ? null
      : themes.data && (themes.data.themes.find((entry) => entry.id === chosen)?.theme ?? null);
  useEffect(() => {
    if (!data) {
      return;
    }
    applyAppearance(data.preferences, data.systemScheme, custom);
    if (i18n.language !== data.preferences.language) {
      void setLanguage(data.preferences.language);
    }
  }, [data, custom, i18n]);
}
