// @vitest-environment jsdom
/** El detalle del núcleo, las fechas, los propietarios ocultos, el aviso de versión y lo de estrecho. */
import { act, cleanup, fireEvent, screen, waitFor, within } from '@testing-library/react';
import axe from 'axe-core';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { DependencyAlertDetail } from '../../bindings/DependencyAlertDetail';
import type { InboxItem } from '../../bindings/InboxItem';
import type { PullRequestDetail } from '../../bindings/PullRequestDetail';
import {
  alertDetail,
  availableUpdate,
  pullDetail,
  secretCode,
  secretDetail,
} from '../../test/details';
import { renderApp } from '../../test/render';
import { REAL_SIZE, synthetic } from '../../test/synthetic';
import { createFakeTransport, type FakeData, type FakeTransport } from '../../transport/fake';
import { secretAlertSchema, secretCodeSchema } from '../../transport/schemas';
import type { TransportErrorCode } from '../../transport/transport';
import { verdict } from './PullDetail';
import { SETTLE_MS } from './remote';

afterEach(() => {
  cleanup();
  window.location.hash = '';
});

const NOW = Math.floor(Date.now() / 1000);
const DAY = 86_400;

/** Una bandeja pequeña, todo de `example-org`, con un elemento de cada clase que interesa. */
function data(change: (data: FakeData) => void = () => undefined): FakeData {
  const fake = synthetic({ ...REAL_SIZE, now: NOW });
  fake.dependencyAlert = alertDetail(NOW);
  fake.secretAlert = secretDetail(NOW);
  fake.pullRequest = pullDetail(NOW);
  fake.secretCode = secretCode(NOW);
  change(fake);
  return fake;
}

function only(fake: FakeData, ...items: InboxItem[]) {
  const priority = {
    leakedSecret: 'leakedSecret',
    dependencyAlert: 'criticalAlert',
    brokenDefaultBranch: 'brokenDefaultBranch',
    failedDeployment: 'failedDeployment',
    greenPullRequest: 'greenPullRequest',
    token: 'token',
    expiration: 'token',
  } as const;
  fake.today.items = items;
  fake.today.priorities = fake.today.priorities.map((each) => ({
    ...each,
    count: items.filter((item) => priority[item.kind] === each.priority).length,
  }));
}

const repo = (id: string) => ({ id, owner: 'example-org', name: `project-${id}` });
const known = () => data().repos.repos[0]!.repo.id;
const alert = (id: string, number: number): InboxItem => ({
  kind: 'dependencyAlert',
  key: nextKey('dependencyAlert'),
  repo: { ...repo(id) },
  number,
  severity: 'critical',
  summary: `ALERT ${number}`,
  package: '',
  url: 'https://github.com/example-org/project',
  createdAt: NOW - DAY,
});

function open(fake: FakeData, hash = ''): FakeTransport {
  const transport = createFakeTransport(fake);
  renderApp(transport, hash);
  return transport;
}

const ready = () => screen.findByRole('group', { name: 'Filtrar por prioridad' });
const rows = () => [...screen.getByRole('main').querySelectorAll<HTMLElement>('[data-row]')];
const panel = () => screen.getByRole('complementary', { name: /^(?!Detalle$)/ });
const openFirst = async () => {
  await ready();
  fireEvent.click(rows()[0]!);
};
const problems = async () =>
  (
    await axe.run(document.body, { rules: { 'color-contrast': { enabled: false } } })
  ).violations.map(({ id }) => id);

const oneOfEach = (fake: FakeData) => {
  const item = <K extends InboxItem['kind']>(kind: K) =>
    fake.today.items.find((each) => each.kind === kind)!;
  only(fake, item('leakedSecret'), item('dependencyAlert'), item('greenPullRequest'));
};

let keys = 0;
const nextKey = (kind: string) => `${kind}:${(keys += 1)}`;

describe('the detail from the core', () => {
  it('puts the fixing version first, says how the dependency is used, and shows text as text', async () => {
    open(data((fake) => only(fake, alert(known(), 1))));

    await openFirst();

    expect(await screen.findByText(/DESCRIPTION-MARK/)).toBeDefined();
    const text = panel().textContent;
    expect(text).toContain(
      'Actualiza example-package a la versión 2.4.1 o posterior en web/pnpm-lock.yaml.',
    );
    // La versión que lo arregla es la primera cifra de la banda.
    expect(text.indexOf('La arregla2.4.1')).toBeGreaterThan(-1);
    expect(text.indexOf('La arregla2.4.1')).toBeLessThan(text.indexOf('Versiones afectadas'));
    expect(text).toContain('Dependencia transitiva');
    expect(text).toContain('Se usa en producción');
    expect(text).toContain('La descripción va recortada');
    expect(panel().querySelector('img')).toBeNull();
    await expect(problems()).resolves.toEqual([]);
  }, 30_000);

  it('puts an active and public secret first, with its locations', async () => {
    open(data(oneOfEach));

    await openFirst();

    expect(await screen.findByText('Activa: sigue funcionando. Revócala ya.')).toBeDefined();
    expect(screen.getByText('Expuesta públicamente')).toBeDefined();
    expect(screen.getByText('config/example.env:3')).toBeDefined();
    expect(panel().textContent).toContain('Commit abcdef0');
    expect(panel().textContent?.match(/commit/gi)).toHaveLength(1);
    expect(screen.getByText('Hay más ubicaciones en GitHub.')).toBeDefined();
    const text = panel().textContent;
    expect(text.indexOf('Activa')).toBeLessThan(text.indexOf('Qué hacer'));
    await expect(problems()).resolves.toEqual([]);
  }, 30_000);

  it('never presents an unknown validity as harmless', async () => {
    const fake = data(oneOfEach);
    fake.secretAlert!.validity = null;
    open(fake);

    await openFirst();

    expect(await screen.findByText(/trátala como activa/)).toBeDefined();
  });

  it('never lets the value of a secret reach the page', async () => {
    const SENTINEL = 'SECRET-VALUE-SENTINEL';
    const leaky = {
      ...secretDetail(NOW),
      secret: SENTINEL,
      locations: secretDetail(NOW).locations.map((each) => ({ ...each, secret: SENTINEL })),
    };
    // La puerta de la app real descarta lo que no está en el contrato.
    expect(JSON.stringify(secretAlertSchema.parse(leaky))).not.toContain(SENTINEL);
    const shown = secretCode(NOW);
    expect(
      JSON.stringify(secretCodeSchema.parse({ ...shown, raw: SENTINEL, secret: SENTINEL })),
    ).not.toContain(SENTINEL);
    // Y aunque llegara, la pantalla solo pinta los campos que conoce.
    const fake = data(oneOfEach);
    fake.secretAlert = leaky;
    open(fake);
    await openFirst();
    await screen.findByText('config/example.env:3');

    expect(document.documentElement.outerHTML).not.toContain(SENTINEL);
  });

  it('shows the alert and the file apart, each with its own link to GitHub', async () => {
    const fake = data(oneOfEach);
    fake.secretAlert!.locations[0]!.url = 'https://github.com/example-org/project/blob/abc/x';
    const transport = open(fake);
    await openFirst();
    await screen.findByRole('region', { name: 'Código de config/example.env' });

    const alert = screen.getByRole('heading', { name: 'La alerta' }).parentElement!;
    const file = screen.getByRole('heading', { name: 'El archivo' }).parentElement!;
    // La de la alerta es la acción principal, arriba del panel.
    expect(within(panel()).getByRole('button', { name: /^Ver la alerta en GitHub/ })).toBeDefined();
    expect(within(file).getByRole('button', { name: /^Ver el archivo en GitHub/ })).toBeDefined();
    expect(within(panel()).queryByRole('button', { name: /^Ver en GitHub/ })).toBeNull();
    // La ficha, sin nada vacío.
    for (const fact of ['Example Cloud', 'Más de 2', 'Se saltó']) {
      expect(alert.textContent).toContain(fact);
    }
    // Lo que ya se dice arriba no se repite.
    expect(alert.textContent).not.toContain('Abierta');
    expect(alert.textContent).not.toContain('Example API key');
    expect(alert.textContent).not.toContain('Otros repositorios');
    expect(alert.textContent).not.toContain('Resuelta');
    expect(alert.textContent).not.toContain('detail.');

    fireEvent.click(within(file).getByRole('button', { name: /^Ver el archivo en GitHub/ }));
    await waitFor(() => expect(transport.calls).toContain('openLink'));
  });

  it('shows the masked code as text, marks the flagged line and asks for more on demand', async () => {
    const transport = open(data(oneOfEach));
    await openFirst();

    const code = await screen.findByRole('region', { name: 'Código de config/example.env' });
    expect(code.tabIndex).toBe(0);
    expect(code.textContent).toContain('# <b>example</b>');
    expect(code.querySelector('b')).toBeNull();
    const [, flagged] = within(code).getAllByRole('listitem');
    expect(flagged!.hasAttribute('data-flagged')).toBe(true);
    expect(flagged!.textContent).toBe('3▶Línea señaladaAPI_KEY=••••••••');
    expect(panel().textContent).toMatch(
      /Commit «Add example settings», de Example Person, \d+ \p{L}+, hace 2 días/u,
    );
    expect(transport.calls.filter((call) => call.startsWith('secretCode@'))).toEqual([
      'secretCode@0+0',
    ]);
    await expect(problems()).resolves.toEqual([]);

    fireEvent.click(screen.getByRole('button', { name: 'Ver más líneas' }));
    await waitFor(() => expect(transport.calls).toContain('secretCode@0+1'));
  }, 30_000);

  it('asks for the code of the other locations only when told to', async () => {
    const fake = data(oneOfEach);
    const [first] = fake.secretAlert!.locations;
    fake.secretAlert!.locations.push({ ...first!, startLine: 9, endLine: 9 });
    const transport = open(fake);
    await openFirst();
    await screen.findByRole('region', { name: 'Código de config/example.env' });
    expect(transport.calls).not.toContain('secretCode@2+0');

    fireEvent.click(screen.getByRole('button', { name: 'Ver el código' }));

    await waitFor(() => expect(transport.calls).toContain('secretCode@2+0'));
  });

  it.each([
    ['notACommit', /no hay código que enseñar/],
    ['binary', /binario/],
    ['tooLarge', /demasiado grande/],
    ['noPermission', /permiso Contents/],
    ['gone', /ya no tiene esta versión/],
    ['mismatch', /no encaja/],
  ] as const)('says why there is no code: %s', async (reason, message) => {
    const fake = data(oneOfEach);
    fake.secretCode = { state: 'withheld', reason };
    open(fake);
    await openFirst();

    expect((await screen.findAllByText(message)).length).toBeGreaterThan(0);
    expect(screen.queryByRole('region', { name: /Código de/ })).toBeNull();
    // El resto del detalle sigue.
    expect(screen.getByText('config/example.env:3')).toBeDefined();
  });

  it('says whether a pull request can be merged, its CI from Actions and its files', async () => {
    const fake = data(oneOfEach);
    open(fake);
    await ready();

    fireEvent.click(rows()[2]!);

    expect(await screen.findByText(/Lo bloquean las reglas de main/)).toBeDefined();
    expect(screen.getByText('En verde')).toBeDefined();
    expect(screen.getByText(/Solo ejecuciones de GitHub Actions/)).toBeDefined();
    expect(screen.getByText('web/package.json')).toBeDefined();
    await expect(problems()).resolves.toEqual([]);
  }, 30_000);

  it.each<[Partial<PullRequestDetail>, string]>([
    [{ mergeState: 'clean' }, 'clean'],
    [{ mergeState: 'hasHooks' }, 'clean'],
    [{ mergeState: 'dirty' }, 'conflicts'],
    [{ mergeable: 'no', mergeState: 'unknown' }, 'conflicts'],
    [{ mergeState: 'behind' }, 'behind'],
    [{ mergeState: 'unstable' }, 'unstable'],
    [{ mergeState: 'blocked' }, 'blocked'],
    [{ draft: true, mergeState: 'clean' }, 'draft'],
    [{ state: 'merged' }, 'merged'],
    [{ state: 'closed' }, 'closed'],
    [{ mergeable: 'unknown', mergeState: 'clean' }, 'unknown'],
    [{ mergeState: 'unknown' }, 'unknown'],
  ])('reads the merge state %o as %s', (change, key) => {
    expect(verdict({ ...pullDetail(NOW), ...change }).key).toBe(key);
  });

  it.each<[TransportErrorCode, number, RegExp]>([
    ['notFound', 0, /Ya no existe o tu token no puede verlo/],
    ['forbidden', 0, /añade «Secret scanning alerts»/],
    ['forbidden', 1, /añade «Dependabot alerts»/],
    ['forbidden', 2, /añade «Pull requests»/],
    ['network', 0, /No se pudo conectar con GitHub/],
    ['rateLimited', 0, /ha limitado las peticiones/],
    ['keyringLocked', 0, /llavero está bloqueado/],
  ])('explains %s on the item %i', async (code, row, message) => {
    const transport = createFakeTransport(data(oneOfEach));
    transport.failures = { secretAlert: code, dependencyAlert: code, pullRequest: code };
    renderApp(transport);
    await ready();

    fireEvent.click(rows()[row]!);

    expect(await screen.findByText(message)).toBeDefined();
  });

  it('retries after a failure', async () => {
    const transport = createFakeTransport(data(oneOfEach));
    transport.failures = { secretAlert: 'network' };
    renderApp(transport);
    await openFirst();
    const retry = await screen.findByRole('button', { name: 'Reintentar' });

    transport.failures = {};
    fireEvent.click(retry);

    expect(await screen.findByText('config/example.env:3')).toBeDefined();
  });

  it('asks only for where the arrows stop, and never paints a late answer on another item', async () => {
    const fake = data((each) => only(each, ...[1, 2, 3].map((n) => alert(known(), n))));
    const transport = createFakeTransport(fake);
    const asked: { number: number; answer: (detail: DependencyAlertDetail) => void }[] = [];
    transport.dependencyAlert = (_repo, number) =>
      new Promise((answer) => asked.push({ number, answer }));
    renderApp(transport);
    await openFirst();
    await waitFor(() => expect(asked).toHaveLength(1));
    const reply = (index: number, mark: string) =>
      act(async () => {
        asked[index]!.answer({ ...alertDetail(NOW), description: mark });
        await Promise.resolve();
      });

    // De corrido hasta el tercero: por el segundo no se pregunta.
    fireEvent.keyDown(panel(), { key: 'ArrowDown' });
    fireEvent.keyDown(panel(), { key: 'ArrowDown' });
    await waitFor(() => expect(asked).toHaveLength(2));
    expect(asked.map(({ number }) => number)).toEqual([1, 3]);

    await reply(1, 'THIRD');
    await reply(0, 'FIRST-LATE');

    expect(await screen.findByText('THIRD')).toBeDefined();
    expect(screen.queryByText('FIRST-LATE')).toBeNull();
  });

  it('keeps each answer with its own item', async () => {
    const fake = data((each) => only(each, ...[1, 2].map((n) => alert(known(), n))));
    const transport = createFakeTransport(fake);
    transport.dependencyAlert = (_repo, number) =>
      Promise.resolve({ ...alertDetail(NOW), description: `ANSWER-${number}` });
    renderApp(transport);
    await openFirst();
    await screen.findByText('ANSWER-1');

    fireEvent.keyDown(panel(), { key: 'ArrowDown' });

    expect(screen.queryByText('ANSWER-1')).toBeNull();
    expect(await screen.findByText('ANSWER-2')).toBeDefined();
  });

  it('does not ask again on reopening, nor on every change of the data', async () => {
    const transport = open(data(oneOfEach));
    await openFirst();
    await screen.findByText('config/example.env:3');

    vi.useFakeTimers();
    act(() => transport.emitDataChanged());
    // De sobra para que, si se fuera a repetir, ya hubiera salido.
    await act(() => vi.advanceTimersByTimeAsync(SETTLE_MS * 2));
    vi.useRealTimers();
    fireEvent.keyDown(document.body, { key: 'Escape' });
    fireEvent.click(rows()[0]!);
    await screen.findByText('config/example.env:3');

    expect(transport.calls.filter((call) => call === 'secretAlert')).toHaveLength(1);
  });
});

describe('dates in the list', () => {
  const broken = (brokenSince: number | null, lastFailedAt: number | null): InboxItem => ({
    kind: 'brokenDefaultBranch',
    key: nextKey('brokenDefaultBranch'),
    repo: repo(`${brokenSince}-${lastFailedAt}`),
    runId: `${brokenSince}-${lastFailedAt}`,
    workflow: 'ci',
    branch: 'main',
    url: 'https://github.com/example-org/project',
    brokenSince,
    lastFailedAt,
  });

  it('never confuses since when it is broken with the last failure', async () => {
    open(
      data((fake) =>
        only(
          fake,
          broken(NOW - 5 * DAY, NOW - DAY),
          broken(null, NOW - 3 * DAY),
          broken(null, null),
        ),
      ),
    );
    await ready();

    const [since, last, neither] = rows().map((row) => row.closest('li')!.textContent);

    expect(since).toMatch(/rota desde \d+ \p{L}+(?: \d{4})?, hace 5 días/u);
    expect(since).not.toContain('último fallo');
    expect(last).toMatch(/último fallo \d+ \p{L}+(?: \d{4})?, hace 3 días/u);
    expect(last).not.toContain('rota desde');
    expect(neither).not.toMatch(/rota desde|último fallo|hace/);
  });

  it('says how long a pull request has been open, and nothing when unknown', async () => {
    const pull = (number: number, createdAt: number | null): InboxItem => ({
      kind: 'greenPullRequest',
      key: nextKey('greenPullRequest'),
      repo: repo(String(number)),
      number,
      title: 'Example',
      url: 'https://github.com/example-org/project',
      createdAt,
    });
    open(data((fake) => only(fake, pull(1, NOW - 4 * DAY), pull(2, null))));
    await ready();

    const [dated, unknown] = rows().map((row) => row.closest('li')!.textContent);

    expect(dated).toMatch(/abierto \d+ \p{L}+(?: \d{4})?, hace 4 días/u);
    expect(unknown).not.toMatch(/abierto|nunca/);
  });
});

describe('hidden owners', () => {
  const hide = (fake: FakeData, ...ids: string[]) => {
    fake.accounts.accounts = fake.accounts.accounts.map((account) => ({
      ...account,
      hidden: ids.includes(account.id),
    }));
    fake.settings.preferences.hiddenOwners = fake.accounts.accounts
      .filter((account) => account.hidden)
      .map((account) => account.owner);
    fake.today.data.hiddenOwners = ids.length;
    fake.repos.data.hiddenOwners = ids.length;
    fake.ci.data.hiddenOwners = ids.length;
  };

  it('sends the whole list, keeping the others, and can show them again', async () => {
    const fake = data((each) => {
      each.settings.preferences.hiddenOwners = ['example-gone'];
    });
    const transport = createFakeTransport(fake);
    const sent: unknown[] = [];
    const save = transport.setPreference.bind(transport);
    transport.setPreference = (change) => {
      sent.push(change);
      return save(change);
    };
    renderApp(transport, '#/settings');
    expect(await screen.findByText(/su cuenta y su token se conservan/)).toBeDefined();

    fireEvent.click(await screen.findByLabelText('Ocultar example-org'));
    await screen.findByText('Oculto');
    await waitFor(() =>
      expect(screen.getByLabelText<HTMLInputElement>('Ocultar example-org').disabled).toBe(false),
    );
    fireEvent.click(screen.getByLabelText('Ocultar example-org'));
    await waitFor(() => expect(screen.queryByText('Oculto')).toBeNull());

    expect(sent).toEqual([
      { key: 'hiddenOwners', value: ['example-gone', 'example-org'] },
      { key: 'hiddenOwners', value: ['example-gone'] },
    ]);
    expect(transport.calls).not.toContain('disconnectAccount');
  });

  it('goes back to all owners when the selected one is hidden', async () => {
    const transport = open(data());
    await ready();
    fireEvent.change(screen.getByLabelText('Viendo'), { target: { value: 'example-org' } });
    act(() => {
      window.location.hash = '#/settings';
      window.dispatchEvent(new HashChangeEvent('hashchange'));
    });
    fireEvent.click(await screen.findByLabelText('Ocultar example-org'));
    await screen.findByText('Oculto');
    fireEvent.click(screen.getByLabelText('Ocultar example-org'));
    await waitFor(() => expect(screen.queryByText('Oculto')).toBeNull());
    act(() => {
      window.location.hash = '#/today';
      window.dispatchEvent(new HashChangeEvent('hashchange'));
    });
    await ready();

    expect(screen.getByLabelText<HTMLSelectElement>('Viendo').value).toBe('');
    expect(screen.queryByText(/^Mostrando solo/)).toBeNull();
    expect(transport.calls).toContain('setPreference');
  });

  it.each(['today', 'repos', 'ci'])(
    '%s says how many are hidden, with a way to settings',
    async (route) => {
      open(
        data((fake) => hide(fake, '1')),
        `#/${route}`,
      );

      expect(
        await screen.findByText('1 propietario oculto: no se ve ni se consulta.'),
      ).toBeDefined();
      expect(screen.getByRole('link', { name: 'Ir a Ajustes' }).getAttribute('href')).toBe(
        '#/settings',
      );
    },
  );

  it('never says a plain «all good» with owners hidden', async () => {
    open(
      data((fake) => {
        hide(fake, '1');
        only(fake);
        fake.today.allGood = true;
      }),
    );

    expect(await screen.findByText('Todo bien en lo que se ve.')).toBeDefined();
    expect(screen.queryByText('Todo bien.')).toBeNull();
  });

  it.each(['today', 'repos', 'ci'])(
    '%s says that everything is hidden, not that there are no accounts',
    async (route) => {
      open(
        data((fake) => {
          hide(fake, '1', '2');
          only(fake);
          for (const report of [fake.today, fake.repos, fake.ci]) {
            report.data.sources = [];
          }
          fake.repos.repos = [];
          fake.ci.runs = [];
          fake.ci.deployments = [];
        }),
        `#/${route}`,
      );

      expect(await screen.findByText(/Todos los propietarios están ocultos/)).toBeDefined();
      expect(screen.queryByText('Conecta tu primera cuenta')).toBeNull();
      expect(screen.queryByText(/Todo bien|No hay repositorios|No hay nada en marcha/)).toBeNull();
    },
  );
});

describe('a new version', () => {
  const withUpdate = () => data((fake) => (fake.updateStatus = availableUpdate(NOW)));

  it('is announced once, with plain-text notes and the release, and can be dismissed', async () => {
    const transport = open(withUpdate());

    expect(await screen.findByText('Hay una versión nueva: 0.2.0.')).toBeDefined();
    fireEvent.click(screen.getByRole('button', { name: 'Novedades' }));
    expect(screen.getByText(/NOTES-MARK/).querySelector('b')).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: /^Ver la publicación/ }));
    expect(transport.calls).toContain('openLink');
    await expect(problems()).resolves.toEqual([]);
    fireEvent.click(screen.getByRole('button', { name: 'Descartar' }));

    expect(screen.queryByText('Hay una versión nueva: 0.2.0.')).toBeNull();
    expect(document.activeElement).toBe(screen.getByRole('heading', { level: 1 }));
    act(() => {
      window.location.hash = '#/repos';
      window.dispatchEvent(new HashChangeEvent('hashchange'));
    });
    await screen.findByRole('list', { name: 'Repos' });
    expect(screen.queryByText('Hay una versión nueva: 0.2.0.')).toBeNull();
  }, 30_000);

  it('does not hold the first screen back, nor force a check', async () => {
    const transport = createFakeTransport(data());
    const forced: boolean[] = [];
    transport.checkUpdate = (force) => {
      forced.push(force);
      return new Promise(() => undefined);
    };

    renderApp(transport);

    expect(await ready()).toBeDefined();
    expect(forced).toEqual([false]);
  });

  it.each([
    ['noReleases', 'Todavía no hay ninguna versión publicada.'],
    ['upToDate', 'Tienes la última versión.'],
  ] as const)('tells %s when asked in settings', async (state, message) => {
    const transport = open(data(), '#/settings');
    const button = await screen.findByRole('button', { name: 'Buscar actualizaciones' });
    const forced: boolean[] = [];
    transport.checkUpdate = (force) => {
      forced.push(force);
      return Promise.resolve({
        currentVersion: '0.1.0',
        automatic: true,
        checkedAt: NOW,
        result: { state },
      });
    };

    fireEvent.click(button);

    expect(await screen.findByText(message, { exact: false })).toBeDefined();
    expect(forced).toEqual([true]);
  });

  it('shows why a manual check failed, and saves the daily preference', async () => {
    const transport = open(data(), '#/settings');
    const button = await screen.findByRole('button', { name: 'Buscar actualizaciones' });
    transport.failures = { checkUpdate: 'rateLimited' };

    fireEvent.click(button);
    expect(await screen.findByText(/ha limitado las peticiones/)).toBeDefined();

    const daily = screen.getByLabelText('Comprobar una vez al día si hay una versión nueva');
    fireEvent.click(daily);
    await waitFor(() => expect(transport.data.settings.preferences.checkUpdates).toBe(false));
  });
});

describe('narrow windows', () => {
  it('skips to the panel when it covers the list', async () => {
    open(data(oneOfEach));
    await openFirst();
    const main = screen.getByRole('main');
    const skip = screen.getByRole('button', { name: 'Saltar al contenido' });

    fireEvent.click(skip);
    expect(document.activeElement).toBe(main);
    // jsdom no aplica el CSS: se pone a mano lo que hace el armazón en estrecho.
    main.parentElement!.style.overflow = 'hidden';
    fireEvent.click(skip);

    expect(document.activeElement).toBe(panel());
  });

  it('folds the repository filters behind a button that says how many are set', async () => {
    open(data(), '#/repos');
    const toggle = await screen.findByRole('button', { name: 'Más filtros' });
    expect(toggle.getAttribute('aria-expanded')).toBe('false');

    fireEvent.click(toggle);
    fireEvent.change(screen.getByLabelText('Etiqueta'), { target: { value: 'work' } });

    expect(toggle.getAttribute('aria-expanded')).toBe('true');
    expect(within(screen.getByRole('search')).getByText('Más filtros (1 puesto)')).toBeDefined();
  });
});
