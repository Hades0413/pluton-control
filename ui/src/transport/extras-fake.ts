/** El transporte de las pruebas para «Tendencias», los temas y «Mi PC». */
import type { PcStatus } from '../bindings/PcStatus';
import type { Settings } from '../bindings/Settings';
import type { ThemeCatalog } from '../bindings/ThemeCatalog';
import type { ThemeSaved } from '../bindings/ThemeSaved';
import type { Trends } from '../bindings/Trends';
import type { ExtrasTransport } from './extras';

export interface ExtrasData {
  /** Sin dato, ninguna foto todavía. */
  trends?: Trends;
  themes?: ThemeCatalog;
  /** Sin dato, importar y exportar crean `nuevo`. */
  themeSaved?: ThemeSaved;
  pcStatus?: PcStatus;
}

export const EMPTY_PC: PcStatus = {
  disks: [],
  memory: null,
  uptimeSecs: null,
  rebootRequired: null,
  updates: null,
};

export function createFakeExtras(
  data: () => ExtrasData & { settings: Settings },
  answer: <T>(name: keyof ExtrasTransport, value: () => T) => Promise<T>,
): ExtrasTransport {
  const saved = () => data().themeSaved ?? { id: 'nuevo', problems: [] };
  return {
    trends: () =>
      answer('trends', () => data().trends ?? { today: 20_000, retentionDays: 400, days: [] }),
    themes: () =>
      answer('themes', () => data().themes ?? { folder: '~/.config/example/themes', themes: [] }),
    importTheme: () => answer('importTheme', saved),
    exportTheme: () => answer('exportTheme', saved),
    pc: () =>
      answer('pc', () => {
        const enabled = data().settings.preferences.myPc;
        return { enabled, status: enabled ? (data().pcStatus ?? EMPTY_PC) : null };
      }),
  };
}
