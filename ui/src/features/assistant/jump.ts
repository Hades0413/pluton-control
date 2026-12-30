/** Ir a una sección concreta de Ajustes desde otra pantalla. */
import { useEffect } from 'react';
import { href } from '../../app/router';
import { useSession, type SessionStore } from '../../app/session';

const KEY = 'settings.jump';

export function openSettings(session: SessionStore, section: string): void {
  session.set(KEY, section);
  window.location.hash = href('settings');
}

/** En Ajustes: al llegar, lleva el foco y la vista al título pedido. */
export function useJump(): void {
  const session = useSession();
  useEffect(() => {
    // Después de que la ventana haya puesto el foco en el título de la página.
    const frame = requestAnimationFrame(() => {
      const section = session.get(KEY);
      if (typeof section !== 'string') {
        return;
      }
      session.forget(KEY);
      const heading = document.getElementById(section);
      heading?.setAttribute('tabindex', '-1');
      heading?.focus();
      heading?.scrollIntoView?.({ block: 'start' });
    });
    return () => cancelAnimationFrame(frame);
  }, [session]);
}
