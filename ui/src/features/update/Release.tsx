/** Lo que se enseña de una versión disponible: notas como texto y el enlace a la publicación. Nada se instala solo. */
import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { UpdateResult } from '../../bindings/UpdateResult';
import { DisclosureButton } from '../../components/Disclosure';
import { OpenLink } from '../../components/OpenLink';
import styles from './Update.module.css';

type Available = Extract<UpdateResult, { state: 'available' }>;

export function Release({ release }: { release: Available }) {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  return (
    <>
      {release.notes && (
        <>
          <DisclosureButton open={open} onClick={() => setOpen(!open)}>
            {t('update.notes')}
          </DisclosureButton>
          {open && (
            <div
              className={styles['notes']}
              tabIndex={0}
              role="group"
              aria-label={t('update.notes')}
            >
              <p>{release.notes}</p>
              {release.notesTruncated && <p>{t('update.truncated')}</p>}
            </div>
          )}
        </>
      )}
      <div className={styles['actions']}>
        <OpenLink url={release.url} label={t('update.open')} subject={release.version} />
      </div>
    </>
  );
}
