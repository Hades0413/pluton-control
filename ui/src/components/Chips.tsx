/** Filtros rápidos: botones con su recuento; el puesto se marca también con borde y peso, no solo con color. */
import styles from './Chips.module.css';

export function Chips<T extends string>({
  label,
  value,
  options,
  onChange,
}: {
  label: string;
  value: T;
  options: readonly (readonly [T, string, number?])[];
  onChange: (value: T) => void;
}) {
  return (
    <div className={styles['chips']} role="group" aria-label={label}>
      {options.map(([option, text, count]) => (
        <button
          key={option}
          type="button"
          className={styles['chip']}
          aria-pressed={option === value}
          onClick={() => onChange(option)}
        >
          {text}
          {count !== undefined && <span className={styles['count']}> {count}</span>}
        </button>
      ))}
    </div>
  );
}
