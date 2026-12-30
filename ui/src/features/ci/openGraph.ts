/** Lleva a la pestaña «Ramas» con un repositorio ya elegido y, si se sabe, en un commit. */
import { href } from '../../app/router';
import type { SessionStore } from '../../app/session';
import { CI_VIEW_KEY } from './views';

export const GRAPH_REPO_KEY = 'graph.repo';
export const GRAPH_FOCUS_KEY = 'graph.focus';

export function openGraph(session: SessionStore, repoId: string, sha: string | null): void {
  session.forget('detail.ci');
  session.forget('detail.graph');
  session.set(CI_VIEW_KEY, 'branches');
  session.set(GRAPH_REPO_KEY, repoId);
  session.set(GRAPH_FOCUS_KEY, sha);
  window.location.hash = href('ci');
}
