/** Buscar un cambio por lo que dice, quién lo hizo o su identificador. `/` lleva aquí. */
import { useEffect, useRef, type KeyboardEvent } from 'react';
import { useTranslation } from 'react-i18next';
import { Button } from '../../components/Button';
import { SearchField } from '../../components/SearchField';
import styles from './Graph.module.css';

export function CommitSearch({
  value,
  at,
  total,
  onChange,
  onStep,
  hideLabel = false,
  placeholder,
}: {
  value: string;
  /** El resultado en el que se está, desde 0; -1 si en ninguno. */
  at: number;
  total: number;
  onChange: (value: string) => void;
  onStep: (delta: 1 | -1) => void;
  hideLabel?: boolean;
  /** Si aquí se puede buscar algo más que en el grafo de CI. */
  placeholder?: string;
}) {
  const { t } = useTranslation();
  const box = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const listener = (event: globalThis.KeyboardEvent) => {
      const target = event.target instanceof Element ? event.target : null;
      if (
        event.key !== '/' ||
        event.defaultPrevented ||
        event.ctrlKey ||
        event.metaKey ||
        event.altKey ||
        target?.closest('input, textarea, select, dialog')
      ) {
        return;
      }
      event.preventDefault();
      box.current?.querySelector('input')?.focus();
    };
    document.addEventListener('keydown', listener);
    return () => document.removeEventListener('keydown', listener);
  }, []);

  const onKeyDown = (event: KeyboardEvent) => {
    if (event.key === 'Enter' && event.target instanceof HTMLInputElement) {
      event.preventDefault();
      onStep(event.shiftKey ? -1 : 1);
    }
  };

  const searching = value.trim() !== '';
  return (
    <div ref={box} className={styles['search']} onKeyDown={onKeyDown}>
      <SearchField
        hideLabel={hideLabel}
        label={t('ci.graph.search')}
        value={value}
        onChange={onChange}
        aria-keyshortcuts="/"
        placeholder={placeholder ?? t('ci.graph.searchHint')}
      />
      <span className={styles['found']} role="status">
        {searching &&
          (total === 0 ? t('ci.graph.noMatch') : t('ci.graph.match', { at: at + 1, total }))}
      </span>
      <Button
        disabled={total === 0}
        aria-label={t('ci.graph.previousMatch')}
        onClick={() => onStep(-1)}
      >
        <span aria-hidden="true">↑</span>
      </Button>
      <Button disabled={total === 0} aria-label={t('ci.graph.nextMatch')} onClick={() => onStep(1)}>
        <span aria-hidden="true">↓</span>
      </Button>
    </div>
  );
}
