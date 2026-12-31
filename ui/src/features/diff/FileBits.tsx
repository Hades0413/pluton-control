/** Lo que se repite en el árbol y en la cabecera de cada archivo: su estado y sus cifras. */
import { useTranslation } from 'react-i18next';
import type { FileStatus } from '../../bindings/FileStatus';
import styles from './ChangesViewer.module.css';

/** Las letras de git: quien no las conozca tiene la palabra al pasar el ratón y en el lector. */
const LETTERS: Record<FileStatus, string> = {
  added: 'A',
  removed: 'D',
  modified: 'M',
  changed: 'M',
  renamed: 'R',
  copied: 'C',
  unchanged: '=',
};

export function Kind({ status }: { status: FileStatus }) {
  const { t } = useTranslation();
  const word = t(`detail.pull.fileStatus.${status}`);
  return (
    <span className={styles['kind']} data-status={status} title={word}>
      <span aria-hidden="true">{LETTERS[status]}</span>
      <span className="visually-hidden">{word}</span>
    </span>
  );
}

export function Counts({ additions, deletions }: { additions: number; deletions: number }) {
  const { t, i18n } = useTranslation();
  const format = new Intl.NumberFormat(i18n.language);
  return (
    <span className={styles['counts']}>
      <span className={styles['plus']}>
        <span aria-hidden="true">+{format.format(additions)}</span>
        <span className="visually-hidden">{t('detail.pull.linesAdded', { count: additions })}</span>
      </span>
      <span className={styles['minus']}>
        <span aria-hidden="true">−{format.format(deletions)}</span>
        <span className="visually-hidden">
          {t('detail.pull.linesRemoved', { count: deletions })}
        </span>
      </span>
    </span>
  );
}
