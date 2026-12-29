import { useTranslation } from 'react-i18next';
import { useSession } from '../../app/session';
import type { InboxItem } from '../../bindings/InboxItem';
import type { Priority } from '../../bindings/Priority';
import { DetailHint, DetailPanel, GonePanel } from '../detail/DetailPanel';
import { ItemDetail, useItemHeading } from '../detail/ItemDetail';
import type { Selection } from '../detail/selection';
import { LazyChoices } from './lazy';

function ItemPanel({
  item,
  priority,
  selection,
}: {
  item: InboxItem;
  priority: Priority;
  selection: Selection;
}) {
  const { t } = useTranslation();
  const session = useSession();
  const { title, context, link } = useItemHeading(item, priority);
  return (
    <DetailPanel selection={selection} title={title} context={context} link={link}>
      <ItemDetail item={item} />
      <LazyChoices
        key={item.key}
        keys={[item.key]}
        secret={item.kind === 'leakedSecret'}
        label={t('postpone.title')}
        onDone={() => {
          // El elemento se va de la lista: el foco no puede quedarse en una fila que desaparece.
          session.set('detail.today', null);
          document.querySelector('h1')?.focus();
        }}
      />
    </DetailPanel>
  );
}

export function TodayDetail({
  found,
  selection,
}: {
  found: { item: InboxItem; priority: Priority } | undefined;
  selection: Selection;
}) {
  const { t } = useTranslation();
  if (selection.selected === null) {
    return selection.total > 0 ? <DetailHint>{t('detail.hint')}</DetailHint> : null;
  }
  return found ? (
    <ItemPanel {...found} selection={selection} />
  ) : (
    <GonePanel selection={selection} />
  );
}
