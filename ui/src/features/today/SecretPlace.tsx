/** Dónde está una clave: de la ruta se recorta el principio, nunca el archivo ni la línea. */
import { useTranslation } from 'react-i18next';
import type { InboxItem } from '../../bindings/InboxItem';
import styles from './SecretPlace.module.css';

export function SecretPlace({ item }: { item: Extract<InboxItem, { kind: 'leakedSecret' }> }) {
  const { t } = useTranslation();
  const { path, line, number } = item;
  if (!path) {
    return <span className={styles['number']}>{t('today.alertNumber', { number })}</span>;
  }
  const at = line === null ? '' : `:${line}`;
  const cut = path.lastIndexOf('/') + 1;
  return (
    <span className={styles['place']} title={`${path}${at}`}>
      {/* La ruta entera, seguida, para el lector de pantalla. */}
      <span className="visually-hidden">
        {path}
        {at}
      </span>
      {cut > 0 && (
        <span className={styles['folder']} aria-hidden="true">
          {path.slice(0, cut)}
        </span>
      )}
      <span className={styles['file']} aria-hidden="true">
        {path.slice(cut)}
        {at}
      </span>
    </span>
  );
}
