/** Pone algo en la línea del título de la pantalla, sin gastar otra fila. */
import { useSyncExternalStore, type ReactNode } from 'react';
import { createPortal } from 'react-dom';

const noChanges = () => () => undefined;

export function TitleAside({ children }: { children: ReactNode }) {
  const aside = useSyncExternalStore(noChanges, () => document.getElementById('title-aside'));
  return aside ? createPortal(children, aside) : children;
}
