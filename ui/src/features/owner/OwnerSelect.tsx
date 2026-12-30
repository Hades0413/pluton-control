import { useId } from 'react';
import { useTranslation } from 'react-i18next';
import { href } from '../../app/router';
import { Button } from '../../components/Button';
import { Glyph } from '../../components/Icon';
import { Empty } from '../../components/States';
import { useOwner } from './scope';
import styles from './Owner.module.css';

/** En la cabecera. Con un solo propietario no hay nada que elegir. */
export function OwnerSelect() {
  const { t } = useTranslation();
  const id = useId();
  const { owners, selected, select } = useOwner();
  if (owners.length < 2) {
    return null;
  }
  return (
    <div className={styles['field']} data-active={selected === '' ? undefined : ''}>
      <label htmlFor={id}>{t('owner.label')}</label>
      <span className={styles['box']}>
        <select
          id={id}
          className={styles['select']}
          value={selected}
          onChange={(event) => select(event.target.value)}
        >
          <option value="">{t('owner.all')}</option>
          {owners.map((owner) => (
            <option key={owner} value={owner}>
              {owner}
            </option>
          ))}
        </select>
        <Glyph name="chevron" />
      </span>
    </div>
  );
}

/** Sobre el contenido: mientras algo no se vea, se dice, para que lo que falta no parezca «todo bien». */
export function OwnerNotice() {
  const { t } = useTranslation();
  const { selected, hidden, select } = useOwner();
  if (selected === '' && hidden === 0) {
    return null;
  }
  return (
    <div className={styles['notice']}>
      {selected !== '' && (
        <>
          <p>{t('owner.only', { owner: selected })}</p>
          <Button onClick={() => select('')}>{t('owner.showAll')}</Button>
        </>
      )}
      {hidden > 0 && (
        <>
          <p>{t('owner.hidden', { count: hidden })}</p>
          <a href={href('settings')}>{t('accounts.goToSettings')}</a>
        </>
      )}
    </div>
  );
}

/** Con todo oculto no hay nada que leer: se dice eso, no «no hay cuentas» ni «todo bien». */
export function AllHidden() {
  const { t } = useTranslation();
  return (
    <Empty action={<a href={href('settings')}>{t('accounts.goToSettings')}</a>}>
      {t('owner.allHidden')}
    </Empty>
  );
}
