// @vitest-environment jsdom
/** El recorrido con el teclado: todo lo que se puede hacer se alcanza con Tab y se activa sin ratón. */
import { cleanup, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, describe, expect, it } from 'vitest';
import { renderApp } from '../test/render';
import { REAL_SIZE, synthetic } from '../test/synthetic';
import { createFakeTransport } from '../transport/fake';
import { ROUTES } from './router';

afterEach(() => {
  cleanup();
  window.location.hash = '';
});

const open = (route: string) =>
  renderApp(
    createFakeTransport(synthetic({ ...REAL_SIZE, now: Math.floor(Date.now() / 1000) })),
    `#/${route}`,
  );

const READY = { today: 'Actualizado', repos: 'Lo urgente primero', ci: 'production: correcto' };

async function tour(user: ReturnType<typeof userEvent.setup>) {
  const reached = new Set<Element>();
  for (let presses = 0; presses < 600; presses += 1) {
    await user.tab();
    const active = document.activeElement;
    if (!active || active === document.body) {
      continue;
    }
    if (reached.has(active)) {
      break;
    }
    reached.add(active);
  }
  return reached;
}

describe('keyboard', () => {
  it.each(ROUTES)(
    '%s: Tab reaches every control, the skip link first',
    async (route) => {
      const user = userEvent.setup();
      open(route);
      await screen.findAllByText(route === 'settings' ? /^Versión/ : READY[route], {
        exact: false,
      });
      await screen.findByRole('main');

      const reached = await tour(user);

      const controls = [...document.querySelectorAll('button, a[href], input, select')].filter(
        (each) => !each.hasAttribute('disabled'),
      );
      expect(controls.filter((each) => !reached.has(each))).toEqual([]);
      expect([...reached][0]?.textContent).toBe('Saltar al contenido');
    },
    60_000,
  );

  it('opens a group and a dialog with Enter and Space, and returns the focus', async () => {
    const user = userEvent.setup();
    open('today');
    const [group] = await screen.findAllByRole('button', { expanded: false });
    group!.focus();
    await user.keyboard('{Enter}');
    expect(group!.getAttribute('aria-expanded')).toBe('true');
    await user.keyboard(' ');
    expect(group!.getAttribute('aria-expanded')).toBe('false');
    cleanup();

    open('settings');
    const connect = await screen.findByRole('button', { name: 'Conectar cuenta' });
    connect.focus();
    await user.keyboard('{Enter}');
    expect(document.activeElement).toBe(screen.getByLabelText('Propietario'));
    screen.getByRole('button', { name: 'Cancelar' }).focus();
    await user.keyboard('{Enter}');
    expect(document.activeElement).toBe(connect);
  });
});
