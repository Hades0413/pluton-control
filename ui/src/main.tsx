import { QueryClientProvider } from '@tanstack/react-query';
import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
import { I18nextProvider } from 'react-i18next';
import { App } from './app/App';
import { firstPieces } from './app/pieces';
import { createQueryClient } from './app/queries';
import { i18n, setLanguage } from './i18n';
import './styles/tokens.css';
import './styles/global.css';
import { lazyTransport } from './transport/lazy';
import { TransportContext } from './transport/transport';

// La ventana ya trae el tema y el idioma guardados: que los primeros textos salgan en ese idioma.
const texts = setLanguage(document.documentElement.lang === 'en' ? 'en' : 'es');

// Se pide ya, a la vez que los textos: si no, el primer dato esperaría a los dos, uno detrás de otro. Un fallo se cuenta
// al pedir el dato.
const loading = import('./transport/tauri');
loading.catch(() => undefined);
const transport = lazyTransport(async () => (await loading).tauriTransport);

const root = document.getElementById('root');

if (!root) {
  throw new Error('Missing #root element');
}

const app = createRoot(root);
// Si los textos no cargan, se pinta con las claves antes que no pintar nada.
void Promise.allSettled([texts, firstPieces()]).then(() => {
  app.render(
    <StrictMode>
      <I18nextProvider i18n={i18n}>
        <QueryClientProvider client={createQueryClient()}>
          <TransportContext value={transport}>
            <App />
          </TransportContext>
        </QueryClientProvider>
      </I18nextProvider>
    </StrictMode>,
  );
});
