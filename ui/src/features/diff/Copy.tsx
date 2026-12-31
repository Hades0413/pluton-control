/** Copiar con un icono: en una lista de archivos, un botón con texto en cada uno sería ruido. */
import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import styles from './ChangesViewer.module.css';

export function Copy({ text, label }: { text: string; label: string }) {
  const { t } = useTranslation();
  const [result, setResult] = useState<'copied' | 'copyFailed' | null>(null);
  return (
    <>
      <button
        type="button"
        className={styles['icon']}
        aria-label={label}
        title={result ? t(`copy.${result}`) : label}
        onClick={() => {
          setResult(null);
          Promise.resolve()
            .then(() => navigator.clipboard.writeText(text))
            .then(
              () => setResult('copied'),
              () => setResult('copyFailed'),
            );
        }}
      >
        <svg viewBox="0 0 16 16" aria-hidden="true" focusable="false">
          <path
            d={
              result === 'copied'
                ? 'M3 8.5l3.2 3.2L13 4.8'
                : result === 'copyFailed'
                  ? 'M4 4l8 8M12 4l-8 8'
                  : 'M6 6h7.5v7.5H6zM10 3.500v-1H2.500V10h1'
            }
          />
        </svg>
      </button>
      <span className="visually-hidden" role="status">
        {result && t(`copy.${result}`)}
      </span>
    </>
  );
}
