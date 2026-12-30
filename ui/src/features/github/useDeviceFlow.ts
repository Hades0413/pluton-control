/**
 * El inicio de sesión con código. El código de dispositivo no sale de Rust: aquí solo está lo que la persona escribe en
 * GitHub. Al cerrar, cancelar o caducar se deja de esperar.
 */
import { useQueryClient } from '@tanstack/react-query';
import { useEffect, useRef, useState } from 'react';
import type { DeviceCode } from '../../bindings/DeviceCode';
import { errorCode, useTransport, type TransportErrorCode } from '../../transport/transport';

export type Flow =
  | { status: 'idle' | 'starting' | 'signedIn' }
  | { status: 'waiting'; code: DeviceCode; deadline: number }
  | { status: 'failed'; code: TransportErrorCode };

export function useDeviceFlow() {
  const transport = useTransport();
  const client = useQueryClient();
  const [flow, setFlow] = useState<Flow>({ status: 'idle' });
  /** Cada intento tiene su número: una respuesta de otro anterior no cuenta. */
  const attempt = useRef(0);
  const pending = useRef(false);

  const abandon = () => {
    attempt.current += 1;
    if (pending.current) {
      pending.current = false;
      transport.cancelGithubLogin().catch(() => undefined);
    }
  };

  const start = async () => {
    abandon();
    const mine = attempt.current;
    pending.current = true;
    setFlow({ status: 'starting' });
    try {
      const code = await transport.startGithubLogin();
      if (mine !== attempt.current) {
        // Se canceló mientras empezaba: que no quede nada esperando.
        transport.cancelGithubLogin().catch(() => undefined);
        return;
      }
      setFlow({ status: 'waiting', code, deadline: Date.now() + code.expiresIn * 1000 });
      await transport.waitGithubLogin();
      if (mine === attempt.current) {
        pending.current = false;
        setFlow({ status: 'signedIn' });
        void client.invalidateQueries({ queryKey: ['github'] });
      }
    } catch (error) {
      if (mine === attempt.current) {
        pending.current = false;
        setFlow({ status: 'failed', code: errorCode(error) });
      }
    }
  };

  const cancel = () => {
    abandon();
    setFlow({ status: 'idle' });
  };

  const expire = () => {
    abandon();
    setFlow({ status: 'failed', code: 'githubAppExpired' });
  };

  // Al cerrar el diálogo se deja de preguntar a GitHub.
  const leave = useRef(abandon);
  useEffect(() => {
    leave.current = abandon;
  });
  useEffect(() => () => leave.current(), []);

  return { flow, start: () => void start(), cancel, expire };
}
