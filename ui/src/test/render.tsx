import { QueryClientProvider } from '@tanstack/react-query';
import { configure, render } from '@testing-library/react';
import { I18nextProvider } from 'react-i18next';
import { App } from '../app/App';
import { createQueryClient } from '../app/queries';
import { i18n } from '../i18n';
import es from '../locales/es.json';
import { createFakeTransport, type FakeTransport } from '../transport/fake';
import { TransportContext } from '../transport/transport';
import { fakeData } from './fixtures';

i18n.addResourceBundle('es', 'translation', es);

// Las pantallas se cargan al visitarlas: con el equipo ocupado, un segundo no siempre basta.
configure({ asyncUtilTimeout: 10_000 });

/** jsdom no trae los diálogos: lo justo para abrirlos y cerrarlos. */
HTMLDialogElement.prototype.showModal = function showModal() {
  this.open = true;
};
HTMLDialogElement.prototype.close = function close() {
  if (this.open) {
    this.open = false;
    this.dispatchEvent(new Event('close'));
  }
};

// axe lo tantea para detectar iconos de fuente; jsdom no dibuja.
HTMLCanvasElement.prototype.getContext = () => null;

export function renderApp(transport: FakeTransport = createFakeTransport(fakeData()), hash = '') {
  window.location.hash = hash;
  const client = createQueryClient();
  const view = render(
    <I18nextProvider i18n={i18n}>
      <QueryClientProvider client={client}>
        <TransportContext value={transport}>
          <App />
        </TransportContext>
      </QueryClientProvider>
    </I18nextProvider>,
  );
  return { ...view, client, transport };
}
