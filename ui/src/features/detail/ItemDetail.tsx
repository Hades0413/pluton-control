import { lazy, Suspense, useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { InboxItem } from '../../bindings/InboxItem';
import type { Priority } from '../../bindings/Priority';
import { Loading } from '../../components/States';
import { itemPlace, useItemText } from '../today/sections';
import { isAppKey } from './appKey';
import type { ItemBody } from './ItemBody';

// Va en su propio trozo, que se pide nada más cargar «Hoy»: así el primer detalle no espera. `lazy` por sí solo
// enseñaría la espera al menos 300 ms aunque el trozo ya estuviera.
let body: typeof ItemBody | null = null;
const load = async () => (body ??= (await import('./ItemBody')).ItemBody);
void load();
const LazyBody = lazy(async () => ({ default: await load() }));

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
  // Fijo mientras el panel esté montado: cambiar de uno a otro volvería a montar el contenido.
  const [Ready] = useState(() => body);
  // La clave evita que un elemento herede el estado del anterior (registros abiertos, fallos).
  const key = `${item.kind} ${item.key}`;
  return Ready ? (
    <Ready key={key} item={item} />
  ) : (
    <Suspense fallback={<Loading />}>
      <LazyBody key={key} item={item} />
    </Suspense>
  );
}
