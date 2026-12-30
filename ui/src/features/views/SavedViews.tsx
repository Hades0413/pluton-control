/** Aplicar, guardar, renombrar y borrar vistas de una pantalla. */
import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useInterface, useRemember } from '../../app/remember';
import type { SavedView } from '../../bindings/SavedView';
import type { ViewScreen } from '../../bindings/ViewScreen';
import { Button } from '../../components/Button';
import { Dialog, DialogActions } from '../../components/Dialog';
import { Field } from '../../components/Field';
import { ErrorState } from '../../components/States';
import { errorCode, type TransportErrorCode } from '../../transport/transport';
import styles from './SavedViews.module.css';
import { MAX_VIEW_NAME, MAX_VIEWS, nameProblem, sameValues, type FilterValues } from './views';

export interface FactoryView {
  id: 'critical' | 'clients' | 'unwatched';
  filters: FilterValues;
}

/** Guardar la lista entera y decir si no se ha podido. */
function useSaveViews() {
  const remember = useRemember();
  const [failure, setFailure] = useState<TransportErrorCode | null>(null);
  const save = (views: SavedView[], done: () => void) => {
    setFailure(null);
    remember({ key: 'savedViews', value: views }).then(done, (error: unknown) =>
      setFailure(errorCode(error)),
    );
  };
  return { save, failure };
}

function SaveDialog({
  screen,
  filters,
  onClose,
}: {
  screen: ViewScreen;
  filters: FilterValues;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const { views } = useInterface();
  const { save, failure } = useSaveViews();
  const [name, setName] = useState('');
  const [tried, setTried] = useState(false);
  const problem = nameProblem(name, screen, views);
  return (
    <Dialog title={t('views.saveTitle')} onClose={onClose}>
      <form
        onSubmit={(event) => {
          event.preventDefault();
          setTried(true);
          if (!problem) {
            save([...views, { name: name.trim(), screen, filters }], onClose);
          }
        }}
      >
        <Field
          label={t('views.name')}
          value={name}
          maxLength={MAX_VIEW_NAME}
          autoComplete="off"
          data-autofocus=""
          error={tried && problem ? t(`views.problem.${problem}`) : undefined}
          onChange={(event) => setName(event.target.value)}
        />
        {failure && <ErrorState code={failure} />}
        <DialogActions>
          <Button onClick={onClose}>{t('actions.cancel')}</Button>
          <Button variant="primary" type="submit">
            {t('views.save')}
          </Button>
        </DialogActions>
      </form>
    </Dialog>
  );
}

function ManagedView({ view }: { view: SavedView }) {
  const { t } = useTranslation();
  const { views } = useInterface();
  const { save, failure } = useSaveViews();
  const [name, setName] = useState(view.name);
  const problem = nameProblem(name, view.screen, views, view.name);
  const same = (each: SavedView) => each.screen === view.screen && each.name === view.name;
  return (
    <li>
      <form
        className={styles['managed']}
        onSubmit={(event) => {
          event.preventDefault();
          if (!problem) {
            save(
              views.map((each) => (same(each) ? { ...each, name: name.trim() } : each)),
              () => undefined,
            );
          }
        }}
      >
        <Field
          label={t('views.nameOf', { name: view.name })}
          value={name}
          maxLength={MAX_VIEW_NAME}
          autoComplete="off"
          error={problem ? t(`views.problem.${problem}`) : undefined}
          onChange={(event) => setName(event.target.value)}
        />
        <Button type="submit" aria-label={t('views.renameOf', { name: view.name })}>
          {t('views.rename')}
        </Button>
        <Button
          variant="danger"
          aria-label={t('views.deleteOf', { name: view.name })}
          onClick={() => {
            const dialog = document.activeElement?.closest('dialog');
            save(
              views.filter((each) => !same(each)),
              // La fila desaparece: el foco se queda en el diálogo.
              () => dialog?.querySelector<HTMLElement>('input, button')?.focus(),
            );
          }}
        >
          {t('views.delete')}
        </Button>
      </form>
      {failure && <ErrorState code={failure} />}
    </li>
  );
}

export function SavedViews({
  screen,
  factory,
  current,
  onApply,
  covered = () => false,
}: {
  screen: ViewScreen;
  factory: readonly FactoryView[];
  /** Lo que ya ofrece otro control: no se repite aquí (las guardadas se siguen gestionando). */
  covered?: (filters: FilterValues) => boolean;
  /** Los filtros puestos, sin lo que está como siempre. */
  current: FilterValues;
  onApply: (filters: FilterValues) => void;
}) {
  const { t } = useTranslation();
  const { views } = useInterface();
  const [open, setOpen] = useState<'save' | 'manage' | null>(null);
  const own = views.filter((view) => view.screen === screen);
  const all = [
    ...factory.map(({ id, filters }) => ({
      key: `factory:${id}`,
      name: t(`views.factory.${id}`),
      filters,
    })),
    ...own.map(({ name, filters }) => ({ key: `own:${name}`, name, filters })),
  ].filter(({ filters }) => !covered(filters));
  const filtered = Object.keys(current).length > 0;
  const full = views.length >= MAX_VIEWS;
  return (
    <div className={styles['views']} role="group" aria-label={t('views.label')}>
      <span aria-hidden="true">{t('views.label')}</span>
      {all.map(({ key, name, filters }) => {
        const applied = sameValues(filters, current);
        return (
          <button
            key={key}
            type="button"
            className={styles['view']}
            // Los filtros rápidos tienen nombres parecidos: el de la vista se distingue.
            aria-label={t('views.apply', { name })}
            aria-pressed={applied}
            // Pulsar la puesta la quita.
            onClick={() => onApply(applied ? {} : filters)}
          >
            {name}
          </button>
        );
      })}
      {filtered &&
        !covered(current) &&
        !all.some(({ filters }) => sameValues(filters, current)) && (
          <Button disabled={full} onClick={() => setOpen('save')}>
            {t('views.saveCurrent')}
          </Button>
        )}
      {filtered && full && <span>{t('views.full', { count: MAX_VIEWS })}</span>}
      {own.length > 0 && <Button onClick={() => setOpen('manage')}>{t('views.manage')}</Button>}
      {open === 'save' && (
        <SaveDialog screen={screen} filters={current} onClose={() => setOpen(null)} />
      )}
      {open === 'manage' && (
        <Dialog title={t('views.manageTitle')} onClose={() => setOpen(null)}>
          <ul className={styles['list']}>
            {own.map((view) => (
              <ManagedView key={view.name} view={view} />
            ))}
          </ul>
          <DialogActions>
            <Button onClick={() => setOpen(null)}>{t('actions.close')}</Button>
          </DialogActions>
        </Dialog>
      )}
    </div>
  );
}
