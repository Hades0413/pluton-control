/**
 * Lo que la aplicación recuerda entre arranques (lo guarda el núcleo en config.toml): propietario, tamaño de página,
 * explicaciones, pantalla de inicio, menú y vistas. Cada cambio se ve en el acto; si no se puede guardar, se deshace.
 */
import { useQueryClient } from '@tanstack/react-query';
import type { InterfacePreferences } from '../bindings/InterfacePreferences';
import type { Module } from '../bindings/Module';
import type { PreferenceChange } from '../bindings/PreferenceChange';
import type { Settings } from '../bindings/Settings';
import { useTransport } from '../transport/transport';
import { useSettings, useStoreSettings } from './queries';
import { ROUTES } from './router';

export const DEFAULT_INTERFACE: InterfacePreferences = {
  selectedOwner: '',
  pageSize: 25,
  showHelp: true,
  reviewDependencies: false,
  startScreen: 'today',
  moduleOrder: [],
  hiddenModules: [],
  views: [],
};

export type InterfaceChange = Extract<
  PreferenceChange,
  {
    key:
      | 'selectedOwner'
      | 'pageSize'
      | 'showHelp'
      | 'reviewDependencies'
      | 'startScreen'
      | 'moduleOrder'
      | 'hiddenModules'
      | 'savedViews';
  }
>;

/** «Hoy» y «Ajustes» no se ocultan. */
export const canHide = (module: Module) => module !== 'today' && module !== 'settings';

/** El orden elegido; lo que no esté en él, al final en su orden de fábrica. */
export const orderedModules = (order: readonly Module[]): Module[] => [
  ...new Set<Module>([...order, ...ROUTES]),
];

export function useInterface(): InterfacePreferences {
  return useSettings().data?.preferences.interface ?? DEFAULT_INTERFACE;
}

export function useRemember(): (change: InterfaceChange) => Promise<void> {
  const transport = useTransport();
  const client = useQueryClient();
  const store = useStoreSettings();
  return (change) => {
    const field = change.key === 'savedViews' ? 'views' : change.key;
    client.setQueryData<Settings>(
      ['core', 'settings'],
      (old) =>
        old && {
          ...old,
          preferences: {
            ...old.preferences,
            interface: { ...old.preferences.interface, [field]: change.value },
          },
        },
    );
    return transport.setPreference(change).then(store, (error: unknown) => {
      // Vuelve a lo que de verdad está guardado.
      void client.invalidateQueries({ queryKey: ['core', 'settings'] });
      throw error;
    });
  };
}
