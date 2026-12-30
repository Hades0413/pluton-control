// @vitest-environment jsdom
import { cleanup, fireEvent, screen, waitFor, within } from '@testing-library/react';
import axe from 'axe-core';
import { afterEach, describe, expect, it } from 'vitest';
import { createFakeTransport, type FakeTransport } from '../../transport/fake';
import { fakeData } from '../../test/fixtures';
import { planningData } from '../../test/planning';
import { renderApp } from '../../test/render';

afterEach(() => {
  cleanup();
  window.location.hash = '';
});

function open(route: 'repos' | 'calendar' | 'today'): FakeTransport {
  const transport = createFakeTransport({ ...fakeData(), planning: planningData() });
  renderApp(transport, `#/${route}`);
  return transport;
}

async function view(name: string) {
  fireEvent.click(await screen.findByRole('button', { name }));
}

async function problems() {
  const { violations } = await axe.run(document.body, {
    rules: { 'color-contrast': { enabled: false } },
  });
  return violations.map(({ id, nodes }) => `${id}: ${nodes[0]?.html}`);
}

describe('best practices', () => {
  it('shows what is missing most, opens a repository and offers the missing file', async () => {
    open('repos');
    await view('Buenas prácticas');

    const rule = await screen.findByRole('button', { name: 'Rama principal protegida' });
    fireEvent.click(rule);
    expect(screen.getByText(/crea una regla para la rama principal/)).toBeDefined();
    await expect(problems()).resolves.toEqual([]);

    const list = screen.getByRole('list', { name: 'Por repositorio' });
    fireEvent.click(within(list).getByRole('button', { name: /example-tool/ }));
    const panel = screen.getByRole('complementary');
    expect(within(panel).getByText(/package-ecosystem/)).toBeDefined();
    // Lo que no se sabe va aparte, con su motivo.
    expect(within(panel).getByText(/tu plan de GitHub no lo ofrece/)).toBeDefined();
    await expect(problems()).resolves.toEqual([]);
  });

  it('changes the level of a rule and asks for a new read', async () => {
    const transport = open('repos');
    await view('Buenas prácticas');
    await view('Elegir qué se comprueba');

    fireEvent.change(screen.getByRole('combobox', { name: 'Rama principal protegida' }), {
      target: { value: 'off' },
    });
    await waitFor(() =>
      expect(screen.queryByRole('button', { name: 'Rama principal protegida' })).toBeNull(),
    );
    fireEvent.click(screen.getByRole('button', { name: 'Revisar ahora' }));
    await screen.findByText(/Leyendo GitHub/);
    expect(transport.calls).toContain('runAudit');
  });
});

describe('best practices rows', () => {
  it('say how many repositories meet each rule, in text and as a bar', async () => {
    open('repos');
    await view('Buenas prácticas');

    await screen.findByRole('button', { name: 'Rama principal protegida' });
    const [bar] = screen.getAllByRole('progressbar', { name: /^cumplen? \d+ de \d+/ });
    expect(bar).toBeDefined();
  });
});

describe('cleanup', () => {
  it('suggests, keeps and suggests again', async () => {
    open('repos');
    await view('Limpieza');

    await screen.findByText('Sin actividad hace 14 meses');
    await expect(problems()).resolves.toEqual([]);
    fireEvent.click(screen.getByRole('button', { name: 'Conservar: example-user/old-demo' }));

    await screen.findByRole('heading', { name: 'Los que quieres conservar' });
    fireEvent.click(
      screen.getByRole('button', { name: 'Volver a proponer: example-user/old-demo' }),
    );
    await waitFor(() =>
      expect(screen.queryByRole('heading', { name: 'Los que quieres conservar' })).toBeNull(),
    );
  });
});

describe('expiries', () => {
  it('lists them, refuses a key and saves a new one', async () => {
    open('calendar');

    await screen.findByText('Token de GitHub de example-user');
    await expect(problems()).resolves.toEqual([]);
    fireEvent.click(screen.getByRole('button', { name: 'Apuntar caducidad' }));
    const dialog = screen.getByRole('dialog', { name: 'Apuntar caducidad' });
    const name = within(dialog).getByRole('textbox', { name: 'Nombre' });
    fireEvent.change(name, { target: { value: 'ghp_exampleexample1234' } });
    fireEvent.change(within(dialog).getByLabelText('Caduca el'), {
      target: { value: '2030-01-02' },
    });
    fireEvent.click(within(dialog).getByRole('button', { name: 'Guardar' }));
    await within(dialog).findByText(/parece una clave/);
    await expect(problems()).resolves.toEqual([]);

    fireEvent.change(name, { target: { value: 'Certificado de ejemplo' } });
    fireEvent.click(within(dialog).getByRole('button', { name: 'Guardar' }));
    await screen.findByText('Certificado de ejemplo');
    expect(screen.queryByRole('dialog')).toBeNull();
  });

  it('groups them by urgency, the nearest first', async () => {
    open('calendar');
    await screen.findByText('Token de GitHub de example-user');

    const headings = screen.getAllByRole('heading', { level: 2 }).map((each) => each.textContent);
    expect(headings.indexOf('Pronto')).toBeGreaterThanOrEqual(0);
    expect(headings.indexOf('Pronto')).toBeLessThan(headings.indexOf('Más adelante'));
    expect(headings).not.toContain('Vencidas');
  });

  it('asks before deleting and exports to the chosen path', async () => {
    const transport = open('calendar');

    fireEvent.click(await screen.findByRole('button', { name: 'Exportar .ics' }));
    await screen.findByText(/guardadas en ~\/caducidades\.ics/);
    fireEvent.click(screen.getByRole('button', { name: 'Borrar: Dominio de ejemplo' }));
    expect(transport.calls).not.toContain('deleteExpiration');
    fireEvent.click(screen.getByRole('button', { name: 'Borrar caducidad' }));
    await waitFor(() => expect(screen.queryByText('Dominio de ejemplo')).toBeNull());
  });
});

describe('today', () => {
  it('shows what expires and takes to the calendar', async () => {
    const data = { ...fakeData(), planning: planningData() };
    data.today.items = [
      {
        kind: 'expiration',
        key: 'expiry:1',
        id: 1,
        name: 'Dominio de ejemplo',
        renewAt: 'registrador.example.test',
        date: '2030-01-02',
        daysLeft: 5,
      },
    ];
    data.today.priorities = data.today.priorities.map((each) => ({
      ...each,
      count: each.priority === 'token' ? 1 : 0,
    }));
    renderApp(createFakeTransport(data), '#/today');

    fireEvent.click((await screen.findAllByRole('button', { name: /Vence en 5 días/ }))[0]!);

    const panel = await screen.findByRole('complementary');
    await within(panel).findByText('registrador.example.test');
    expect(within(panel).getByRole('link', { name: 'Abrir Caducidades' })).toBeDefined();
    await expect(problems()).resolves.toEqual([]);
  });
});
