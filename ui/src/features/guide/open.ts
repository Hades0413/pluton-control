/** Ir a un apartado concreto de la guía desde cualquier pantalla. */
import { href } from '../../app/router';
import type { SessionStore } from '../../app/session';
import type { GuideId } from './types';

export const GUIDE_KEY = 'guide.section';

export function openGuide(session: SessionStore, section: GuideId): void {
  // Una búsqueda anterior podría esconder el apartado.
  session.set('guide.query', '');
  session.set(GUIDE_KEY, section);
  window.location.hash = href('guide');
}
