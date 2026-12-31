import { ready } from '../../app/ready';
import { useTranslation } from 'react-i18next';
import type { InboxItem } from '../../bindings/InboxItem';
import type { Priority } from '../../bindings/Priority';
import { itemPlace, useItemText } from '../today/sections';
import { isAppKey } from './appKey';

// Va en su propio trozo, que se pide nada más cargar «Hoy»: así el primer detalle no espera.
const Body = ready(async () => (await import('./ItemBody')).ItemBody);
void Body.preload();

/** Título y contexto de un elemento, para el marco del panel. */
export function useItemHeading(item: InboxItem, priority: Priority | null) {
  const { t } = useTranslation();
  const text = useItemText(item);
  const where = itemPlace(item);
  return {
    title: text,
    context: [
      where,
      priority && t(`priority.${priority}`, { count: 1 }),
      item.kind === 'leakedSecret' && `#${item.number}`,
    ]
      .filter(Boolean)
      .join(', '),
    // El de un secreto lleva nombre propio, para no confundirlo con el del archivo.
    // Lo apuntado en el calendario no tiene página en GitHub.
    link:
      item.kind === 'expiration'
        ? null
        : {
            url: item.url,
            subject: `${where} ${text}`,
            quiet: item.kind === 'greenPullRequest' || item.kind === 'brokenDefaultBranch',
            ...(item.kind === 'leakedSecret' ? { label: t('detail.secret.alert.open') } : {}),
          },
    why:
      item.kind === 'leakedSecret' && isAppKey(item.secretType, item.path)
        ? t('why.appKey')
        : priority
          ? t(`why.${priority}`)
          : undefined,
  };
}

export function ItemDetail({ item }: { item: InboxItem }) {
  // La clave evita que un elemento herede el estado del anterior (registros abiertos, fallos).
  return <Body key={`${item.kind} ${item.key}`} item={item} />;
}
