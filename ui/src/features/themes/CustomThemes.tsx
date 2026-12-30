/** Los temas propios: exportar el que se ve, importar uno y saber por qué alguno no vale. */
import { useQueryClient } from '@tanstack/react-query';
import { useId, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useThemes } from '../../app/queries';
import type { Settings } from '../../bindings/Settings';
import type { ThemeColors } from '../../bindings/ThemeColors';
import type { ThemeProblem } from '../../bindings/ThemeProblem';
import type { ThemeSaved } from '../../bindings/ThemeSaved';
import { Button } from '../../components/Button';
import { QueryView } from '../../components/QueryView';
import { ErrorState } from '../../components/States';
import { errorCode, useTransport, type TransportErrorCode } from '../../transport/transport';
import { Problems } from './Problems';
import { THEME_TOKENS } from './tokens';
import styles from './Themes.module.css';

/** El mismo tope que el núcleo: no se lee un archivo enorme para rechazarlo. */
const MAX_FILE = 16 * 1024;

/** Los colores que se están viendo ahora. */
function shownColors(name: string): ThemeColors {
  const root = document.documentElement;
  const computed = getComputedStyle(root);
  return {
    name,
    base: root.dataset['theme'] === 'light' ? 'light' : 'dark',
    colors: Object.fromEntries(
      THEME_TOKENS.map((token) => [
        token,
        computed.getPropertyValue(`--color-${token}`).trim().toLowerCase(),
      ]),
    ),
  };
}

type Outcome =
  | { kind: 'saved'; how: 'imported' | 'exported'; id: string }
  | { kind: 'refused'; problems: ThemeProblem[] }
  | { kind: 'failed'; code: TransportErrorCode };

export function CustomThemes({ settings }: { settings: Settings }) {
  const { t } = useTranslation();
  const transport = useTransport();
  const client = useQueryClient();
  const themes = useThemes();
  const fileId = useId();
  const [outcome, setOutcome] = useState<Outcome | null>(null);
  const [busy, setBusy] = useState(false);
  const chosen = settings.preferences.customTheme;

  const run = (how: 'imported' | 'exported', work: () => Promise<ThemeSaved>) => {
    setOutcome(null);
    setBusy(true);
    work()
      .then(
        ({ id, problems }) => {
          setOutcome(id === null ? { kind: 'refused', problems } : { kind: 'saved', how, id });
          return client.invalidateQueries({ queryKey: ['core', 'themes'] });
        },
        (error: unknown) => setOutcome({ kind: 'failed', code: errorCode(error) }),
      )
      .finally(() => setBusy(false));
  };

  return (
    <div className={styles['themes']} role="group" aria-labelledby="own-themes">
      <h3 id="own-themes">{t('themes.title')}</h3>
      <p className={styles['muted']}>{t('themes.about')}</p>
      <QueryView query={themes}>
        {({ folder, themes: files }) => {
          const broken = files.filter((file) => file.theme === null);
          const missing = chosen !== null && !files.some((file) => file.id === chosen);
          return (
            <>
              {missing && <p role="alert">{t('themes.missing', { id: chosen })}</p>}
              {broken.length > 0 && (
                <ul className={styles['broken']} aria-label={t('themes.broken')}>
                  {broken.map((file) => (
                    <li key={file.id}>
                      <p>
                        {t(file.id === chosen ? 'themes.notInUse' : 'themes.notValid', {
                          id: file.id,
                        })}
                      </p>
                      <Problems problems={file.problems} />
                    </li>
                  ))}
                </ul>
              )}
              {folder !== null && (
                <p className={styles['muted']}>{t('themes.folder', { dir: folder })}</p>
              )}
            </>
          );
        }}
      </QueryView>
      <div className={styles['actions']}>
        <Button
          disabled={busy}
          onClick={() =>
            run('exported', () => transport.exportTheme(shownColors(t('themes.exportName'))))
          }
        >
          {t('themes.export')}
        </Button>
        {/* El campo de archivo del sistema no sigue el tema ni el idioma: se deja fuera de la vista y pulsa su etiqueta. */}
        <span className={styles['import']}>
          <input
            id={fileId}
            type="file"
            accept=".toml"
            disabled={busy}
            onChange={(event) => {
              const input = event.currentTarget;
              const file = input.files?.[0];
              if (!file) {
                return;
              }
              if (file.size > MAX_FILE) {
                setOutcome({ kind: 'refused', problems: [{ kind: 'tooLarge' }] });
              } else {
                run('imported', async () => transport.importTheme(file.name, await file.text()));
              }
              // El mismo archivo se puede volver a elegir tras corregirlo.
              input.value = '';
            }}
          />
          <label htmlFor={fileId}>{t('themes.import')}</label>
        </span>
      </div>
      <div role="status">
        {outcome?.kind === 'saved' && <p>{t(`themes.${outcome.how}`, { id: outcome.id })}</p>}
      </div>
      {outcome?.kind === 'refused' && (
        <div role="alert">
          <p>{t('themes.refused')}</p>
          <Problems problems={outcome.problems} />
        </div>
      )}
      {outcome?.kind === 'failed' && <ErrorState code={outcome.code} />}
    </div>
  );
}
