// @vitest-environment jsdom
/** «Hoy» más claro: un solo mensaje, filas distinguibles, consejo según la clave, filtros y agrupación. */
import { cleanup, fireEvent, screen, waitFor, within } from '@testing-library/react';
import axe from 'axe-core';
import { afterEach, describe, expect, it } from 'vitest';
import type { DataStatus } from '../../bindings/DataStatus';
import type { InboxItem } from '../../bindings/InboxItem';
import type { SecretCode } from '../../bindings/SecretCode';
import type { SyncError } from '../../bindings/SyncError';
import { secretCode, secretDetail } from '../../test/details';
import { renderApp } from '../../test/render';
import { REAL_SIZE, synthetic, type Shape } from '../../test/synthetic';
import { createFakeTransport, type FakeData } from '../../transport/fake';

afterEach(() => {
  cleanup();
  window.location.hash = '';
});

const now = () => Math.floor(Date.now() / 1000);
const data = (shape: Partial<Shape> = {}) => synthetic({ ...REAL_SIZE, now: now(), ...shape });
const open = (value: FakeData = data()) => renderApp(createFakeTransport(value));

type Secret = Extract<InboxItem, { kind: 'leakedSecret' }>;
type Alert = Extract<InboxItem, { kind: 'dependencyAlert' }>;
const secrets = (value: FakeData) =>
  value.today.items.filter((item): item is Secret => item.kind === 'leakedSecret');
const alerts = (value: FakeData) =>
  value.today.items.filter((item): item is Alert => item.kind === 'dependencyAlert');

const rows = () => [...document.querySelectorAll<HTMLElement>('[data-row]')];
const region = (name: RegExp) => screen.getByRole('region', { name });
const counters = () => screen.findByRole('group', { name: 'Filtrar por prioridad' });
const counter = async (name: RegExp) => within(await counters()).getByRole('button', { name });
const field = () => screen.findByRole<HTMLInputElement>('searchbox', { name: 'Filtrar avisos' });
const panel = () => screen.findByRole('complementary', { name: /^(?!Detalle$)/ });

/** Hace fallar una fuente después de su última lectura. */
function fail(value: FakeData, accountId: string, resource: string, error: SyncError) {
  const source = value.dataStatus.sources.find(
    (each) => each.accountId === accountId && each.resource === resource,
  )!;
  source.lastError = { error, at: now() };
  value.dataStatus.complete = false;
  return source;
}

const notice = () => document.querySelector<HTMLElement>('[data-state]')!;

describe('one main message about the data', () => {
  it('calls an isolated failure what it is, in one sentence and without alarm', async () => {
    const value = data();
    fail(value, '2', 'secretAlerts', 'slow');
    open(value);

    expect(await screen.findByText('Faltan las alertas de secretos de example-org.')).toBeDefined();
    expect(within(notice()).getByText('Falta algo por leer')).toBeDefined();
    expect(within(notice()).getByText(/GitHub ha tardado demasiado/)).toBeDefined();
    expect(within(notice()).getByText(/Lo que ves de eso se leyó/)).toBeDefined();
    expect(within(notice()).getByRole('button', { name: 'Reintentar' })).toBeDefined();
    expect(screen.queryByText('Datos incompletos')).toBeNull();
    expect(screen.queryByText('Al día')).toBeNull();
    expect(notice().dataset['urgent']).toBeUndefined();
    expect(notice().dataset['tone']).toBe('neutral');
  });

  it('warns once a failure has lasted more than an hour', async () => {
    const value = data();
    fail(value, '2', 'secretAlerts', 'slow').lastOk = now() - 3700;
    open(value);

    await screen.findByText(/Faltan las alertas de secretos/);
    expect(notice().dataset['tone']).toBe('warning');
  });

  it('folds several missing data and unfolds them on request', async () => {
    const value = data();
    fail(value, '2', 'secretAlerts', 'slow');
    fail(value, '2', 'runs', 'server');
    open(value);

    fireEvent.click(await within(document.body).findByRole('button', { name: 'Ver cuáles' }));
    expect(within(notice()).getAllByRole('listitem')).toHaveLength(2);
  });

  it('says offline only when nothing was read after the network failed', async () => {
    const value = data();
    fail(value, '2', 'runs', 'network');
    value.dataStatus.sources[0]!.lastOk = now() + 60;
    open(value);

    expect(await screen.findByText('Falta algo por leer')).toBeDefined();
    expect(screen.queryByText('Sin conexión')).toBeNull();
  });

  it('turns red and says what to do when the person has to act', async () => {
    const value = data();
    fail(value, '1', 'repos', 'unauthorized');
    open(value);

    expect(await screen.findByText(/GitHub rechaza el token/)).toBeDefined();
    expect(notice().dataset['urgent']).toBe('true');
    expect(within(notice()).getByRole('link', { name: 'Ir a Ajustes' })).toBeDefined();
  });

  it('does not present earlier failures as current while a refresh is attended', async () => {
    const value = data();
    fail(value, '2', 'runs', 'server');
    const { transport } = open(value);
    await screen.findByText(/Faltan las ejecuciones/);

    transport.data.syncActivity = { syncing: true, refreshing: true, done: 0, total: 0 };
    transport.emitSyncChanged();

    await waitFor(() => expect(screen.queryByText(/Faltan las ejecuciones/)).toBeNull());
    expect(screen.queryByText('Falta algo por leer')).toBeNull();
  });

  it('never says up to date while something is missing', async () => {
    const value = data();
    value.dataStatus.complete = false;
    open(value);

    expect(await screen.findByText('Datos incompletos')).toBeDefined();
    expect(screen.queryByText('Al día')).toBeNull();
  });
});

describe('secrets that can be told apart', () => {
  it('shows the path, names the row with all of it, and finds it by it', async () => {
    const value = data();
    const [first, second] = secrets(value);
    Object.assign(first!, { path: 'mobile/android/app/google-services.json', line: 32 });
    Object.assign(second!, { path: null, line: null, number: 3 });
    open(value);
    await counters();

    expect(
      screen.getByRole('button', { name: /mobile\/android\/app\/google-services\.json:32/ }),
    ).toBeDefined();
    expect(within(region(/^Secretos filtrados/)).getAllByText('Alerta #3')).toHaveLength(1);

    fireEvent.change(await field(), { target: { value: 'android/app' } });
    await waitFor(() => expect(rows()).toHaveLength(1));
  });
});

describe('advice for a Firebase key', () => {
  const firebase = () => {
    const value = data({ secrets: 1 });
    Object.assign(secrets(value)[0]!, {
      secretType: 'Google API Key',
      path: 'app/google-services.json',
      line: 18,
    });
    value.secretAlert = {
      ...secretDetail(now()),
      secretType: 'Google API Key',
      provider: 'Google',
      publiclyLeaked: null,
      pushProtectionBypassed: null,
      locations: [{ ...secretDetail(now()).locations[0]!, path: 'app/google-services.json' }],
      moreLocations: false,
    };
    const code = secretCode(now()) as Extract<SecretCode, { state: 'shown' }>;
    value.secretCode = { ...code, title: 'Version9', author: 'Ana Ejemplo' };
    return value;
  };

  it('asks to check it, without calling it harmless nor contradicting itself', async () => {
    open(firebase());
    await counters();
    const plan = region(/^Empieza por esto/);
    expect(
      within(plan).getByRole('heading', { name: /^Comprueba 1 clave de Google/ }),
    ).toBeDefined();
    fireEvent.click(rows()[0]!);
    const detail = await panel();

    expect(
      await within(detail).findByText('Puede no ser un secreto, pero compruébalo.'),
    ).toBeDefined();
    expect(within(detail).getByText(/Generative Language API/)).toBeDefined();
    expect(within(detail).queryByText(/^Rota:/)).toBeNull();
    expect(within(detail).queryByText(/Cualquiera que vea el código/)).toBeNull();
    expect(await within(detail).findByText(/Comprueba qué permite usar\./)).toBeDefined();
    expect(within(detail).queryByText(/Revócala ya/)).toBeNull();
    // Nada que no esté ya arriba: el bloque no sale, y el número va junto al subtítulo.
    expect(within(detail).queryByRole('heading', { name: 'La alerta' })).toBeNull();
    expect(within(detail).getByText(/, Secreto filtrado, #1$/)).toBeDefined();
    await waitFor(() =>
      expect(detail.textContent).toMatch(
        /Commit «Version9», de Ana Ejemplo, \d+ \p{L}+(?: \d{4})?, hace 2 días/u,
      ),
    );
  });

  it('keeps only what adds something in the alert block', async () => {
    const value = firebase();
    value.secretAlert!.pushProtectionBypassed = true;
    open(value);
    await counters();
    fireEvent.click(rows()[0]!);
    const detail = await panel();

    expect(await within(detail).findByRole('heading', { name: 'La alerta' })).toBeDefined();
    expect(within(detail).getByText('Protección de envío')).toBeDefined();
    for (const repeated of ['Tipo', 'Proveedor', 'Estado', 'Ubicaciones', 'Número']) {
      expect(within(detail).queryByText(repeated)).toBeNull();
    }
  });

  it('keeps the first of the plan highlighted with a detail open', async () => {
    open(firebase());
    await counters();
    const primary = () =>
      [...document.querySelectorAll('button')].filter((each) => each.className.includes('primary'));
    expect(primary()).toHaveLength(1);

    fireEvent.click(rows()[0]!);
    await panel();

    await waitFor(() =>
      expect(primary().some((each) => region(/^Empieza por esto/).contains(each))).toBe(true),
    );
  });
});

describe('unknown figures', () => {
  const unknown = (gaps: DataStatus['gaps']) => {
    const value = data({ secrets: 0, critical: 0, broken: 0, deployments: 0 });
    value.today.data.gaps = gaps;
    // Sin avisos de token: su cero nunca es un «no se sabe».
    value.today.items = value.today.items.filter((item) => item.kind !== 'token');
    value.today.priorities.find((each) => each.priority === 'token')!.count = 0;
    return value;
  };

  it('says why, only for what has gaps or failures, and leads to the fix', async () => {
    const value = unknown([
      { resource: 'secretAlerts', reason: 'noPermission', repos: 12 },
      { resource: 'runs', reason: 'notSynced', repos: 3 },
    ]);
    const source = value.today.data.sources.find((each) => each.resource === 'dependabotAlerts')!;
    source.lastError = { error: 'server', at: now() };
    open(value);
    const group = await counters();

    const entries = within(group)
      .getAllByRole('listitem')
      .map((each) => each.textContent);

    expect(entries).toContain('Secretos filtradossin permiso en 12 reposCómo arreglarlo');
    expect(entries).toContain('CI rota en la rama principalaún leyendo');
    expect(entries).toContain('Alertas críticasno se ha podido leer');
    // Sin huecos ni fallos, un cero no se enseña; los avisos de token salen de datos locales.
    expect(entries.join()).not.toMatch(/Despliegue|Caducidad/);
    expect(within(group).getByRole('link', { name: 'Cómo arreglarlo' }).getAttribute('href')).toBe(
      '#/settings',
    );
  });
});

describe('order and filters', () => {
  it('keeps the plan above the field and both in place while typing', async () => {
    open();
    const input = await field();
    const plan = region(/^Empieza por esto/);
    expect(plan.compareDocumentPosition(input) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    const before = plan.textContent;
    input.focus();

    fireEvent.change(input, { target: { value: 'zzz' } });

    await screen.findByText('Nada de lo abierto coincide con el filtro.');
    expect(plan.isConnected).toBe(true);
    expect(plan.textContent).toBe(before);
    expect(document.activeElement).toBe(input);
  });

  it('filters by priority from the counters, and back', async () => {
    open();
    const critical = await counter(/Alertas críticas/);
    expect(screen.queryByRole('combobox', { name: 'Gravedad' })).toBeNull();

    fireEvent.click(critical);

    await waitFor(() => expect(screen.getByText('12 de 136 avisos')).toBeDefined());
    expect(critical.getAttribute('aria-pressed')).toBe('true');
    expect(screen.queryByRole('region', { name: /^Secretos filtrados/ })).toBeNull();
    // Los demás contadores siguen diciendo lo suyo.
    expect((await counter(/Alertas altas/)).textContent).toContain('87');

    fireEvent.click(critical);
    await waitFor(() => expect(region(/^Secretos filtrados/)).toBeDefined());
    expect(critical.getAttribute('aria-pressed')).toBe('false');
  });

  it('clears a filter that hides what the plan opens', async () => {
    open();
    fireEvent.click(await counter(/PR en verde/));
    await waitFor(() => expect(screen.queryByRole('region', { name: /^Secretos/ })).toBeNull());

    fireEvent.click(
      within(region(/^Empieza por esto/)).getAllByRole('button', { name: /^Ver/ })[0]!,
    );

    expect((await panel()).textContent).toContain('1 de 136');
  });

  it('keeps what was saved before meaning the same', async () => {
    const value = data();
    value.settings.preferences.interface.views = [
      { name: 'Mine', screen: 'today', filters: { only: 'critical' } },
    ];
    open(value);

    fireEvent.click(await screen.findByRole('button', { name: 'Vista Mine' }));

    await waitFor(() => expect(screen.getByText('17 de 136 avisos')).toBeDefined());
    expect(
      screen.getByRole('button', { name: 'Vista Solo críticos' }).getAttribute('aria-pressed'),
    ).toBe('true');
  });

  it('calls the two searches by different names', async () => {
    open();

    expect(await field()).toBeDefined();
    expect(screen.getByRole('button', { name: 'Ir a…' })).toBeDefined();
  });

  it('offers to group only when there is more than one alert', async () => {
    const value = data();
    const [alert] = value.today.items.filter(
      (item) => item.kind === 'dependencyAlert' && item.severity === 'critical',
    );
    value.today.items = [alert!];
    value.today.priorities = value.today.priorities.map((each) => ({
      ...each,
      count: each.priority === 'criticalAlert' ? 1 : 0,
    }));
    open(value);

    await screen.findByRole('region', { name: /^Alerta/ });
    expect(screen.queryByRole('group', { name: /^Agrupar/ })).toBeNull();
  });

  it('leaves the reason of a recommended section to its help', async () => {
    open();
    await counters();
    const section = () => region(/^Secretos filtrados/);
    expect(within(section()).queryByText(/Cualquiera que vea el código/)).toBeNull();
    fireEvent.click(within(section()).getByRole('button', { name: /¿Qué es un secreto/ }));
    expect(within(section()).getByText(/Cualquiera que vea el código/)).toBeDefined();
    // Las que no están arriba sí lo dicen.
    expect(within(region(/^Alertas altas/)).getByText(/se acumulan/)).toBeDefined();
  });
});

describe('grouping alerts', () => {
  const libraries = () => {
    const value = data({ critical: 4, high: 8 });
    alerts(value).forEach((item, index) => {
      item.package = item.severity === 'high' && index % 2 === 0 ? 'left-lib' : 'right-lib';
    });
    return value;
  };
  const choice = (section: RegExp, name: string) =>
    within(region(section)).getByRole('button', { name });
  const groups = (section: RegExp) =>
    within(region(section))
      .getAllByRole('button')
      .filter(
        (each) => each.hasAttribute('aria-expanded') && /alertas/.test(each.textContent ?? ''),
      );

  it('goes by library for high and by repository for critical, and remembers a change', async () => {
    open(libraries());
    await counters();

    expect(choice(/^Alertas altas/, 'Librería').getAttribute('aria-pressed')).toBe('true');
    expect(choice(/^Alertas críticas/, 'Repositorio').getAttribute('aria-pressed')).toBe('true');
    const [library] = groups(/^Alertas altas/);
    expect(library!.textContent).toMatch(/(left|right)-lib4 alertas en \d+ repositorios?/);
    fireEvent.click(library!);
    for (const row of rows().filter((each) => region(/^Alertas altas/).contains(each))) {
      expect(row.textContent).toMatch(/example-(org|user)/);
    }

    fireEvent.click(choice(/^Alertas altas/, 'Repositorio'));
    window.location.hash = '#/repos';
    window.dispatchEvent(new HashChangeEvent('hashchange'));
    await screen.findByRole('list', { name: 'Repos' });
    window.location.hash = '#/today';
    window.dispatchEvent(new HashChangeEvent('hashchange'));
    await counters();
    expect(choice(/^Alertas altas/, 'Repositorio').getAttribute('aria-pressed')).toBe('true');
  });

  it('postpones only the group, says how many, and unfolds downwards', async () => {
    const { transport } = open(libraries());
    await counters();
    const [postpone] = await within(region(/^Alertas altas/)).findAllByRole('button', {
      name: /^Posponer estos 4 avisos de (left|right)-lib$/,
    });
    expect(postpone!.getAttribute('aria-expanded')).toBe('false');
    const before = transport.data.today.items.length;

    fireEvent.click(postpone!);
    expect(postpone!.getAttribute('aria-expanded')).toBe('true');
    fireEvent.click(within(region(/^Alertas altas/)).getByRole('button', { name: '1 día' }));

    await waitFor(() => expect(transport.data.today.items).toHaveLength(before - 4));
  });

  it('steps through the detail in the order on screen', async () => {
    open(libraries());
    await counters();
    fireEvent.click(groups(/^Alertas altas/)[0]!);
    const shown = () => rows().filter((each) => region(/^Alertas altas/).contains(each));
    fireEvent.click(shown()[0]!);

    fireEvent.click(await screen.findByRole('button', { name: 'Elemento siguiente' }));

    expect(shown()[1]!.getAttribute('aria-current')).toBe('true');
  });

  it('falls back to the repository without a library name, and has no violations', async () => {
    const value = libraries();
    alerts(value).forEach((item) => {
      item.package = '';
    });
    open(value);
    await counters();

    expect(groups(/^Alertas altas/)[0]!.textContent).toMatch(/^example-/);
    const { violations } = await axe.run(document.body, {
      rules: { 'color-contrast': { enabled: false } },
    });
    expect(violations.map(({ id }) => id)).toEqual([]);
  }, 30_000);
});
