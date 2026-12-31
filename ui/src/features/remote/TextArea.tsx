import { useId } from 'react';
import field from '../../components/Field.module.css';
import styles from './Remote.module.css';

/** El tope de GitHub para un comentario o una descripción. */
const MAX = 65_536;

export function TextArea({
  label,
  value,
  required = false,
  onChange,
}: {
  label: string;
  value: string;
  required?: boolean;
  onChange: (value: string) => void;
}) {
  const id = useId();
  return (
    <div className={field['field']}>
      <label htmlFor={id}>{label}</label>
      <textarea
        id={id}
        className={`${field['input']} ${styles['text']}`}
        value={value}
        required={required}
        maxLength={MAX}
        onChange={(event) => onChange(event.target.value)}
      />
    </div>
  );
}
