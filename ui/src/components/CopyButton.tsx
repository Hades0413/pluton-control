import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Button } from './Button';
import styles from './CopyButton.module.css';

export function CopyButton({ text, label }: { text: string; label: string }) {
  const { t } = useTranslation();
  const [result, setResult] = useState<'copied' | 'copyFailed' | null>(null);
  return (
    <>
      <Button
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
        {label}
      </Button>
      <span className={styles['result']} role="status">
        {result && t(`copy.${result}`)}
      </span>
    </>
  );
}
