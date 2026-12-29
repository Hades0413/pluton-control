import i18next from 'i18next';
import { initReactI18next } from 'react-i18next';

export const i18n = i18next.createInstance();

void i18n.use(initReactI18next).init({
  resources: {},
  lng: 'es',
  fallbackLng: 'es',
  initAsync: false,
  // React ya escapa el texto.
  interpolation: { escapeValue: false },
});

const BUNDLES = {
  es: () => import('./locales/es.json'),
  en: () => import('./locales/en.json'),
};

/** Cambia el idioma. Los textos van en su propio trozo y se cargan solo los que se usan. */
export async function setLanguage(language: 'es' | 'en'): Promise<void> {
  if (!i18n.hasResourceBundle(language, 'translation')) {
    const { default: texts } = await BUNDLES[language]();
    i18n.addResourceBundle(language, 'translation', texts);
  }
  await i18n.changeLanguage(language);
}
