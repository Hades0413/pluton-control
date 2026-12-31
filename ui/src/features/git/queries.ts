/**
 * Lo que se lee de los repositorios locales. Nada va a la red: todo es git en este equipo. El estado se vuelve a mirar al
 * volver a la ventana y, con la pantalla a la vista, como mucho cada 15 segundos; oculta, nada.
 */
import { useQuery, useQueryClient, type QueryClient } from '@tanstack/react-query';
import { useEffect } from 'react';
import { useSessionState } from '../../app/session';
import type { GitOutcome } from '../../bindings/GitOutcome';
import type { GitState } from '../../bindings/GitState';
import type { LocalRepos } from '../../bindings/LocalRepos';
import { useTransport } from '../../transport/transport';

export const EVERY_MS = 15_000;
const FRESH_MS = 5000;
/** Con qué se recuerda en la sesión el repositorio abierto. */
export const REPO_KEY = 'git.repo';
export const HISTORY_LIMIT = 2000;

const REPOS = ['git', 'repos'] as const;
export const stateKey = (id: string) => ['git', 'state', id] as const;

/** Lo último que se sabe de un repositorio, sin pedirlo. */
export function known(client: QueryClient, id: string): GitState | null {
  return client.getQueryData<GitOutcome>(stateKey(id))?.state ?? null;
}

/** `staleTime`: mirarlos lanza git en cada uno; quien solo quiere los nombres puede esperar. */
export function useLocalRepos(staleTime = 0) {
  const transport = useTransport();
  return useQuery({
    queryKey: REPOS,
    queryFn: () => transport.localRepos(),
    staleTime,
    // Ir y volver en un momento no lanza git otra vez en todos.
    refetchOnWindowFocus: ({ state }) => Date.now() - state.dataUpdatedAt > FRESH_MS,
  });
}

export function useStoreRepos(): (repos: LocalRepos) => void {
  const client = useQueryClient();
  return (repos) => client.setQueryData(REPOS, repos);
}

/** Pone en la lista cómo ha quedado un repositorio, sin volver a pedirla entera. */
function patchRepo(client: QueryClient, state: GitState): void {
  client.setQueryData<LocalRepos>(
    REPOS,
    (old) =>
      old && {
        ...old,
        repos: old.repos.map((repo) => (repo.id === state.repo.id ? state.repo : repo)),
      },
  );
}

/** `busy`: hay una acción en marcha; no se mira a mitad. */
export function useGitState(id: string, busy: boolean) {
  const transport = useTransport();
  const client = useQueryClient();
  const query = useQuery({
    queryKey: stateKey(id),
    queryFn: () => transport.gitState(id),
    staleTime: 0,
    refetchOnWindowFocus: !busy,
    refetchInterval: busy ? false : EVERY_MS,
  });
  const { refetch, data } = query;
  // Al pasar a otra ventana y volver no cambia la visibilidad: se mira también el foco.
  useEffect(() => {
    if (busy) {
      return;
    }
    const look = () => void refetch({ cancelRefetch: false });
    window.addEventListener('focus', look);
    return () => window.removeEventListener('focus', look);
  }, [busy, refetch]);
  const state = data?.state ?? null;
  useEffect(() => {
    if (state) {
      patchRepo(client, state);
    }
  }, [client, state]);
  return query;
}

/** Lo que deja una acción es el estado nuevo: se usa sin volver a pedirlo. */
export function useStoreOutcome(): (id: string, outcome: GitOutcome) => Promise<void> {
  const client = useQueryClient();
  return async (id, outcome) => {
    if (outcome.state) {
      // Una lectura que ya iba de camino traería lo de antes.
      await client.cancelQueries({ queryKey: stateKey(id) });
      client.setQueryData<GitOutcome>(stateKey(id), { kind: 'done', state: outcome.state });
      patchRepo(client, outcome.state);
    }
  };
}

export function useStoreState(id: string): (outcome: GitOutcome) => Promise<void> {
  const store = useStoreOutcome();
  return (outcome) => store(id, outcome);
}

const signatures = new WeakMap<GitState, string>();

/**
 * La historia solo se vuelve a pedir si cambia algún sha. Es un resumen (cyrb53, 53 bits) y no el texto: con cientos de
 * ramas serían decenas de kB que se recorren cada vez que se pinta.
 */
export function signature(state: GitState): string {
  const known = signatures.get(state);
  if (known !== undefined) {
    return known;
  }
  const { head, branches, remoteBranches, tags } = state;
  const text = [
    head,
    ...[...branches, ...remoteBranches, ...tags].map((each) => `${each.name} ${each.sha}`),
  ].join('\n');
  let high = 0xdeadbeef;
  let low = 0x41c6ce57;
  for (let at = 0; at < text.length; at += 1) {
    const code = text.charCodeAt(at);
    high = Math.imul(high ^ code, 2654435761);
    low = Math.imul(low ^ code, 1597334677);
  }
  high = Math.imul(high ^ (high >>> 16), 2246822507) ^ Math.imul(low ^ (low >>> 13), 3266489909);
  low = Math.imul(low ^ (low >>> 16), 2246822507) ^ Math.imul(high ^ (high >>> 13), 3266489909);
  const made = `${text.length}-${4294967296 * (2097151 & low) + (high >>> 0)}`;
  signatures.set(state, made);
  return made;
}

/** «Solo las ramas cercanas», recordado por repositorio. */
export const focusedKey = (id: string) => `git.focused.${id}`;

export function useHistory(state: GitState) {
  const transport = useTransport();
  const { id } = state.repo;
  const [focused] = useSessionState(focusedKey(id), false);
  return useQuery({
    queryKey: ['git', 'history', id, signature(state), focused],
    queryFn: () => transport.localHistory(id, HISTORY_LIMIT, null, focused),
    staleTime: Infinity,
    gcTime: 60_000,
    // Mientras llega la nueva se ve la anterior, pero nunca la de otro repositorio.
    placeholderData: (previous, query) => (query?.queryKey[2] === id ? previous : undefined),
  });
}
