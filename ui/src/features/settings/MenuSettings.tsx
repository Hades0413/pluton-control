/** Qué se ve en el menú, en qué orden y por dónde se empieza. */
import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import {
  canHide,
  orderedModules,
  useInterface,
  useRemember,
  type InterfaceChange,
} from '../../app/remember';
import type { Module } from '../../bindings/Module';
import { Button } from '../../components/Button';
import { Checkbox } from '../../components/Checkbox';
import { Select } from '../../components/Select';
import { ErrorState } from '../../components/States';
import { errorCode, type TransportErrorCode } from '../../transport/transport';
import styles from './Settings.module.css';

export function MenuSettings() {
  const { t } = useTranslation();
  const remember = useRemember();
  const { moduleOrder, hiddenModules, startScreen } = useInterface();
  const [failure, setFailure] = useState<TransportErrorCode | null>(null);
  const [moved, setMoved] = useState('');
  const modules = orderedModules(moduleOrder);
  const shown = (module: Module) => !canHide(module) || !hiddenModules.includes(module);
  const save = (change: InterfaceChange) => {
    setFailure(null);
    remember(change).catch((error: unknown) => setFailure(errorCode(error)));
  };

  const move = (from: number, by: -1 | 1) => {
    const next = [...modules];
    const [module] = next.splice(from, 1);
    if (module) {
      next.splice(from + by, 0, module);
      save({ key: 'moduleOrder', value: next });
      setMoved(
        t('menu.moved', {
          name: t(`nav.${module}`),
          position: from + by + 1,
          total: next.length,
        }),
      );
    }
  };

  return (
    <section className={styles['section']} aria-labelledby="menu">
      <h2 id="menu">{t('menu.title')}</h2>
      <p className={styles['muted']}>{t('menu.about')}</p>
      <ol className={styles['modules']}>
        {modules.map((module, index) => {
          const name = t(`nav.${module}`);
          return (
            <li key={module}>
              <Checkbox
                label={canHide(module) ? name : t('menu.always', { name })}
                checked={shown(module)}
                disabled={!canHide(module)}
                onChange={(show) =>
                  save({
                    key: 'hiddenModules',
                    value: show
                      ? hiddenModules.filter((each) => each !== module)
                      : [...hiddenModules, module],
                  })
                }
              />
              {/* En los extremos no se desactivan: el foco se perdería al llegar. */}
              <Button
                aria-label={t('menu.up', { name })}
                aria-disabled={index === 0}
                onClick={() => index > 0 && move(index, -1)}
              >
                ↑
              </Button>
              <Button
                aria-label={t('menu.down', { name })}
                aria-disabled={index === modules.length - 1}
                onClick={() => index < modules.length - 1 && move(index, 1)}
              >
                ↓
              </Button>
            </li>
          );
        })}
      </ol>
      {moduleOrder.length > 0 && (
        <div>
          <Button onClick={() => save({ key: 'moduleOrder', value: [] })}>{t('menu.reset')}</Button>
        </div>
      )}
      <p className="visually-hidden" role="status">
        {moved}
      </p>
      <Select
        label={t('menu.start')}
        value={shown(startScreen) ? startScreen : 'today'}
        options={modules.filter(shown).map((module) => [module, t(`nav.${module}`)])}
        onChange={(value) => save({ key: 'startScreen', value })}
      />
      {failure && <ErrorState code={failure} />}
    </section>
  );
}
