// @vitest-environment jsdom
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { cleanup, render, screen } from '@testing-library/react';
import { I18nextProvider } from 'react-i18next';
import { afterEach, describe, expect, it } from 'vitest';
import { App } from './App';
import { i18n } from './i18n';
import { createFakeTransport } from './transport/fake';
import { TransportContext, type Transport } from './transport/transport';

function renderApp(transport: Transport) {
  render(
    <I18nextProvider i18n={i18n}>
      <QueryClientProvider client={new QueryClient()}>
        <TransportContext value={transport}>
          <App />
        </TransportContext>
      </QueryClientProvider>
    </I18nextProvider>,
  );
}

afterEach(cleanup);

describe('App', () => {
  it('shows the title and the version in Spanish', async () => {
    renderApp(createFakeTransport({ name: 'name', version: '1.2.3' }));

    expect(screen.getByRole('heading', { name: 'Plutón Control' })).toBeDefined();
    expect(screen.getByText('Cargando…')).toBeDefined();
    expect(await screen.findByText('Versión 1.2.3')).toBeDefined();
  });

  it('announces a failure instead of staying silent', async () => {
    renderApp({ appInfo: () => Promise.reject(new Error('boom')) });

    expect((await screen.findByRole('alert')).textContent).toBe(
      'No se pudo obtener la versión de la aplicación.',
    );
  });
});
