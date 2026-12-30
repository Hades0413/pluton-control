// @vitest-environment jsdom
/** Las órdenes del asistente, la nota y «Conectar con GitHub»: nombre, argumentos, respuesta y códigos. */
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { afterEach, describe, expect, it } from 'vitest';
import { fakeData } from '../test/fixtures';
import { createFakeTransport } from './fake';
import { tauriTransport } from './tauri';

afterEach(() => clearMocks());

const preview = {
  id: 1,
  provider: 'anthropic',
  host: 'api.anthropic.com',
  url: 'https://api.anthropic.com/v1/messages',
  model: 'example-model',
  system: 'system',
  messages: [{ assistant: false, text: 'question' }],
  body: '{}',
  estimatedInputTokens: 1,
  maxOutputTokens: 4096,
  estimatedCost: null,
  firstTime: true,
  included: ['example-user/example'],
  omitted: [],
} as const;

describe('tauri transport, features', () => {
  it('sends the arguments the core expects', async () => {
    const sent: [string, unknown][] = [];
    mockIPC((command, args) => {
      sent.push([command, args]);
      return command === 'prepare_ai' ? preview : null;
    });

    await expect(tauriTransport.prepareAi({ kind: 'overview' }, null, false)).resolves.toEqual(
      preview,
    );
    await tauriTransport.setAiIncluded('7', true);
    await tauriTransport.setAiKey('fake-key', 'https://api.anthropic.com');
    await tauriTransport.sendAi(1, true, () => undefined);

    expect(sent.slice(0, 3)).toEqual([
      ['prepare_ai', { subject: { kind: 'overview' }, question: null, followUp: false }],
      ['set_ai_included', { repoId: '7', included: true }],
      ['set_ai_key', { key: 'fake-key', origin: 'https://api.anthropic.com' }],
    ]);
    expect(sent[3]).toMatchObject(['send_ai', { id: 1, accepted: true }]);
  });

  it.each(['aiNoKey', 'githubAppExpired', 'network'])('keeps the code %s', async (code) => {
    mockIPC(() => {
      // Un comando de Tauri rechaza con el valor serializado, no con un `Error`.
      // eslint-disable-next-line @typescript-eslint/only-throw-error
      throw { code };
    });

    await expect(tauriTransport.writeNote()).rejects.toMatchObject({ code });
  });

  it('rejects an answer outside the contract', async () => {
    mockIPC(() => ({ enabled: true }));

    await expect(tauriTransport.assistant()).rejects.toMatchObject({ code: 'contract' });
  });
});

describe('fake transport, features', () => {
  it('starts with everything off, like the core', async () => {
    const transport = createFakeTransport(fakeData());

    await expect(transport.assistant()).resolves.toMatchObject({ enabled: false, hasKey: false });
    await expect(transport.prepareAi({ kind: 'overview' }, null, false)).rejects.toMatchObject({
      code: 'aiDisabled',
    });
    await expect(transport.writeNote()).rejects.toMatchObject({ code: 'noteNotConfigured' });
    await expect(transport.githubApp()).resolves.toMatchObject({ configured: false });
  });
});
