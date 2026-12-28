import i18next from 'i18next';
import { initReactI18next } from 'react-i18next';
import es from './locales/es.json';

export const i18n = i18next.createInstance();

void i18n.use(initReactI18next).init({
  resources: { es: { translation: es } },
  lng: 'es',
  fallbackLng: 'es',
  initAsync: false,
  // React ya escapa el texto.
  interpolation: { escapeValue: false },
});

/** Cambia el idioma. Los textos que no son los de partida se cargan solo cuando se usan. */
export async function setLanguage(language: 'es' | 'en'): Promise<void> {
  if (language === 'en' && !i18n.hasResourceBundle('en', 'translation')) {
    const { default: en } = await import('./locales/en.json');
    i18n.addResourceBundle('en', 'translation', en);
  }
  await i18n.changeLanguage(language);
}
