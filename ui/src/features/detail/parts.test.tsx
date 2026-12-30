// @vitest-environment jsdom
/** Las piezas de los detalles: lo largo se pliega y se abre. */
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { I18nextProvider } from 'react-i18next';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { i18n } from '../../i18n';
import es from '../../locales/es.json';
import { Folded } from './parts';

i18n.addResourceBundle('es', 'translation', es);

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

const LONG = 'text';

const show = () =>
  render(
    <I18nextProvider i18n={i18n}>
      <Folded>{LONG}</Folded>
    </I18nextProvider>,
  );

describe('long text', () => {
  it('offers to see it all only when it is cut', () => {
    show();
    expect(screen.queryByRole('button')).toBeNull();
    cleanup();
    vi.spyOn(Element.prototype, 'scrollHeight', 'get').mockReturnValue(900);
    vi.spyOn(Element.prototype, 'clientHeight', 'get').mockReturnValue(400);

    show();
    const button = screen.getByRole('button', { name: 'Ver todo' });
    expect(button.getAttribute('aria-expanded')).toBe('false');
    fireEvent.click(button);

    expect(screen.getByRole('button', { name: 'Ver menos' }).getAttribute('aria-expanded')).toBe(
      'true',
    );
  });
});
