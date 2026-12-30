/** Elegir un tema, desde Ajustes o desde la paleta: un tema propio manda sobre el de serie mientras esté puesto. */
import type { PreferenceChange } from '../../bindings/PreferenceChange';
import type { Settings } from '../../bindings/Settings';
import type { Transport } from '../../transport/transport';
import { BUILT_IN_THEMES } from './tokens';

/** `custom:<id>` o el nombre de uno de serie. */
export type ThemeChoice = (typeof BUILT_IN_THEMES)[number] | `custom:${string}`;

export async function chooseTheme(
  transport: Transport,
  current: string | null,
  choice: ThemeChoice,
  store: (settings: Settings) => void,
): Promise<void> {
  const builtIn = BUILT_IN_THEMES.find((theme) => theme === choice);
  const changes: PreferenceChange[] = [];
  if (builtIn) {
    if (current !== null) {
      changes.push({ key: 'customTheme', value: null });
    }
    changes.push({ key: 'theme', value: builtIn });
  } else {
    changes.push({ key: 'customTheme', value: choice.slice('custom:'.length) });
  }
  for (const change of changes) {
    store(await transport.setPreference(change));
  }
}
