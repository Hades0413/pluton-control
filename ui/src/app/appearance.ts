/** Lleva las preferencias guardadas al documento y al idioma, también cuando cambian desde fuera. */
import { useEffect } from 'react';
import { useTranslation } from 'react-i18next';
import { applyAppearance } from '../platform/theme';
import { useSettings } from './queries';

export function useAppearance(): void {
  const { data } = useSettings();
  const { i18n } = useTranslation();
  useEffect(() => {
    if (!data) {
      return;
    }
    applyAppearance(data.preferences, data.systemScheme);
    if (i18n.language !== data.preferences.language) {
      void i18n.changeLanguage(data.preferences.language);
    }
  }, [data, i18n]);
}
