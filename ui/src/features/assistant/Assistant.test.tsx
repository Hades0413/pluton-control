// @vitest-environment jsdom
/** El asistente con el transporte falso: apagado, ajustes, vista previa, respuesta y cada estado y error. */
import { act, cleanup, fireEvent, screen, waitFor, within } from '@testing-library/react';
import axe from 'axe-core';
import { afterEach, describe, expect, it } from 'vitest';
import type { AiUpdate } from '../../bindings/AiUpdate';
import es from '../../locales/es.json';
import { preview, readyAssistant } from '../../test/assistant';
import { fakeData } from '../../test/fixtures';
import { renderApp } from '../../test/render';
import { aiStopSchema, featureErrorCodeSchema } from '../../transport/feature-schemas';
import { createFakeTransport, type FakeData, type FakeTransport } from '../../transport/fake';
import { TransportError, type Transport } from '../../transport/transport';

/** Se construye: nada con forma de credencial escrito en el repositorio. */
const KEY = ['sk', 'ant', 'SENTINEL', '0'.repeat(20)].join('-');
/** Las órdenes que hacen algo con el asistente; `assistant` solo pregunta si está encendido. */
const AI_ORDERS: (keyof Transport)[] = [
  'setAiKey',
  'deleteAiKey',
  'aiModels',
  'aiSharing',
  'setAiIncluded',
  'prepareAi',
  'sendAi',
  'stopAi',
  'resetAi',
];

afterEach(() => {
  cleanup();
  localStorage.clear();
  sessionStorage.clear();
  window.location.hash = '';
});

const go = (hash: string) =>
  act(() => {
    window.location.hash = hash;
    window.dispatchEvent(new HashChangeEvent('hashchange'));
  });

const sharing = [
  {
    repoId: '10',
    owner: 'example-org',
    name: 'site',
    visibility: 'public' as const,
    sensitive: false,
    included: true,
  },
  {
    repoId: '11',
    owner: 'example-org',
    name: 'secret-plans',
    visibility: 'private' as const,
    sensitive: true,
    included: false,
  },
];

function fake(change: Partial<FakeData> = {}): FakeTransport {
  const data: FakeData = {
    ...fakeData(),
    assistant: { ...readyAssistant },
    aiPreview: { ...preview },
    aiSharing: structuredClone(sharing),
    aiUpdates: [
      { kind: 'delta', text: 'Actualiza la librería.' },
      { kind: 'done', stop: 'complete', inputTokens: 10, outputTokens: 5 },
    ],
    ...change,
  };
  return createFakeTransport(data);
}

/** Un envío que la prueba gobierna trozo a trozo. */
function controlled(transport: FakeTransport) {
  const control = {
    accepted: [] as boolean[],
    emit: (() => undefined) as (update: AiUpdate) => void,
    end: (() => undefined) as () => void,
    fail: (() => undefined) as (code: ConstructorParameters<typeof TransportError>[0]) => void,
  };
  transport.sendAi = (_id, accepted, onUpdate) => {
    transport.calls.push('sendAi');
    control.accepted.push(accepted);
    control.emit = (update) => act(() => onUpdate(update));
    return new Promise((resolve, reject) => {
      control.end = () => resolve();
      control.fail = (code) => reject(new TransportError(code));
    });
  };
  return control;
}

const aiCalls = (transport: FakeTransport) =>
  transport.calls.filter((call) => AI_ORDERS.includes(call as keyof Transport));

async function openFirstDetail(transport: FakeTransport) {
  renderApp(transport);
  await screen.findByRole('heading', { name: /^Secreto filtrado/ });
  fireEvent.click(document.querySelector<HTMLElement>('[data-row]')!);
  await screen.findByRole('button', { name: 'Cerrar detalle' });
}

const click = async (name: string | RegExp) =>
  fireEvent.click(await screen.findByRole('button', { name }));

/** Pregunta libre desde la pantalla del asistente. */
async function ask(question: string, button = 'Preguntar') {
  fireEvent.change(await screen.findByLabelText('Tu pregunta'), { target: { value: question } });
  await click(button);
}

async function accessibilityProblems() {
  const { violations } = await axe.run(document.body, {
    rules: { 'color-contrast': { enabled: false } },
  });
  return violations.map(({ id, nodes }) => `${id}: ${nodes.map((node) => node.html).join(' ')}`);
}

describe('turned off', () => {
  it('is not in the menu nor in the details, and calls no assistant order', async () => {
    const transport = fake({ assistant: { ...readyAssistant, enabled: false } });
    await openFirstDetail(transport);
    expect(screen.queryByRole('link', { name: 'Asistente' })).toBeNull();
    expect(screen.queryByRole('button', { name: 'Explícame esto' })).toBeNull();

    go('#/ci');
    await screen.findByRole('heading', { level: 1, name: 'CI/CD' });
    go('#/settings');
    expect(await screen.findByText('Qué sale de tu equipo')).toBeDefined();
    expect(screen.getByText(/El proveedor puede cobrarte/)).toBeDefined();
    expect(screen.queryByLabelText('Clave')).toBeNull();
    go('#/assistant');
    expect(await screen.findByText(es.assistant.off)).toBeDefined();

    expect(aiCalls(transport)).toEqual([]);
  });

  it('turning it on shows the menu entry; off again forgets the conversation', async () => {
    const transport = fake({ assistant: { ...readyAssistant, enabled: false } });
    renderApp(transport, '#/settings');
    const enable = await screen.findByLabelText('Activar el asistente');
    fireEvent.click(enable);

    expect(await screen.findByRole('link', { name: 'Asistente' })).toBeDefined();
    fireEvent.click(await screen.findByLabelText('Activar el asistente'));
    await waitFor(() => expect(screen.queryByRole('link', { name: 'Asistente' })).toBeNull());
  });
});

describe('settings', () => {
  const settings = async (change: Partial<FakeData> = {}) => {
    const transport = fake(change);
    renderApp(transport, '#/settings');
    await screen.findByText('Guarda tu clave');
    return transport;
  };

  it('asks no provider on opening', async () => {
    const transport = await settings();
    await screen.findByLabelText('Modelo en tu equipo', { exact: false }).catch(() => null);

    expect(transport.calls).not.toContain('aiModels');
    expect(transport.calls).not.toContain('prepareAi');
    await expect(accessibilityProblems()).resolves.toEqual([]);
  });

  it('empties the key field on saving and never shows the key again', async () => {
    const transport = await settings({ assistant: { ...readyAssistant, hasKey: false } });
    let origin = '';
    const real = transport.setAiKey.bind(transport);
    transport.setAiKey = (key, to) => {
      origin = to;
      return real(key, to);
    };
    const field = screen.getByLabelText<HTMLInputElement>('Clave');
    expect(field.type).toBe('password');
    fireEvent.change(field, { target: { value: KEY } });
    fireEvent.submit(field.closest('form')!);
    expect(field.value).toBe('');

    expect(await screen.findByText('Clave guardada.')).toBeDefined();
    expect(origin).toBe('https://api.anthropic.com');
    expect(
      await screen.findByText(/Hay una clave guardada para api\.anthropic\.com/),
    ).toBeDefined();
    expect(document.body.innerHTML).not.toContain('SENTINEL');
    expect(JSON.stringify([localStorage, sessionStorage])).not.toContain('SENTINEL');
  });

  it('says to check the destination if it changed while saving the key', async () => {
    const transport = await settings({ assistant: { ...readyAssistant, hasKey: false } });
    transport.data.assistant = {
      ...readyAssistant,
      provider: 'openai',
      baseUrl: 'https://llm.example/v1',
      origin: 'https://llm.example',
    };
    const field = screen.getByLabelText<HTMLInputElement>('Clave');
    fireEvent.change(field, { target: { value: KEY } });
    fireEvent.submit(field.closest('form')!);

    expect(await screen.findByText(es.errors.aiStale)).toBeDefined();
    expect(document.body.innerHTML).not.toContain('SENTINEL');
  });

  it('deletes the key only after confirming', async () => {
    const transport = await settings();
    await click('Borrar clave');
    const dialog = screen.getByRole('dialog');
    expect(transport.calls).not.toContain('deleteAiKey');
    fireEvent.click(within(dialog).getByRole('button', { name: 'Borrar clave' }));

    expect(await screen.findByText('Clave borrada.')).toBeDefined();
  });

  it('asks for the models only on request and saves the chosen one', async () => {
    const transport = await settings({
      aiModels: [{ id: 'example-large', name: 'Large', contextTokens: 100_000 }],
    });
    await click('Buscar modelos');
    fireEvent.change(await screen.findByLabelText('Modelos disponibles'), {
      target: { value: 'example-large' },
    });

    expect(await screen.findByText('Modelo elegido: example-large')).toBeDefined();
    expect(transport.calls.filter((call) => call === 'aiModels')).toHaveLength(1);
  });

  it('explains a failed search for models', async () => {
    const transport = await settings();
    transport.failures.aiModels = 'aiKeyRejected';
    await click('Buscar modelos');

    expect(await screen.findByText(es.errors.aiKeyRejected)).toBeDefined();
  });

  it('refuses a key typed as a model name and takes it off the screen', async () => {
    const transport = await settings();
    const field = screen.getByLabelText<HTMLInputElement>('O escribe su nombre');
    fireEvent.change(field, { target: { value: KEY } });
    fireEvent.submit(field.closest('form')!);

    expect(await screen.findByText(es.assistant.model.manualError)).toBeDefined();
    expect(field.value).toBe('');
    expect(transport.calls).not.toContain('setPreference');
  });

  it('switches to a local model, and validates the address of a service', async () => {
    const transport = await settings();
    fireEvent.click(screen.getByRole('radio', { name: /Un modelo en tu equipo/ }));
    expect(await screen.findByDisplayValue('http://localhost:11434/v1')).toBeDefined();
    expect(transport.data.assistant).toMatchObject({ provider: 'openai', model: '' });
    expect(await screen.findByText(/normalmente no pide clave/)).toBeDefined();

    fireEvent.click(screen.getByRole('radio', { name: /Otro servicio/ }));
    const url = await screen.findByLabelText('Dirección del servicio');
    fireEvent.change(url, { target: { value: 'http://llm.example/v1' } });
    fireEvent.submit(url.closest('form')!);
    expect(await screen.findByText(es.assistant.provider.urlError)).toBeDefined();
    expect(transport.data.assistant?.baseUrl).toBe('');
  });

  it('validates the limits and reads prices with a comma', async () => {
    const transport = await settings();
    const daily = screen.getByLabelText('Tope diario (tokens)');
    fireEvent.change(daily, { target: { value: '0' } });
    fireEvent.submit(daily.closest('form')!);
    expect(await screen.findByText(/Escribe un número entero entre 1 y/)).toBeDefined();
    expect(transport.calls).not.toContain('setPreference');

    const input = screen.getByLabelText('Precio de entrada (US$ por millón)');
    fireEvent.change(input, { target: { value: '0,25' } });
    fireEvent.submit(input.closest('form')!);
    await waitFor(() => expect(transport.data.assistant?.inputPrice).toBe(250_000));
    expect(screen.getByText(/1200 de 200\.000 tokens|1\.200 de 200\.000 tokens/)).toBeDefined();
  });

  it('includes a private repository only after a clear warning', async () => {
    const transport = await settings();
    const box = await screen.findByLabelText<HTMLInputElement>('example-org/secret-plans');
    expect(box.checked).toBe(false);
    fireEvent.click(box);
    expect(screen.getByRole('dialog').textContent).toContain('api.anthropic.com');
    fireEvent.click(screen.getByRole('button', { name: 'No incluir' }));
    expect(transport.calls).not.toContain('setAiIncluded');

    fireEvent.click(box);
    fireEvent.click(screen.getByRole('button', { name: 'Incluir' }));
    await waitFor(() => expect(box.checked).toBe(true));
  });
});

describe('preview', () => {
  it('sends nothing until it is accepted', async () => {
    const transport = fake();
    const control = controlled(transport);
    await openFirstDetail(transport);
    await click('Explícame esto');

    let dialog = await screen.findByRole('dialog', { name: 'Esto es lo que se va a enviar' });
    expect(dialog.textContent).toContain(preview.body);
    expect(dialog.textContent).toContain('api.anthropic.com');
    expect(dialog.textContent).toContain('0,0641');
    expect(dialog.textContent).toContain('Se queda fuera 1 repositorio');
    await expect(accessibilityProblems()).resolves.toEqual([]);
    fireEvent.click(within(dialog).getByRole('button', { name: 'Cancelar' }));
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    expect(transport.calls).not.toContain('sendAi');

    await click('Explícame esto');
    dialog = await screen.findByRole('dialog');
    fireEvent.click(within(dialog).getByRole('button', { name: 'Enviar' }));
    expect(control.accepted).toEqual([true]);
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    control.end();
  });

  it('shows no cost without prices', async () => {
    await openFirstDetail(fake({ aiPreview: { ...preview, estimatedCost: null } }));
    await click('Explícame esto');

    expect((await screen.findByRole('dialog')).textContent).not.toContain('Coste');
  });

  it('after the first time sends at once, and can still be looked at first', async () => {
    const transport = fake({ aiPreview: { ...preview, firstTime: false } });
    const control = controlled(transport);
    await openFirstDetail(transport);
    await click('Ver antes qué se envía');
    const shown = await screen.findByRole('dialog');
    fireEvent.click(within(shown).getByRole('button', { name: 'Cancelar' }));
    expect(transport.calls).not.toContain('sendAi');

    await click('Explícame esto');
    await waitFor(() => expect(control.accepted).toEqual([false]));
    expect(screen.queryByRole('dialog')).toBeNull();
    control.end();
  });

  it('prepares again and shows it again if it went stale; never resends by itself', async () => {
    const transport = fake({ aiPreview: { ...preview, firstTime: false } });
    const control = controlled(transport);
    await openFirstDetail(transport);
    await click('Explícame esto');
    await waitFor(() => expect(control.accepted).toHaveLength(1));
    control.fail('aiStale');

    expect(await screen.findByText(es.assistant.preview.stale)).toBeDefined();
    expect(transport.calls.filter((call) => call === 'prepareAi')).toHaveLength(2);
    expect(control.accepted).toHaveLength(1);
  });

  it('warns before including the log of a failed step, off by default', async () => {
    const data = fakeData();
    const [update] = data.runUpdates;
    if (update?.kind === 'detail') {
      update.detail.jobs[0]!.steps[0]!.status = { state: 'completed', conclusion: 'failure' };
    }
    // Las respuestas de ejemplo no traen ejecuciones en la lista: se pone la que se mira.
    if (update?.kind === 'detail') {
      const { repo, run } = update.detail;
      data.ci.runs = [{ repo, run, jobs: [], jobsUpdatedAt: null }];
    }
    const transport = fake({
      ci: data.ci,
      // Solo el detalle: el segundo aviso de ejemplo es un fallo.
      runUpdates: [update!],
      aiPreview: { ...preview, firstTime: false },
    });
    const subjects: unknown[] = [];
    const prepare = transport.prepareAi.bind(transport);
    transport.prepareAi = (subject, ...rest) => {
      subjects.push(subject);
      return prepare(subject, ...rest);
    };
    renderApp(transport, '#/ci');
    await screen.findByRole('heading', { level: 1, name: 'CI/CD' });
    const row = () =>
      [...document.querySelectorAll<HTMLElement>('[data-row]')].find((each) =>
        each.textContent?.includes('build'),
      );
    await waitFor(() => expect(row()).toBeDefined());
    fireEvent.click(row()!);
    const log = await screen.findByLabelText<HTMLInputElement>(
      'Incluir el registro del paso que falló',
    );
    expect(log.checked).toBe(false);
    fireEvent.click(log);
    expect(screen.getByText(es.assistant.ask.logWarning)).toBeDefined();
    await click('Explícame esto');

    // Con el registro dentro se enseña aunque no sea la primera vez.
    expect(await screen.findByRole('dialog')).toBeDefined();
    expect(subjects).toEqual([
      expect.objectContaining({ kind: 'ci', log: { jobId: '7', step: 1 } }),
    ]);
  });
});

describe('answer', () => {
  const page = (change: Partial<FakeData> = {}) => {
    const transport = fake({ aiPreview: { ...preview, firstTime: false }, ...change });
    const control = controlled(transport);
    renderApp(transport, '#/assistant');
    return { transport, control };
  };

  it('is plain text, announced at the start and at the end', async () => {
    const { control } = page();
    await click('Resume mis repos');
    await waitFor(() => expect(control.accepted).toHaveLength(1));
    const announced = () => screen.getAllByRole('status').map((node) => node.textContent);
    expect(announced()).toContain('El asistente está contestando…');

    const text = '<b>negrita</b> [enlace](https://example.test) **no**';
    control.emit({ kind: 'delta', text });
    const answer = await screen.findByRole('region', { name: 'Respuesta del asistente' });
    await waitFor(() => expect(answer.textContent).toBe(text));
    expect(answer.querySelector('*')).toBeNull();
    expect(answer.closest('[aria-live]')).toBeNull();
    expect(announced()).toContain('El asistente está contestando…');

    control.emit({ kind: 'done', stop: 'complete', inputTokens: 1, outputTokens: 1 });
    control.end();
    expect(announced().join(' ')).toContain('El asistente ha terminado.');
    expect(screen.getByText(es.assistant.disclaimer)).toBeDefined();
    fireEvent.click(screen.getByRole('button', { name: 'Ver lo que se envió' }));
    expect(screen.getByText(preview.body)).toBeDefined();
    await expect(accessibilityProblems()).resolves.toEqual([]);
  });

  it('does not drag the scroll of someone reading further up', async () => {
    const { control } = page();
    await click('Resume mis repos');
    await waitFor(() => expect(control.accepted).toHaveLength(1));
    control.emit({ kind: 'delta', text: 'uno' });
    const answer = await screen.findByRole('region', { name: 'Respuesta del asistente' });
    Object.defineProperties(answer, {
      scrollHeight: { value: 500 },
      clientHeight: { value: 100 },
      scrollTop: { value: 0, writable: true },
    });
    fireEvent.scroll(answer);
    control.emit({ kind: 'delta', text: ' dos' });
    await waitFor(() => expect(answer.textContent).toBe('uno dos'));
    expect(answer.scrollTop).toBe(0);

    answer.scrollTop = 400;
    fireEvent.scroll(answer);
    control.emit({ kind: 'delta', text: ' tres' });
    await waitFor(() => expect(answer.scrollTop).toBe(500));
    control.end();
  });

  it.each(aiStopSchema.options)('says what happened when it ends as %s', async (stop) => {
    const { control } = page();
    await click('Resume mis repos');
    await waitFor(() => expect(control.accepted).toHaveLength(1));
    control.emit({ kind: 'delta', text: 'Texto' });
    control.emit({ kind: 'done', stop, inputTokens: null, outputTokens: null });
    // Lo que se dice tiene que seguir siendo lo mismo cuando la orden acaba.
    await act(async () => {
      control.end();
      await new Promise((resolve) => setTimeout(resolve, 50));
    });

    const notes = [...document.querySelectorAll('li p')].map((node) => node.textContent);
    expect(notes.filter((note) => note === es.assistant.stop.stopped)).toHaveLength(
      stop === 'stopped' ? 1 : 0,
    );
    if (stop !== 'complete') {
      expect(notes).toContain(es.assistant.stop[stop]);
    }
    expect(screen.getByRole('button', { name: 'Copiar respuesta' })).toBeDefined();
  });

  it('can be stopped, keeping what arrived', async () => {
    const { transport, control } = page();
    await click('Resume mis repos');
    await waitFor(() => expect(control.accepted).toHaveLength(1));
    control.emit({ kind: 'delta', text: 'A medias' });
    await click('Detener');
    expect(transport.calls).toContain('stopAi');
    control.emit({ kind: 'done', stop: 'stopped', inputTokens: null, outputTokens: null });
    control.end();

    expect(screen.getByText('A medias')).toBeDefined();
    expect(screen.queryByRole('button', { name: 'Detener' })).toBeNull();
  });

  it('stops when leaving the screen', async () => {
    const { transport, control } = page();
    await click('Resume mis repos');
    await waitFor(() => expect(control.accepted).toHaveLength(1));
    go('#/today');

    await waitFor(() => expect(transport.calls).toContain('stopAi'));
    control.end();
  });

  it('says it was cut off when it fails halfway', async () => {
    const { control } = page();
    await click('Resume mis repos');
    await waitFor(() => expect(control.accepted).toHaveLength(1));
    control.emit({ kind: 'delta', text: 'Empieza' });
    control.fail('aiNetwork');

    expect(await screen.findByText(es.assistant.cut)).toBeDefined();
    expect(screen.getByText(es.errors.aiNetwork)).toBeDefined();
    expect(screen.getByRole('button', { name: 'Reintentar' })).toBeDefined();
  });

  const failures = featureErrorCodeSchema.options.filter(
    (code) => code.startsWith('ai') && code !== 'aiStale' && code !== 'aiPreviewRequired',
  );

  it.each(failures)('explains %s', async (code) => {
    const { control } = page();
    await click('Resume mis repos');
    await waitFor(() => expect(control.accepted).toHaveLength(1));
    control.fail(code);

    expect(await screen.findByText(es.errors[code])).toBeDefined();
  });

  it('shows the preview when the core requires it, without resending', async () => {
    const { control } = page();
    await click('Resume mis repos');
    await waitFor(() => expect(control.accepted).toHaveLength(1));
    control.fail('aiPreviewRequired');

    expect(await screen.findByRole('dialog')).toBeDefined();
    expect(control.accepted).toHaveLength(1);
  });

  it('explains that what is not shared cannot be asked about', async () => {
    const { transport } = page();
    transport.failures.prepareAi = 'notFound';
    await click('Resume mis repos');

    expect(await screen.findByText(es.assistant.notShared)).toBeDefined();
  });

  it('follows up, starts over after a change of provider, and clears', async () => {
    const transport = fake({ aiPreview: { ...preview, firstTime: false } });
    const followUps: boolean[] = [];
    const prepare = transport.prepareAi.bind(transport);
    transport.prepareAi = (subject, question, followUp) => {
      followUps.push(followUp);
      return prepare(subject, question, followUp);
    };
    renderApp(transport, '#/assistant');
    await ask('primera');
    await screen.findByText('Actualiza la librería.');
    await ask('segunda');
    await waitFor(() => expect(followUps).toEqual([false, true]));

    transport.data.assistant = {
      ...readyAssistant,
      provider: 'openai',
      baseUrl: 'https://llm.example/v1',
      origin: 'https://llm.example',
      host: 'llm.example',
    };
    act(() => transport.emitDataChanged());
    await screen.findByText(/Se envía a llm\.example/);
    await ask('tercera');
    expect(await screen.findByText(es.assistant.fresh.provider)).toBeDefined();
    expect(followUps).toEqual([false, true, false]);

    await click('Borrar conversación');
    expect(screen.queryByText('primera')).toBeNull();
    await waitFor(() => expect(transport.calls).toContain('resetAi'));
  });

  it('asks for what is missing instead of sending', async () => {
    const transport = fake({ assistant: { ...readyAssistant, hasKey: false } });
    renderApp(transport, '#/assistant');
    expect(await screen.findByText(es.errors.aiNoKey)).toBeDefined();
    fireEvent.click(screen.getByRole('button', { name: 'Resume mis repos' }));
    expect(aiCalls(transport)).toEqual([]);

    await click('Ir a los ajustes del asistente');
    await waitFor(() =>
      expect(document.activeElement).toBe(screen.getByRole('heading', { name: 'Asistente' })),
    );
  });
});
