import { useId } from 'react';
import styles from './Field.module.css';
import { Glyph } from './Icon';

/** Lista desplegable nativa: teclado y lector de pantalla sin nada que reimplementar. */
export function Select<T extends string>({
  label,
  value,
  options,
  onChange,
  hideLabel = false,
}: {
  label: string;
  value: T;
  options: readonly (readonly [T, string])[];
  onChange: (value: T) => void;
  /** La etiqueta solo para el lector de pantalla: las opciones ya dicen qué se elige. */
  hideLabel?: boolean;
}) {
  const id = useId();
  return (
    <div className={styles['field']}>
      <label htmlFor={id} className={hideLabel ? 'visually-hidden' : undefined}>
        {label}
      </label>
      <span className={styles['select']}>
        <select
          id={id}
          className={styles['input']}
          value={value}
          onChange={(event) => {
            // Solo se admite lo que está en la lista.
            const chosen = options.find(([option]) => option === event.target.value);
            if (chosen) {
              onChange(chosen[0]);
            }
          }}
        >
          {options.map(([option, text]) => (
            <option key={option} value={option}>
              {text}
            </option>
          ))}
        </select>
        <Glyph name="chevron" />
      </span>
    </div>
  );
}
