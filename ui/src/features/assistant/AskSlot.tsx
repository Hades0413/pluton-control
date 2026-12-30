/** Hueco de «Explícame esto» en un detalle: con el asistente apagado no hay nada ni se carga nada. */
import { lazy, Suspense } from 'react';
import { useAssistant } from '../../app/queries';
import type { AskProps } from './AskAbout';

const AskAbout = lazy(async () => ({ default: (await import('./AskAbout')).AskAbout }));

export function AskSlot(props: AskProps) {
  const assistant = useAssistant().data;
  return assistant?.enabled ? (
    <Suspense fallback={null}>
      <AskAbout {...props} assistant={assistant} />
    </Suspense>
  ) : null;
}
