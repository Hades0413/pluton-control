// @vitest-environment jsdom
import { cleanup, fireEvent, screen, within } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';
import type { TrendDay } from '../../bindings/TrendDay';
import { accessibilityProblems } from '../../test/axe';
import { fakeData } from '../../test/fixtures';
import { renderApp } from '../../test/render';
import { createFakeTransport } from '../../transport/fake';
import { ceiling, pointOf, series, windowDays } from './series';

afterEach(() => {
  cleanup();
  window.location.hash = '';
});

const TODAY = 20_000;

function day(offset: number, critical: number, more: Partial<TrendDay> = {}): TrendDay {
  return {
    day: TODAY - offset,
    scopeChanged: false,
    alerts: { critical, high: 4, medium: 2, low: 0, counted: 3, total: 3 },
    pullRequests: { value: 5, counted: 3, total: 3 },
    broken: { value: 1, counted: 2, total: 3 },
    ...more,
  };
}

const open = (days: TrendDay[]) => {
  const data = fakeData();
  data.trends = { today: TODAY, retentionDays: 400, days };
  return renderApp(createFakeTransport(data), '#/trends');
};

const figure = (name: string) => screen.getByRole('region', { name });

describe('series', () => {
  const days = [day(9, 8), day(3, 6, { scopeChanged: true }), day(1, 2), day(0, 3)];
  const found = new Map(days.map((each) => [each.day, each]));
  const trends = { today: TODAY, retentionDays: 400, days };

  it('starts at the first snapshot of the period and runs to today', () => {
    const window = windowDays(trends, '30');
    expect([window[0], window.at(-1), window.length]).toEqual([TODAY - 9, TODAY, 10]);
    expect(windowDays({ ...trends, days: [day(40, 1)] }, '30')).toEqual([]);
  });

  it('has no value, not a zero, where a day or a measure is missing', () => {
    expect(pointOf(undefined, 'critical')).toBeNull();
    expect(pointOf(day(0, 1, { alerts: null }), 'critical')).toBeNull();
    expect(pointOf(day(0, 0), 'critical')?.value).toBe(0);
  });

  it('compares only with days that counted the same', () => {
    const { latest, since } = series(windowDays(trends, '30'), found, 'critical');
    expect([latest?.point.value, since?.point.value]).toEqual([3, 6]);
    expect(since?.day).toBe(TODAY - 3);
  });

  it('rounds the top of the axis', () => {
    const top = (value: number) => ceiling([{ value, counted: 1, total: 1 }, null]);
    expect([top(0), top(3), top(7), top(10), top(11), top(480)]).toEqual([1, 5, 10, 10, 20, 500]);
  });
});

describe('trends page', () => {
  it('shows a gap as a gap, in the chart and in the table', async () => {
    open([day(3, 8), day(2, 7), day(0, 6)]);
    await screen.findByRole('heading', { name: 'Alertas críticas' });

    const critical = figure('Alertas críticas');
    expect(critical.querySelectorAll('[data-gap]')).toHaveLength(1);
    // Dos tramos: la línea no cruza el hueco.
    expect(critical.querySelector('[data-line]')?.getAttribute('d')?.match(/M/g)).toHaveLength(2);
    expect(screen.getByText(/^Falta 1 día/)).toBeDefined();

    fireEvent.click(screen.getByText('Ver los números en una tabla'));
    const table = await screen.findByRole('table');
    const rows = within(table).getAllByRole('row');
    expect(rows).toHaveLength(5);
    const missing = within(rows[2]!).getAllByRole('cell');
    expect(missing.map((cell) => cell.textContent)).toEqual(Array(6).fill('Sin datos'));
  });

  it('says what going up or down means, and marks a partial count', async () => {
    open([day(1, 4), day(0, 6)]);
    await screen.findByRole('heading', { name: 'Alertas críticas' });

    expect(screen.getAllByText(/^Si sube/)).toHaveLength(6);
    expect(within(figure('Alertas críticas')).getByText(/^2 más que el/)).toBeDefined();
    const broken = figure('Repos con la rama principal en rojo');
    expect(within(broken).getByText('Cuenta parcial: 2 de 3 repositorios.')).toBeDefined();
    expect(broken.querySelector('[data-partial]')?.getAttribute('d')).not.toBe('');
    expect(figure('PR abiertos').querySelector('[data-partial]')?.getAttribute('d')).toBe('');
    await expect(accessibilityProblems()).resolves.toEqual([]);
  });

  it('warns that earlier days are not recalculated when what is counted changed', async () => {
    open([day(2, 9), day(1, 2, { scopeChanged: true }), day(0, 2)]);

    expect(await screen.findByText(/Lo anterior no se recalcula/)).toBeDefined();
    expect(within(figure('Alertas críticas')).getByText(/^Igual que el/)).toBeDefined();
  });

  it('explains an empty history instead of drawing zeros', async () => {
    open([]);
    expect(await screen.findByText(/^Todavía no hay ninguna foto/)).toBeDefined();
    expect(screen.queryByRole('img')).toBeNull();
  });

  it('with a single day shows the figures and says when the chart will come', async () => {
    open([day(0, 6)]);

    expect(await screen.findByText(/^Todavía hay una sola foto/)).toBeDefined();
    expect(figure('Alertas críticas').textContent).toContain('6');
    expect(screen.queryByRole('img')).toBeNull();
  });
});
