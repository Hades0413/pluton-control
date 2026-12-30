import { useId, type ComponentProps } from 'react';
import styles from './Field.module.css';

/** Un campo de búsqueda con su etiqueta. */
export function SearchField({
  label,
  value,
  onChange,
  ...input
}: Omit<ComponentProps<'input'>, 'className' | 'id' | 'type' | 'value' | 'onChange'> & {
  label: string;
  value: string;
  onChange: (value: string) => void;
}) {
  const id = useId();
  return (
    <div className={`${styles['field']} ${styles['search']}`}>
      <label htmlFor={id}>{label}</label>
      <input
        {...input}
        id={id}
        type="search"
        className={styles['input']}
        value={value}
        autoComplete="off"
        spellCheck={false}
        onChange={(event) => onChange(event.target.value)}
      />
    </div>
  );
}
