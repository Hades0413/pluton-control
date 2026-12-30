/** El desplegable del tema: los de serie y los propios que valen. */
import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useStoreSettings, useThemes } from '../../app/queries';
import type { Settings } from '../../bindings/Settings';
import { Select } from '../../components/Select';
import { ErrorState } from '../../components/States';
import { errorCode, useTransport, type TransportErrorCode } from '../../transport/transport';
import { chooseTheme, type ThemeChoice } from './choose';
import { BUILT_IN_THEMES } from './tokens';

export function ThemeSelect({ settings }: { settings: Settings }) {
  const { t } = useTranslation();
  const transport = useTransport();
  const store = useStoreSettings();
  const themes = useThemes().data?.themes ?? [];
  const [failure, setFailure] = useState<TransportErrorCode | null>(null);
  const { theme, customTheme } = settings.preferences;
  const options: (readonly [ThemeChoice, string])[] = [
    ...BUILT_IN_THEMES.map((each) => [each, t(`preferences.themes.${each}`)] as const),
    ...themes.flatMap(({ id, theme: colors }) =>
      colors ? [[`custom:${id}`, t('themes.own', { name: colors.name })] as const] : [],
    ),
  ];
  const chosen: ThemeChoice =
    customTheme !== null && options.some(([value]) => value === `custom:${customTheme}`)
      ? `custom:${customTheme}`
      : theme;
  return (
    <>
      <Select
        label={t('preferences.theme')}
        value={chosen}
        options={options}
        onChange={(choice) => {
          setFailure(null);
          chooseTheme(transport, customTheme, choice, store).catch((error: unknown) =>
            setFailure(errorCode(error)),
          );
        }}
      />
      {failure && <ErrorState code={failure} />}
    </>
  );
}
