/** Lo de posponer va en su propio trozo: se pide con lo demás del arranque, pero no lo retrasa. */
import { ready } from '../../app/ready';

export const LazyChoices = ready(async () => (await import('./Postpone')).PostponeChoices);
export const LazyGroup = ready(async () => (await import('./Postpone')).PostponeGroup);
export const LazyPostponed = ready(async () => (await import('./Postponed')).PostponedList);
export const LazyUndo = ready(async () => (await import('./Postponed')).Undo);
