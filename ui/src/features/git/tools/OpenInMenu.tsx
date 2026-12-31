/** La lista de «Abrir en…», en un punto de la pantalla. */
import { useQuery } from '@tanstack/react-query';
import { useTranslation } from 'react-i18next';
import { useTransport } from '../../../transport/transport';
import { FloatingMenu, type MenuItem } from '../Menu';
import { appsQuery, useOpenIn } from './openIn';

export function OpenInMenu({
  id,
  path,
  folder = false,
  x,
  y,
  onError,
  onClose,
}: {
  id: string;
  /** El archivo que abrir en el editor. */
  path: string | null;
  /** Ofrece también abrir la carpeta. */
  folder?: boolean;
  x: number;
  y: number;
  onError: () => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const transport = useTransport();
  const { sorted, open } = useOpenIn();
  const query = useQuery(appsQuery(transport));
  if (query.isPending) {
    return null;
  }
  const apps: MenuItem[] = sorted(query.data ?? []).map((app) => ({
    label: t(`git.openIn.${app.kind}`, { name: app.name }),
    run: () => void open(id, app, path).catch(onError),
  }));
  const items: MenuItem[] = [
    ...apps,
    ...(folder
      ? [
          {
            label: t('git.bar.folder'),
            run: () => void transport.openLocalFolder(id).catch(onError),
          },
        ]
      : []),
  ];
  return (
    <FloatingMenu
      label={t('git.openIn.button')}
      note={apps.length === 0 ? t('git.openIn.nothing') : undefined}
      items={items}
      x={x}
      y={y}
      onClose={onClose}
    />
  );
}
