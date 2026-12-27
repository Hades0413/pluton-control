import type { AppInfo } from '../bindings/AppInfo';
import type { Transport } from './transport';

export function createFakeTransport(info: AppInfo): Transport {
  return { appInfo: () => Promise.resolve(info) };
}
