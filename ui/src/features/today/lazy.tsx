/** Lo de posponer va en su propio trozo: la primera pintura de «Hoy» no lo necesita. */
import { lazy, Suspense, type ComponentProps } from 'react';
import type { PostponeChoices, PostponeGroup } from './Postpone';
import type { PostponedList } from './Postponed';

const Choices = lazy(async () => ({ default: (await import('./Postpone')).PostponeChoices }));
const Group = lazy(async () => ({ default: (await import('./Postpone')).PostponeGroup }));
const Entries = lazy(async () => ({ default: (await import('./Postponed')).PostponedList }));
const Last = lazy(async () => ({ default: (await import('./Postponed')).Undo }));

export const LazyChoices = (props: ComponentProps<typeof PostponeChoices>) => (
  <Suspense>
    <Choices {...props} />
  </Suspense>
);
export const LazyGroup = (props: ComponentProps<typeof PostponeGroup>) => (
  <Suspense>
    <Group {...props} />
  </Suspense>
);
export const LazyPostponed = (props: ComponentProps<typeof PostponedList>) => (
  <Suspense>
    <Entries {...props} />
  </Suspense>
);
export const LazyUndo = () => (
  <Suspense>
    <Last />
  </Suspense>
);
