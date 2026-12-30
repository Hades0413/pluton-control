/** Datos del núcleo en TanStack Query. No se sondea: el núcleo avisa y se vuelve a pedir lo que se muestre. */
import { QueryClient, useQuery, useQueryClient } from '@tanstack/react-query';
import { useEffect } from 'react';
import type { Settings } from '../bindings/Settings';
import type { UpdateStatus } from '../bindings/UpdateStatus';
import { useTransport, type Transport } from '../transport/transport';

const CORE = 'core';

export function createQueryClient(): QueryClient {
  return new QueryClient({
    defaultOptions: {
      queries: {
        staleTime: Infinity,
        // IPC local: ni reintentar arregla un fallo ni depende de que haya red.
        retry: false,
        networkMode: 'always',
        refetchOnWindowFocus: false,
        refetchOnReconnect: false,
      },
    },
  });
}

export function useDataSync(): void {
  const transport = useTransport();
  const client = useQueryClient();
  useEffect(
    () =>
      transport.onDataChanged(() => {
        void client.invalidateQueries({ queryKey: [CORE] });
      }),
    [transport, client],
  );
  useEffect(
    () =>
      transport.onSyncChanged(() => {
        void client.invalidateQueries({ queryKey: [CORE, 'activity'] });
      }),
    [transport, client],
  );
}

function useCore<T>(name: string, load: (transport: Transport) => Promise<T>) {
  const transport = useTransport();
  return useQuery({ queryKey: [CORE, name], queryFn: () => load(transport) });
}

export const useAppStatus = () => useCore('status', (transport) => transport.appStatus());
export const useAppInfo = () => useCore('info', (transport) => transport.appInfo());
export const useToday = () => useCore('today', (transport) => transport.today());
export const useRepos = () => useCore('repos', (transport) => transport.repos());
export const useCi = () => useCore('ci', (transport) => transport.ci());
export const useAccounts = () => useCore('accounts', (transport) => transport.accounts());
export const useDataStatus = () => useCore('dataStatus', (transport) => transport.dataStatus());
export const useSyncActivity = () => useCore('activity', (transport) => transport.syncActivity());
export const useAudit = () => useCore('audit', (transport) => transport.audit());
export const useCalendar = () => useCore('calendar', (transport) => transport.calendar());
export const useInventory = () => useCore('inventory', (transport) => transport.inventory());
export const useSettings = () => useCore('settings', (transport) => transport.settings());

/** Aplica en el acto los ajustes que devuelve un cambio. */
export function useStoreSettings(): (settings: Settings) => void {
  const client = useQueryClient();
  return (settings) => client.setQueryData([CORE, 'settings'], settings);
}

/** Las fuentes instaladas no cambian con los datos. */
export function useFonts() {
  const transport = useTransport();
  return useQuery({ queryKey: ['fonts'], queryFn: () => transport.fonts() });
}

/** Los temas propios. Sin `enabled` no se pide: la mayoría no usa ninguno. */
export function useThemes(enabled = true) {
  const transport = useTransport();
  return useQuery({
    queryKey: [CORE, 'themes'],
    queryFn: () => transport.themes(),
    enabled,
  });
}

const UPDATE = ['update'];

/**
 * Si hay versión nueva. Se pide una vez, ya con la ventana pintada; el núcleo decide si toca preguntar a GitHub. No va
 * bajo «core»: los cambios de datos no la mueven.
 */
export function useUpdate() {
  const transport = useTransport();
  return useQuery({
    queryKey: UPDATE,
    queryFn: () => transport.checkUpdate(false),
    gcTime: Infinity,
  });
}

/** Aplica lo que responde una comprobación pedida a mano. */
export function useStoreUpdate(): (status: UpdateStatus) => void {
  const client = useQueryClient();
  return (status) => client.setQueryData(UPDATE, status);
}

/** Vuelve a pedir ya uno de los datos del núcleo, sin esperar a su aviso. */
export function useRefreshCore() {
  const client = useQueryClient();
  return (name: 'assistant' | 'note' | 'activity') =>
    client.invalidateQueries({ queryKey: [CORE, name] });
}

/** Cómo está el asistente. Es local: no llama a ningún proveedor. */
export const useAssistant = () => useCore('assistant', (transport) => transport.assistant());
export const useNoteSettings = () => useCore('note', (transport) => transport.noteSettings());

/** Se vuelve a leer al mostrarlo: la sesión puede haber caducado. */
export function useGithubApp() {
  const transport = useTransport();
  return useQuery({
    queryKey: ['github', 'app'],
    queryFn: () => transport.githubApp(),
    staleTime: 0,
  });
}
