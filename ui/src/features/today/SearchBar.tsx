/** La búsqueda de «Hoy». Ctrl+F la enfoca; Escape la vacía (lo hace el propio campo). */
import { useEffect, useId, useRef } from 'react';
import { useTranslation } from 'react-i18next';
import { Button } from '../../components/Button';
import { Select } from '../../components/Select';
import { SavedViews } from '../views/SavedViews';
import { changed, MAX_SEARCH, restore } from '../views/views';
import {
  isFiltering,
  NO_TODAY_FILTERS,
  TODAY_RULES,
  TODAY_VIEWS,
  type TodayFilters,
} from './filters';
import styles from './Today.module.css';

export function SearchBar({
  filters,
  shown,
  total,
  onChange,
}: {
  filters: TodayFilters;
  shown: number;
  total: number;
  onChange: (filters: TodayFilters) => void;
}) {
  const { t } = useTranslation();
  const id = useId();
  const input = useRef<HTMLInputElement>(null);
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if ((event.ctrlKey || event.metaKey) && !event.altKey && event.key.toLowerCase() === 'f') {
        // Con un diálogo abierto, el foco no sale de él.
        if (!document.querySelector('dialog[open]')) {
          event.preventDefault();
          input.current?.focus();
          input.current?.select();
        }
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, []);
  return (
    <div className={styles['find']} role="search">
      <div className={styles['fields']}>
        <div className={styles['search']}>
          <label htmlFor={id}>{t('today.search')}</label>
          <input
            ref={input}
            id={id}
            type="search"
            value={filters.search}
            maxLength={MAX_SEARCH}
            autoComplete="off"
            spellCheck={false}
            aria-keyshortcuts="Control+F"
            onChange={(event) => onChange({ ...filters, search: event.target.value })}
          />
        </div>
        <Select
          label={t('today.only')}
          value={filters.only}
          options={[
            ['all', t('filters.all')],
            ['critical', t('today.onlyCritical')],
          ]}
          onChange={(only) => onChange({ ...filters, only })}
        />
        <Select
          label={t('filters.label')}
          value={filters.label}
          options={[
            ['', t('filters.all')],
            ['work', t('label.work')],
            ['client', t('label.client')],
          ]}
          onChange={(label) => onChange({ ...filters, label })}
        />
      </div>
      <SavedViews
        screen="today"
        factory={TODAY_VIEWS}
        current={changed(filters, NO_TODAY_FILTERS)}
        onApply={(values) => onChange(restore(values, NO_TODAY_FILTERS, TODAY_RULES))}
      />
      <div className={styles['matches']}>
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
      </div>
    </div>
  );
}
