// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen, within } from '@testing-library/react';
import { I18nextProvider } from 'react-i18next';
import { QueryClientProvider } from '@tanstack/react-query';
import { afterEach, describe, expect, it } from 'vitest';
import { createQueryClient } from '../app/queries';
import { SessionContext, SessionStore } from '../app/session';
import { i18n } from '../i18n';
import '../test/render';
import { fakeData } from '../test/fixtures';
import { createFakeTransport } from '../transport/fake';
import { TransportContext } from '../transport/transport';
import { FoldedNames } from './NameList';

afterEach(cleanup);

const LABEL = 'Repos';

const show = (count: number) =>
  render(
    <I18nextProvider i18n={i18n}>
      <QueryClientProvider client={createQueryClient()}>
        <TransportContext value={createFakeTransport(fakeData())}>
          <SessionContext value={new SessionStore()}>
            <FoldedNames
              id="test"
              label={LABEL}
              items={Array.from({ length: count }, (_, index) => `repo-${index}`)}
              itemKey={(name) => name}
              name={(name) => name}
            >
              {(name) => name}
            </FoldedNames>
          </SessionContext>
        </TransportContext>
      </QueryClientProvider>
    </I18nextProvider>,
  );

describe('FoldedNames', () => {
  it('shows a few names as they are', () => {
    show(12);
    expect(screen.getByRole('list', { name: 'Repos' }).children).toHaveLength(12);
    expect(screen.queryByRole('button')).toBeNull();
  });

  it('folds many, then pages them and filters by name', () => {
    show(105);
    expect(screen.queryByRole('list')).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: 'Ver los 105' }));
    const names = () =>
      within(screen.getByRole('list', { name: 'Repos' })).getAllByRole('listitem');
    expect(names()).toHaveLength(25);
    fireEvent.change(screen.getByRole('searchbox', { name: 'Buscar en: Repos' }), {
      target: { value: 'REPO-10' },
    });
    expect(names()).toHaveLength(6);
  });
});
