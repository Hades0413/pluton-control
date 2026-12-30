/** Apariencia, arranque y archivos de configuración. Cada cambio se guarda y se aplica en el acto. */
import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useFonts, useSettings, useStoreSettings } from '../../app/queries';
import type { PreferenceChange } from '../../bindings/PreferenceChange';
import type { Settings } from '../../bindings/Settings';
import { Button } from '../../components/Button';
import { Checkbox } from '../../components/Checkbox';
import { ProblemText } from '../../components/ProblemText';
import { QueryView } from '../../components/QueryView';
import { Select } from '../../components/Select';
import { ErrorState } from '../../components/States';
import { useHelpHidden } from '../help/Help';
import { errorCode, useTransport, type TransportErrorCode } from '../../transport/transport';
import { CustomThemes } from '../themes/CustomThemes';
import { ThemeSelect } from '../themes/ThemeSelect';
import { PcSwitch } from '../pc/PcSwitch';
import { MenuSettings } from './MenuSettings';
import styles from './Settings.module.css';

const SIZES = ['12', '13', '14', '15', '16', '17', '18', '19', '20'] as const;

/** Guarda un cambio y deja a la vista el error si no se pudo. */
function useSave() {
  const store = useStoreSettings();
  const [failure, setFailure] = useState<TransportErrorCode | null>(null);
  const save = (change: Promise<Settings>) => {
    change.then(
      (settings) => {
        store(settings);
        setFailure(null);
      },
      (error: unknown) => setFailure(errorCode(error)),
    );
  };
  return { save, failure };
}

function FontSelect({
  label,
  value,
  families,
  onChange,
}: {
  label: string;
  value: string | null;
  families: readonly string[];
  onChange: (value: string | null) => void;
}) {
  const { t } = useTranslation();
  const options: (readonly [string, string])[] = [
    ['', t('preferences.systemFont')],
    ...families.map((name) => [name, name] as const),
  ];
  // La guardada puede haber dejado de estar instalada: se dice, no se cambia por otra.
  if (value !== null && !families.includes(value)) {
    options.push([value, t('preferences.missingFont', { name: value })]);
  }
  return (
    <Select
      label={label}
      value={value ?? ''}
      options={options}
      onChange={(chosen) => onChange(chosen === '' ? null : chosen)}
    />
  );
}

function Appearance({ settings }: { settings: Settings }) {
  const { t } = useTranslation();
  const transport = useTransport();
  const fonts = useFonts().data;
  const { save, failure } = useSave();
  const { preferences } = settings;
  const [helpHidden, setHelpHidden] = useHelpHidden();
  const change = (next: PreferenceChange) => save(transport.setPreference(next));
  return (
    <section className={styles['section']} aria-labelledby="appearance">
      <h2 id="appearance">{t('preferences.title')}</h2>
      <div className={styles['controls']}>
        <ThemeSelect settings={settings} />
        <Select
          label={t('preferences.language')}
          value={preferences.language}
          // Cada idioma se llama como en sí mismo.
          options={(['es', 'en'] as const).map((code) => [
            code,
            t(`preferences.languages.${code}`),
          ])}
          onChange={(value) => change({ key: 'language', value })}
        />
        <Select
          label={t('preferences.density')}
          value={preferences.density}
          options={(['comfortable', 'compact'] as const).map((density) => [
            density,
            t(`preferences.densities.${density}`),
          ])}
          onChange={(value) => change({ key: 'density', value })}
        />
        <Select
          label={t('preferences.fontSize')}
          value={String(preferences.fontSize) as (typeof SIZES)[number]}
          options={SIZES.map((size) => [size, t('preferences.pixels', { size })])}
          onChange={(value) => change({ key: 'fontSize', value: Number(value) })}
        />
        <FontSelect
          label={t('preferences.fontUi')}
          value={preferences.fontUi}
          families={fonts?.all ?? []}
          onChange={(value) => change({ key: 'fontUi', value })}
        />
        <FontSelect
          label={t('preferences.fontMono')}
          value={preferences.fontMono}
          families={fonts?.monospace ?? []}
          onChange={(value) => change({ key: 'fontMono', value })}
        />
      </div>
      <CustomThemes settings={settings} />
      <Checkbox
        label={t('help.show')}
        checked={!helpHidden}
        onChange={(shown) => setHelpHidden(!shown)}
      />
      <p className={styles['muted']}>{t('help.showNote')}</p>
      <div className={styles['actions']}>
        <Button onClick={() => save(transport.resetPreferences())}>{t('preferences.reset')}</Button>
      </div>
      {failure && <ErrorState code={failure} />}
    </section>
  );
}

function Startup({ settings }: { settings: Settings }) {
  const { t } = useTranslation();
  const transport = useTransport();
  const { save, failure } = useSave();
  const { autostart, trayAvailable } = settings;
  const enabled = autostart.mode !== 'off';
  const hidden = autostart.mode === 'hidden';
  return (
    <section className={styles['section']} aria-labelledby="startup">
      <h2 id="startup">{t('startup.title')}</h2>
      {autostart.available ? (
        <>
          <Checkbox
            label={t('startup.autostart')}
            checked={enabled}
            onChange={(checked) => save(transport.setAutostart(checked, hidden))}
          />
          {/* Sin bandeja no se ofrece, pero si ya está puesto se puede quitar. */}
          {enabled && (trayAvailable || hidden) && (
            <Checkbox
              label={t('startup.hidden')}
              checked={hidden}
              onChange={(checked) => save(transport.setAutostart(true, checked))}
            />
          )}
          {autostart.otherExecutable && (
            <div className={styles['actions']}>
              <p>{t('startup.otherExecutable')}</p>
              <Button onClick={() => save(transport.setAutostart(true, hidden))}>
                {t('startup.useThisOne')}
              </Button>
            </div>
          )}
        </>
      ) : (
        <p>{t('startup.unavailable')}</p>
      )}
      <p className={styles['muted']}>
        {t(trayAvailable ? 'startup.closeHides' : 'startup.closeQuits')}
      </p>
      {failure && <ErrorState code={failure} />}
    </section>
  );
}

function Files({ settings }: { settings: Settings }) {
  const { t } = useTranslation();
  const problems = [
    ...(settings.labelsProblem ? [settings.labelsProblem] : []),
    ...settings.warnings,
  ];
  return (
    <section className={styles['section']} aria-labelledby="files">
      <h2 id="files">{t('config.title')}</h2>
      {problems.length > 0 && (
        <ul className={styles['problems']} aria-label={t('config.problems')}>
          {problems.map((problem) => (
            <li key={`${problem.file}/${problem.line}/${problem.key}/${problem.kind}`}>
              <ProblemText problem={problem} />
            </li>
          ))}
        </ul>
      )}
      {settings.labelsProblem && <p role="alert">{t('config.blocked')}</p>}
      {settings.configDir !== null && (
        <p className={styles['muted']}>{t('config.folder', { dir: settings.configDir })}</p>
      )}
      <p className={styles['muted']}>{t('config.about')}</p>
    </section>
  );
}

export function Preferences() {
  const { t } = useTranslation();
  return (
    <QueryView query={useSettings()}>
      {(settings) => (
        <>
          <Appearance settings={settings} />
          <MenuSettings />
          <section className={styles['section']} aria-labelledby="mypc">
            <h2 id="mypc">{t('pc.title')}</h2>
            <PcSwitch settings={settings} />
          </section>
          <Startup settings={settings} />
          <Files settings={settings} />
        </>
      )}
    </QueryView>
  );
}
