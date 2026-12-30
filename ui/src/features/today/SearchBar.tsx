/** El filtro de la lista de «Hoy». Ctrl+F lo enfoca; Escape lo vacía (lo hace el propio campo). */
import { useEffect, useRef, type ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import type { DataStatus } from '../../bindings/DataStatus';
import type { PriorityCount } from '../../bindings/PriorityCount';
import { Button } from '../../components/Button';
import { SearchField } from '../../components/SearchField';
import { Select } from '../../components/Select';
import { Toolbar } from '../../components/Toolbar';
import { SavedViews } from '../views/SavedViews';
import { changed, MAX_SEARCH, restore } from '../views/views';
import {
  isFiltering,
  NO_TODAY_FILTERS,
  TODAY_RULES,
  TODAY_VIEWS,
  type TodayFilters,
} from './filters';
import { Ledger } from './Ledger';
import styles from './Today.module.css';

interface Counted {
  totals: readonly PriorityCount[];
  shownByPriority: readonly PriorityCount[];
  data: DataStatus;
}

/** Todo lo que acota la lista, junto a ella. El campo va primero: nada de lo que cambia al escribir lo mueve. */
export function Filters({
  searchable,
  shown,
  total,
  totals,
  shownByPriority,
  data,
  filters,
  onChange,
}: Counted & {
  searchable: boolean;
  filters: TodayFilters;
  shown: number;
  total: number;
  onChange: (filters: TodayFilters) => void;
}) {
  const ledger = (
    <Ledger
      totals={totals}
      shown={shownByPriority}
      data={data}
      selected={filters.priority}
      // «Solo críticos» dejaría vacías las demás prioridades.
      onSelect={(priority) => onChange({ ...filters, priority, only: 'all' })}
    />
  );
  return searchable ? (
    <SearchBar filters={filters} shown={shown} total={total} onChange={onChange}>
      {ledger}
    </SearchBar>
  ) : (
    ledger
  );
}

function SearchBar({
  children,
  filters,
  shown,
  total,
  onChange,
}: {
  children: ReactNode;
  filters: TodayFilters;
  shown: number;
  total: number;
  onChange: (filters: TodayFilters) => void;
}) {
  const { t } = useTranslation();
  const input = useRef<HTMLInputElement>(null);
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if ((event.ctrlKey || event.metaKey) && !event.altKey && event.key.toLowerCase() === 'f') {
        // Con un diálogo abierto, el foco no sale de él.
        if (!document.querySelector('dialog[open]')) {
          event.preventDefault();
          // Arriba del todo, para que la lista quede a la vista debajo.
          input.current?.scrollIntoView?.({ block: 'start' });
          input.current?.focus();
          input.current?.select();
        }
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, []);
  return (
    <div className={styles['find']}>
      <Toolbar
        end={
          <>
            <p role="status">
              {isFiltering(filters) ? t('today.matches', { shown, count: total }) : ''}
            </p>
            {isFiltering(filters) && (
              <Button
                onClick={() => {
                  onChange(NO_TODAY_FILTERS);
                  input.current?.focus();
                }}
              >
                {t('filters.clear')}
              </Button>
            )}
          </>
        }
      >
        <SearchField
          ref={input}
          hideLabel
          label={t('today.search')}
          value={filters.search}
          maxLength={MAX_SEARCH}
          aria-keyshortcuts="Control+F"
          onChange={(search) => onChange({ ...filters, search })}
        />
        <Select
          hideLabel
          label={t('filters.label')}
          value={filters.label}
          options={[
            ['', t('filters.anyLabel')],
            ['work', t('label.work')],
            ['client', t('label.client')],
          ]}
          onChange={(label) => onChange({ ...filters, label })}
        />
        <SavedViews
          screen="today"
          factory={TODAY_VIEWS}
          current={changed(filters, NO_TODAY_FILTERS)}
          onApply={(values) => onChange(restore(values, NO_TODAY_FILTERS, TODAY_RULES))}
        />
      </Toolbar>
      {children}
    </div>
  );
}
