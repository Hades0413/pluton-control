/**
 * Con la ventana oculta un buen rato, la aplicación la suelta para liberar memoria y la vuelve a crear al abrirla. Aquí
 * se decide si se puede (nada a medias) y se guarda y recupera dónde estaba.
 */
import { useEffect } from 'react';
import { OWNER_KEY } from '../features/owner/scope';
import { useTransport } from '../transport/transport';
import { href, parseRoute } from './router';
import { CHAT_HELD, SessionStore, useSession } from './session';

declare global {
  interface Window {
    /** Lo pone el núcleo antes de cargar la página, solo al volver a crear la ventana. */
    __PLUTON_SCREEN__?: string;
  }
}

export interface Screen {
  hash: string;
  values: Record<string, unknown>;
  /** Solo si se ha vuelto pulsando un aviso; `null` es «Hoy» sin elemento. */
  open?: string | null | undefined;
}

const isRecord = (value: unknown): value is Record<string, unknown> =>
  typeof value === 'object' && value !== null && !Array.isArray(value);

/** A mano y sin `zod`: esto va en el código que se carga para pintar la primera pantalla. */
function parseScreen(value: unknown): Screen | null {
  if (!isRecord(value)) {
    return null;
  }
  const { hash, values, open } = value;
  return {
    hash: typeof hash === 'string' ? hash : '',
    values: isRecord(values) ? values : {},
    open: typeof open === 'string' || open === null ? open : undefined,
  };
}

/** Se lee una sola vez: al recargar la página no hay nada que recuperar. */
export function takeScreen(): Screen | null {
  const text = window.__PLUTON_SCREEN__;
  delete window.__PLUTON_SCREEN__;
  if (text === undefined) {
    return null;
  }
  try {
    return parseScreen(JSON.parse(text));
  } catch {
    return null;
  }
}

/** Al pulsar un aviso: «Hoy», y en él el elemento si era de uno solo. */
export function openToday(session: SessionStore, key: string | null): void {
  session.forget('detail.');
  session.forget('page.');
  // Con otro propietario elegido el elemento no se vería.
  session.set(OWNER_KEY, '');
  // Ni con una búsqueda o un filtro puestos en «Hoy».
  session.forget('today.filters');
  session.set('detail.today', key);
  window.location.hash = href('today');
}

/** La sesión con la que arranca la ventana. */
export function restoredSession(screen: Screen | null): SessionStore {
  const session = new SessionStore();
  if (screen) {
    Object.entries(screen.values).forEach(([key, value]) => session.set(key, value));
    if (screen.open === undefined) {
      window.location.hash = href(parseRoute(screen.hash));
    } else {
      openToday(session, screen.open);
    }
  }
  return session;
}

const TYPED = 'textarea, input:not([type]), input[type="text"], input[type="password"]';

/** Algo que se perdería: un diálogo, una descarga, la conversación con el asistente o un campo a medio escribir. */
function busy(session: SessionStore): boolean {
  return (
    session.has(CHAT_HELD) ||
    typeof session.get('update.progress') === 'number' ||
    document.querySelector('dialog[open]') !== null ||
    [...document.querySelectorAll<HTMLInputElement | HTMLTextAreaElement>(TYPED)].some(
      (field) => !field.readOnly && field.value !== '',
    )
  );
}

/** Contesta al núcleo cuando pregunta si puede soltar la ventana. Callar es que no. */
export function useRelease(): void {
  const transport = useTransport();
  const session = useSession();
  useEffect(
    () =>
      transport.onReleaseAsked(() => {
        if (busy(session)) {
          return;
        }
        const screen: Screen = {
          hash: window.location.hash,
          values: session.entries(),
        };
        // Si falla, la ventana sigue como estaba y se volverá a preguntar.
        transport.releaseWindow(JSON.stringify(screen)).catch(() => undefined);
      }),
    [transport, session],
  );
}
