// @vitest-environment jsdom
import { cleanup, fireEvent, screen, within } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';
import { renderApp } from '../../test/render';
import { REAL_SIZE, synthetic } from '../../test/synthetic';
import { createFakeTransport } from '../../transport/fake';

afterEach(() => {
  cleanup();
  window.location.hash = '';
});

const open = (data = synthetic({ ...REAL_SIZE, now: Math.floor(Date.now() / 1000) })) =>
  renderApp(createFakeTransport(data));
const plan = () => screen.findByRole('region', { name: 'Empieza por esto' });

describe('the first things to do', () => {
  it('shows three at most and opens the first item of the one chosen', async () => {
    open();
    const section = await plan();
    expect(within(section).getAllByRole('listitem')).toHaveLength(3);
    const [first] = within(section).getAllByRole('button', { name: /^Ver/ });

    fireEvent.click(first!);
    // Pulsarlo otra vez no cierra el detalle.
    fireEvent.click(first!);

    expect(await screen.findByRole('button', { name: 'Cerrar detalle' })).toBeDefined();
  });

  it('takes the repositories without Dependabot to Repos, already filtered', async () => {
    const data = synthetic({ ...REAL_SIZE, now: Math.floor(Date.now() / 1000) });
    data.today.items = data.today.items.filter((item) => item.kind === 'greenPullRequest');
    open(data);

    fireEvent.click(within(await plan()).getByRole('button', { name: /Activa Dependabot/ }));

    const chip = await screen.findByRole('button', { name: /^Sin vigilar/ });
    expect(chip.getAttribute('aria-pressed')).toBe('true');
  });
});
