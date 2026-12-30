/** El botón y Ctrl+K. La paleta en sí se carga al abrirla. */
import { lazy, Suspense, useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Glyph } from '../../components/Icon';
import styles from './PaletteHost.module.css';

const Palette = lazy(async () => ({ default: (await import('./Palette')).Palette }));

export function PaletteHost() {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      const combination = (event.ctrlKey || event.metaKey) && !event.altKey && !event.shiftKey;
      if (!combination || event.key.toLowerCase() !== 'k') {
        return;
      }
      // Con otro diálogo abierto, el foco no sale de él.
      if (!document.querySelector('dialog[open]:not([data-palette])')) {
        event.preventDefault();
        setOpen((current) => !current);
      } else if (document.querySelector('dialog[data-palette][open]')) {
        event.preventDefault();
        setOpen(false);
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, []);
  return (
    <>
      <button
        type="button"
        className={styles['open']}
        aria-haspopup="dialog"
        aria-keyshortcuts="Control+K"
        onClick={() => setOpen(true)}
      >
        <Glyph name="search" />
        <span>{t('palette.open')}</span>
        <kbd aria-hidden="true">{t('palette.shortcut')}</kbd>
      </button>
      {open && (
        <Suspense>
          <Palette onClose={() => setOpen(false)} />
        </Suspense>
      )}
    </>
  );
}
