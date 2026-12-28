import { useId } from 'react';
import { useTranslation } from 'react-i18next';
import { Button } from '../../components/Button';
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
    </div>
  );
}

/** Sobre el contenido: mientras algo se filtre, se dice, para que lo que falta no parezca «todo bien». */
export function OwnerNotice() {
  const { t } = useTranslation();
  const { selected, hidden, select } = useOwner();
  if (selected === '' && hidden.length === 0) {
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
      {hidden.length > 0 && <p>{t('owner.hidden', { list: hidden.join(', ') })}</p>}
    </div>
  );
}
