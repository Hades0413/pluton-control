/** Hueco de «Explícame esto» en un detalle: con el asistente apagado no hay nada ni se carga nada. */
import { ready } from '../../app/ready';
import { useAssistant } from '../../app/queries';
import type { AskProps } from './AskAbout';

const AskAbout = ready(async () => (await import('./AskAbout')).AskAbout);

export function AskSlot(props: AskProps) {
  const assistant = useAssistant().data;
  return assistant?.enabled ? <AskAbout {...props} assistant={assistant} /> : null;
}
