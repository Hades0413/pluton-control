// @vitest-environment jsdom
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { afterEach, describe, expect, it } from 'vitest';
import { createFakeTransport } from './fake';
import { tauriTransport } from './tauri';
import type { Transport } from './transport';

const info = { name: 'name', version: '1.2.3' };

afterEach(() => clearMocks());

// La misma batería para cada implementación.
describe.each<[string, () => Transport]>([
  ['fake', () => createFakeTransport(info)],
  [
    'tauri',
    () => {
      mockIPC((command) => (command === 'app_info' ? info : null));
      return tauriTransport;
    },
  ],
])('%s transport', (_name, create) => {
  it('returns the app info', async () => {
    await expect(create().appInfo()).resolves.toEqual(info);
  });
});

describe('tauri transport', () => {
  it('rejects a response that breaks the contract', async () => {
    mockIPC(() => ({ name: 'name' }));

    await expect(tauriTransport.appInfo()).rejects.toThrow();
  });
});
