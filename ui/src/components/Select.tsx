import { useId } from 'react';
import styles from './Field.module.css';
import { Glyph } from './Icon';

type Option<T> = readonly [T, string];
/** Varias opciones bajo un mismo nombre (`<optgroup>`). */
export interface OptionGroup<T> {
  label: string;
  options: readonly Option<T>[];
}

const isGroup = <T,>(each: Option<T> | OptionGroup<T>): each is OptionGroup<T> =>
  !Array.isArray(each);

const option = <T extends string>([value, text]: Option<T>) => (
  <option key={value} value={value}>
    {text}
  </option>
);

/** Lista desplegable nativa: teclado y lector de pantalla sin nada que reimplementar. */
export function Select<T extends string>({
  label,
  value,
  options,
  onChange,
  hideLabel = false,
  disabled = false,
}: {
  label: string;
  value: T;
  options: readonly (Option<T> | OptionGroup<T>)[];
  onChange: (value: T) => void;
  /** La etiqueta solo para el lector de pantalla: las opciones ya dicen qué se elige. */
  hideLabel?: boolean;
  disabled?: boolean;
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
          disabled={disabled}
          onChange={(event) => {
            // Solo se admite lo que está en la lista.
            const chosen = options
              .flatMap((each) => (isGroup(each) ? each.options : [each]))
              .find(([wanted]) => wanted === event.target.value);
            if (chosen) {
              onChange(chosen[0]);
            }
          }}
        >
          {options.map((each) =>
            isGroup(each) ? (
              <optgroup key={each.label} label={each.label}>
                {each.options.map(option)}
              </optgroup>
            ) : (
              option(each)
            ),
          )}
        </select>
        <Glyph name="chevron" />
      </span>
    </div>
  );
}
