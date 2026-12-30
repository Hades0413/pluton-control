/**
 * El transporte de Tauri, con sus validaciones, se carga al pedir el primer dato: no hace falta para pintar y así no
 * pesa en el arranque. Lo que devuelve con qué darse de baja se trata aparte; el resto son promesas.
 */
import type { Transport } from './transport';

type Unsubscribe = () => void;

export function lazyTransport(load: () => Promise<Transport>): Transport {
  let loading: Promise<Transport> | null = null;
  const real = () => (loading ??= load());

  const subscribe = (start: (transport: Transport) => Unsubscribe): Unsubscribe => {
    let stopped = false;
    let stop: Unsubscribe | null = null;
    void real().then(
      (transport) => {
        if (!stopped) {
          stop = start(transport);
        }
      },
      () => undefined,
    );
    return () => {
      stopped = true;
      stop?.();
    };
  };

  const events: Partial<Transport> = {
    watchRun: (run, onUpdate, onError) =>
      subscribe((transport) => transport.watchRun(run, onUpdate, onError)),
    onSyncChanged: (listener) => subscribe((transport) => transport.onSyncChanged(listener)),
    onDataChanged: (listener) => subscribe((transport) => transport.onDataChanged(listener)),
    onReleaseAsked: (listener) => subscribe((transport) => transport.onReleaseAsked(listener)),
    onOpenToday: (listener) => subscribe((transport) => transport.onOpenToday(listener)),
  };

  return new Proxy(events as Transport, {
    get(target, name: string): unknown {
      const known: unknown = Reflect.get(target, name);
      return (
        known ??
        (async (...args: unknown[]) => {
          const transport = await real();
          const method = Reflect.get(transport, name) as (...passed: unknown[]) => unknown;
          return Reflect.apply(method, transport, args);
        })
      );
    },
  });
}
