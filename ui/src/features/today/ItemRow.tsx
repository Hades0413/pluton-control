import type { InboxItem } from '../../bindings/InboxItem';
import { Row } from '../../components/Row';
import { RepoName } from '../../components/RepoName';
import { RowButton } from '../../components/RowButton';
import type { Selection } from '../detail/selection';
import { ItemDate } from './ItemDate';
import { SecretPlace } from './SecretPlace';
import { itemKey, useItemText } from './sections';
import styles from './Today.module.css';

/** `repo` solo si la fila no va ya bajo el nombre de su repositorio. */
export function ItemRow({
  item,
  repo,
  selection,
}: {
  item: InboxItem;
  repo?: { owner: string; name: string } | string;
  selection: Selection;
}) {
  const text = useItemText(item);
  const key = itemKey(item);
  return (
    <Row
      clickable
      selected={selection.selected === key}
      aside={
        <span className={styles['when']}>
          <ItemDate item={item} />
        </span>
      }
    >
      <RowButton
        rowKey={key}
        selected={selection.selected === key}
        onOpen={() => selection.open(key)}
      >
        <span className={styles['item']} data-repo={repo ? '' : undefined}>
          {repo && (
            <span className={styles['repo']}>
              {typeof repo === 'string' ? repo : <RepoName {...repo} />}
            </span>
          )}
          <span>{text}</span>
          {item.kind === 'leakedSecret' && <SecretPlace item={item} />}
        </span>
      </RowButton>
    </Row>
  );
}
