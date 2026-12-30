import { useId, useRef, type ComponentProps } from 'react';
import { useTranslation } from 'react-i18next';
import styles from './Field.module.css';
import { Glyph } from './Icon';

/** Un campo de búsqueda con su etiqueta, lupa y botón para borrarlo. */
export function SearchField({
  label,
  value,
  onChange,
  ref,
  ...input
}: Omit<ComponentProps<'input'>, 'className' | 'id' | 'type' | 'value' | 'onChange'> & {
  label: string;
  value: string;
  onChange: (value: string) => void;
}) {
  const id = useId();
  const own = useRef<HTMLInputElement | null>(null);
  const { t } = useTranslation();
  return (
    <div className={`${styles['field']} ${styles['search']}`}>
      <label htmlFor={id}>{label}</label>
      <span className={styles['searchBox']}>
        <Glyph name="search" />
        <input
          {...input}
          ref={(node) => {
            own.current = node;
            if (typeof ref === 'function') {
              ref(node);
            } else if (ref) {
              ref.current = node;
            }
          }}
          id={id}
          type="search"
          className={styles['input']}
          value={value}
          autoComplete="off"
          spellCheck={false}
          onChange={(event) => onChange(event.target.value)}
        />
        {value !== '' && (
          <button
            type="button"
            className={styles['clear']}
            aria-label={t('search.clear', { label })}
            onClick={() => {
              onChange('');
              own.current?.focus();
            }}
          >
            <Glyph name="danger" />
          </button>
        )}
      </span>
    </div>
  );
}
