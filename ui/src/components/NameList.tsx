/** Muchos nombres sin llenar la pantalla: con buscador y por páginas, y plegados si son más de la cuenta. */
import { useDeferredValue, type ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import { useSessionState } from '../app/session';
import { fold } from '../format/text';
import { DisclosureButton } from './Disclosure';
import { List } from './List';
import styles from './NameList.module.css';
import { SearchField } from './SearchField';
import { Empty } from './States';

const FOLD_OVER = 12;

interface Props<T> {
  /** Con qué se recuerdan la búsqueda, la página y si está abierta. */
  id: string;
  label: string;
  items: readonly T[];
  itemKey: (item: T) => string;
  /** Por lo que se busca. */
  name: (item: T) => string;
  children: (item: T) => ReactNode;
}

export function SearchableNames<T>({ id, label, items, itemKey, name, children }: Props<T>) {
  const { t } = useTranslation();
  const [search, setSearch] = useSessionState(`names.${id}.search`, '');
  const wanted = fold(useDeferredValue(search).trim());
  const found = items.filter((item) => fold(name(item)).includes(wanted));
  return (
    <div className={styles['names']}>
      {items.length > FOLD_OVER && (
        <SearchField
          label={t('names.search', { list: label })}
          value={search}
          onChange={setSearch}
        />
      )}
      {found.length === 0 ? (
        <Empty>{t('names.noMatch')}</Empty>
      ) : (
        <div className={styles['columns']}>
          <List id={id} label={label} items={found} itemKey={itemKey} bare>
            {children}
          </List>
        </div>
      )}
    </div>
  );
}

export function FoldedNames<T>(props: Props<T>) {
  const { t } = useTranslation();
  const [open, setOpen] = useSessionState(`names.${props.id}.open`, false);
  if (props.items.length <= FOLD_OVER) {
    return <SearchableNames {...props} />;
  }
  return (
    <div className={styles['names']}>
      <DisclosureButton open={open} onClick={() => setOpen(!open)}>
        {t('names.all', { count: props.items.length })}
      </DisclosureButton>
      {open && <SearchableNames {...props} />}
    </div>
  );
}
