import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
import { I18nextProvider } from 'react-i18next';
import { App } from './App';
import { i18n } from './i18n';
import './styles/global.css';
import './styles/tokens.css';
import { tauriTransport } from './transport/tauri';
import { TransportContext } from './transport/transport';

const queryClient = new QueryClient();
const root = document.getElementById('root');

if (!root) {
  throw new Error('Missing #root element');
}

createRoot(root).render(
  <StrictMode>
    <I18nextProvider i18n={i18n}>
      <QueryClientProvider client={queryClient}>
        <TransportContext value={tauriTransport}>
          <App />
        </TransportContext>
      </QueryClientProvider>
    </I18nextProvider>
  </StrictMode>,
);
