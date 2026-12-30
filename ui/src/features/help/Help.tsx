/**
 * El porqué de cada cosa, en el sitio. Se abre con un botón (teclado y pantalla táctil, no solo con el ratón) y todo
 * ello se puede ocultar, y se recuerda.
 */
import { useId, useState, type ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import { useInterface, useRemember } from '../../app/remember';
import { useSession } from '../../app/session';
import { openGuide } from '../guide/open';
import styles from './Help.module.css';

export function useHelpHidden(): [boolean, (hidden: boolean) => void] {
  const hidden = !useInterface().showHelp;
  const remember = useRemember();
  return [
    hidden,
    (next) => {
      remember({ key: 'showHelp', value: !next }).catch(() => undefined);
    },
  ];
}

export const TERMS = [
  'pr',
  'ci',
  'dependabot',
  'runner',
  'token',
  'criticalAlert',
  'secret',
  'deployment',
  'commit',
  'branch',
  'stash',
  'conflict',
  'rebase',
  'squash',
  'worktree',
] as const;
export type Term = (typeof TERMS)[number];

/** La frase que dice por qué importa algo. */
export function Why({ children }: { children: ReactNode }) {
  const [hidden] = useHelpHidden();
  return hidden ? null : <p className={styles['why']}>{children}</p>;
}

/** «¿Qué es un runner?»: se despliega debajo y se cierra con Escape. */
export function Explain({
  term,
  more,
}: {
  term: Term;
  /** Lo que se añade cuando no se dice fuera. */
  more?: string | undefined;
}) {
  const { t } = useTranslation();
  const [hidden] = useHelpHidden();
  const [open, setOpen] = useState(false);
  const session = useSession();
  const id = useId();
  if (hidden) {
    return null;
  }
  return (
    <span
      className={styles['explain']}
      onKeyDown={(event) => {
        if (open && event.key === 'Escape') {
          event.preventDefault();
          setOpen(false);
        }
      }}
    >
      <button
        type="button"
        className={styles['term']}
        aria-expanded={open}
        aria-controls={open ? id : undefined}
        onClick={() => setOpen(!open)}
      >
        <span className={styles['mark']} aria-hidden="true">
          {t('help.mark')}
        </span>
        {t(`help.${term}.ask`)}
      </button>
      {open && (
        <span id={id} className={styles['text']}>
          {t(`help.${term}.text`)}
          {more && ` ${more}`}{' '}
          <button
            type="button"
            className={styles['guide']}
            onClick={() => openGuide(session, 'words')}
          >
            {t('help.guide')}
          </button>
        </span>
      )}
    </span>
  );
}
