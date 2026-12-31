import { useTranslation } from 'react-i18next';
import { DisclosureButton } from '../../components/Disclosure';
import { useState } from 'react';
import { OpenLink } from '../../components/OpenLink';
import { PERMISSIONS, READ_ONLY_TOKEN_URL, SCOPES } from './permissions';
import styles from './Accounts.module.css';

/** Qué pide el token clásico y para qué; quien solo quiera mirar tiene la otra opción plegada. */
export function Permissions() {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  return (
    <>
      <dl className={styles['scopes']}>
        {SCOPES.map((scope) => (
          <div key={scope}>
            <dt className={styles['permission']}>{scope}</dt>
            <dd>{t(`accounts.scope.${scope === 'read:org' ? 'org' : scope}`)}</dd>
          </div>
        ))}
      </dl>
      <p>{t('accounts.classicWarning')}</p>
      <DisclosureButton open={open} onClick={() => setOpen(!open)}>
        {t('accounts.readOnly.title')}
      </DisclosureButton>
      {open && (
        <>
          <p>{t('accounts.readOnly.about')}</p>
          <ul className={styles['permissions']}>
            {PERMISSIONS.map((permission) => (
              <li key={permission} className={styles['permission']}>
                {permission}
              </li>
            ))}
          </ul>
          <OpenLink
            url={READ_ONLY_TOKEN_URL}
            label={t('accounts.readOnly.create')}
            subject={t('accounts.token')}
          />
        </>
      )}
    </>
  );
}
