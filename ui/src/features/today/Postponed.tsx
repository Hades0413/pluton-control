/** Lo que se ha apartado, siempre a mano: deshacer lo último y recuperar cualquiera. */
import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useSessionState } from '../../app/session';
import type { PostponedItem } from '../../bindings/PostponedItem';
import { Age } from '../../components/Age';
import { Button } from '../../components/Button';
import { DisclosureButton } from '../../components/Disclosure';
import { List } from '../../components/List';
import { Row } from '../../components/Row';
import { ErrorState } from '../../components/States';
import { errorCode, useTransport, type TransportErrorCode } from '../../transport/transport';
import styles from './Postpone.module.css';
import { UNDO_KEY } from './Postpone';
import { SecretPlace } from './SecretPlace';
import { itemKey, itemPlace, useItemText } from './sections';

const NOTHING: string[] = [];

function useRestore() {
  const transport = useTransport();
  const [failure, setFailure] = useState<TransportErrorCode | null>(null);
  const restore = (keys: string[], done?: () => void) => {
    setFailure(null);
    transport.restore(keys).then(done, (error: unknown) => setFailure(errorCode(error)));
  };
  return { restore, failure };
}

export function Undo() {
  const { t } = useTranslation();
  const [keys, setKeys] = useSessionState(UNDO_KEY, NOTHING);
  const { restore, failure } = useRestore();
  if (keys.length === 0) {
    return null;
  }
  return (
    <div className={styles['undo']}>
      <p role="status">{t('postpone.done', { count: keys.length })}</p>
      <Button onClick={() => restore(keys, () => setKeys(NOTHING))}>{t('postpone.undo')}</Button>
      {failure && <ErrorState code={failure} />}
    </div>
  );
}

function Entry({ entry, onRestore }: { entry: PostponedItem; onRestore: () => void }) {
  const { t } = useTranslation();
  const { item, until } = entry;
  const text = useItemText(item);
  const where = itemPlace(item);
  return (
    <Row
      aside={
        <>
          <span className={styles['note']}>
            {until === null ? (
              t('postpone.hidden')
            ) : (
              <>
                {t('postpone.returns')} <Age at={until} />
              </>
            )}
          </span>
          <Button
            aria-label={t('postpone.recoverOf', { name: `${where} ${text}` })}
            onClick={onRestore}
          >
            {t('postpone.recover')}
          </Button>
        </>
      }
    >
      <span className={styles['title']}>{where}</span>
      <span>{text}</span>
      {item.kind === 'leakedSecret' && <SecretPlace item={item} />}
    </Row>
  );
}

export function PostponedList({ entries }: { entries: PostponedItem[] }) {
  const { t } = useTranslation();
  const [open, setOpen] = useSessionState('today.postponed', false);
  const { restore, failure } = useRestore();
  if (entries.length === 0) {
    return null;
  }
  return (
    <section className={styles['postponed']} aria-label={t('postpone.listLabel')}>
      <DisclosureButton open={open} onClick={() => setOpen(!open)}>
        {t('postpone.list', { count: entries.length })}
      </DisclosureButton>
      {open && (
        <>
          <div>
            <Button onClick={() => restore(entries.map(({ item }) => itemKey(item)))}>
              {t('postpone.recoverAll')}
            </Button>
          </div>
          <List
            id="today.postponed"
            label={t('postpone.listLabel')}
            items={entries}
            itemKey={({ item }) => itemKey(item)}
          >
            {(entry) => <Entry entry={entry} onRestore={() => restore([itemKey(entry.item)])} />}
          </List>
        </>
      )}
      {failure && <ErrorState code={failure} />}
    </section>
  );
}
