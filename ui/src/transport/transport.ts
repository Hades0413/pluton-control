import { createContext, use } from 'react';
import type { AppInfo } from '../bindings/AppInfo';

/** Única puerta de la interfaz hacia el núcleo (ADR-0001). */
export interface Transport {
  appInfo(): Promise<AppInfo>;
}

export const TransportContext = createContext<Transport | null>(null);

export function useTransport(): Transport {
  const transport = use(TransportContext);
  if (!transport) {
    throw new Error('TransportContext is not provided');
  }
  return transport;
}
