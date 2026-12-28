import { QueryClientProvider } from '@tanstack/react-query';
import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
import { I18nextProvider } from 'react-i18next';
import { App } from './app/App';
import { createQueryClient } from './app/queries';
import { i18n, setLanguage } from './i18n';
import './styles/tokens.css';
import './styles/global.css';
import { tauriTransport } from './transport/tauri';
import { TransportContext } from './transport/transport';

// La ventana ya trae el tema y el idioma guardados: que los primeros textos salgan en ese idioma.
const texts = document.documentElement.lang === 'en' ? setLanguage('en') : Promise.resolve();

const root = document.getElementById('root');

if (!root) {
  throw new Error('Missing #root element');
}

const app = createRoot(root);
// Si los textos no cargan, se pinta en español antes que no pintar nada.
void texts.finally(() => {
  app.render(
    <StrictMode>
      <I18nextProvider i18n={i18n}>
        <QueryClientProvider client={createQueryClient()}>
          <TransportContext value={tauriTransport}>
            <App />
          </TransportContext>
        </QueryClientProvider>
      </I18nextProvider>
    </StrictMode>,
  );
});
