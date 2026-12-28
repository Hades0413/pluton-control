import type { InboxItem } from '../../bindings/InboxItem';
import { Age } from '../../components/Age';
import { Row } from '../../components/Row';
import { RowButton } from '../../components/RowButton';
import type { Selection } from '../detail/selection';
import { itemKey, useItemText } from './sections';
import styles from './Today.module.css';

/** `repo` solo si la fila no va ya bajo el nombre de su repositorio. */
export function ItemRow({
  item,
  repo,
  selection,
}: {
  item: InboxItem;
  repo?: string;
  selection: Selection;
}) {
  const text = useItemText(item);
  const key = itemKey(item);
  return (
    <Row
      clickable
      selected={selection.selected === key}
      aside={
        <>
          {'createdAt' in item && <Age at={item.createdAt} />}
          {item.kind === 'token' && item.issue.kind === 'expiring' && (
            <Age at={item.issue.expiresAt} />
          )}
        </>
      }
    >
      <RowButton
        rowKey={key}
        selected={selection.selected === key}
        onOpen={() => selection.open(key)}
      >
        {repo && <span className={styles['repo']}>{repo}</span>}
        <span>{text}</span>
      </RowButton>
    </Row>
  );
}
