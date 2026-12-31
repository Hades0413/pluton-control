/** Lo que se ve en el arranque sin ser imprescindible para él: va aparte, y se espera a la vez que los textos. */
import { LazyGroup, LazyUndo } from '../features/today/lazy';
import { ready } from './ready';

export const DataNotice = ready(async () => (await import('./DataNotice')).DataNotice);
export const Filters = ready(async () => (await import('../features/today/SearchBar')).Filters);

/** Nunca falla: lo que no llegue se vuelve a pedir al pintarlo. */
export const firstPieces = () =>
  Promise.all([DataNotice, Filters, LazyGroup, LazyUndo].map((piece) => piece.preload()));
