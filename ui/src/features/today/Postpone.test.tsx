// @vitest-environment jsdom
/** Posponer en «Hoy», etiquetar, excluir y los ajustes de avisos. */
import { cleanup, fireEvent, screen, waitFor, within } from '@testing-library/react';
import axe from 'axe-core';
import { afterEach, describe, expect, it } from 'vitest';
import { renderApp } from '../../test/render';
import { synthetic, REAL_SIZE } from '../../test/synthetic';
import { createFakeTransport } from '../../transport/fake';

afterEach(cleanup);

const small = () =>
  createFakeTransport(
    synthetic({ ...REAL_SIZE, secrets: 1, critical: 2, high: 0, green: 0, now: 2_000_000_000 }),
  );

const rows = () => [...document.querySelectorAll<HTMLElement>('[data-row]')];
const ready = () => waitFor(() => expect(rows().length).toBeGreaterThan(0));
const button = (name: string | RegExp) => screen.getByRole('button', { name });

async function violations() {
  const found = await axe.run(document.body, {
    rules: { 'color-contrast': { enabled: false } },
  });
  return found.violations.map((each) => each.id);
}

describe('postpone', () => {
  it('takes an item out, says it, undoes it and recovers it from its view', async () => {
    const { transport } = renderApp(small());
    await ready();
    const before = transport.data.today.items.length;
    fireEvent.click(rows()[0]!);
    // Un secreto no se puede ocultar sin fecha.
    await screen.findByRole('button', { name: '1 semana' });
    expect(screen.queryByRole('button', { name: /hasta que cambie/i })).toBeNull();
    expect(screen.getByText(/no cambia nada en GitHub/)).toBeTruthy();

    fireEvent.click(button('1 semana'));
    await screen.findByText('1 pospuesto. En GitHub no ha cambiado nada.');
    expect(transport.data.today.items).toHaveLength(before - 1);
    await screen.findByText('1 pospuesto u oculto, sin contar.');
    expect(await violations()).toEqual([]);

    fireEvent.click(button('Deshacer'));
    await waitFor(() => expect(transport.data.today.items).toHaveLength(before));
    await waitFor(() => expect(screen.queryByText(/pospuesto u oculto/)).toBeNull());

    fireEvent.click(rows()[0]!);
    fireEvent.click(await screen.findByRole('button', { name: '1 día' }));
    fireEvent.click(await screen.findByRole('button', { name: /Pospuestos u ocultos \(1\)/ }));
    expect(await violations()).toEqual([]);
    fireEvent.click(button(/^Recuperar example/));
    await waitFor(() => expect(transport.data.today.items).toHaveLength(before));
  });

  it('never says all good while something is postponed', async () => {
    const data = small().data;
    const [item] = data.today.items;
    data.today = {
      ...data.today,
      items: [],
      priorities: data.today.priorities.map((each) => ({ ...each, count: 0 })),
      postponed: [{ item: item!, until: null }],
      postponedCount: 1,
      allGood: true,
    };
    renderApp(createFakeTransport(data));
    await screen.findByText('Nada más a la vista: hay 1 pospuesto.');
    expect(screen.queryByText('Todo bien.')).toBeNull();
  });

  it('opens the item of a pressed notice', async () => {
    const { transport } = renderApp(small(), '#/settings');
    await screen.findByRole('heading', { name: 'Avisos del escritorio' });
    const last = transport.data.today.items.at(-1)!;

    transport.emitOpenToday(last.key);

    const panel = await waitFor(() => {
      const found = document.querySelector<HTMLElement>('[data-panel]');
      expect(found).not.toBeNull();
      return found!;
    });
    expect(within(panel).getByRole('group', { name: 'Posponer' })).toBeTruthy();
  });
});

describe('rules and notices', () => {
  it('labels, excludes after confirming and removes the exclusion', async () => {
    const { transport } = renderApp(small(), '#/settings');
    await screen.findByRole('heading', { name: 'Etiquetas y exclusiones' });
    const labels = () => screen.getByRole('group', { name: 'Etiquetas de example-org' });
    await screen.findByRole('group', { name: 'Etiquetas de example-org' });
    fireEvent.click(within(labels()).getByRole('checkbox', { name: 'cliente' }));
    await waitFor(() =>
      expect(transport.data.settings.labelRules?.labels).toContainEqual({
        scope: { owner: 'example-org', repo: null },
        label: 'client',
      }),
    );

    fireEvent.click(button('Excluir example-org'));
    const dialog = screen.getByRole('dialog');
    expect(within(dialog).getByText(/Es distinto de ocultar/)).toBeTruthy();
    expect(transport.calls).not.toContain('setExclusion');
    expect(await violations()).toEqual([]);
    fireEvent.click(within(dialog).getByRole('button', { name: 'Excluir' }));

    fireEvent.click(await screen.findByRole('button', { name: /Quitar exclusión: example-org/ }));
    await waitFor(() =>
      expect(transport.data.settings.labelRules?.excluded).not.toContainEqual({
        owner: 'example-org',
        repo: null,
      }),
    );
  });

  it('turns classes, names and quiet hours on and off', async () => {
    const { transport } = renderApp(small(), '#/settings');
    const notices = () => transport.data.settings.preferences.notices;
    const box = (name: RegExp | string) => screen.getByRole('checkbox', { name });
    await screen.findByRole('heading', { name: 'Avisos del escritorio' });
    expect(notices().repoNames).toBe(false);

    fireEvent.click(box('Alertas críticas'));
    await waitFor(() => expect(notices().muted).toEqual(['criticalAlert']));
    fireEvent.click(box(/Incluir el nombre/));
    await waitFor(() => expect(notices().repoNames).toBe(true));
    fireEvent.click(box('Horario de silencio'));
    fireEvent.change(await screen.findByLabelText('Desde'), { target: { value: '23:30' } });
    await waitFor(() => expect(notices().quiet).toEqual({ from: 1410, to: 480 }));
    expect(await violations()).toEqual([]);
    fireEvent.click(box('Avisar de lo nuevo'));
    await waitFor(() => expect(screen.queryByRole('checkbox', { name: /Alertas/ })).toBeNull());
  });
});
