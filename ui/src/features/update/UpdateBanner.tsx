import { lazy, Suspense } from 'react';
import { useUpdate } from '../../app/queries';

// Solo hace falta cuando hay algo nuevo: no va en la carga inicial.
const Banner = lazy(async () => ({ default: (await import('./Banner')).Banner }));

export function UpdateBanner() {
  return useUpdate().data?.result.state === 'available' ? (
    <Suspense>
      <Banner />
    </Suspense>
  ) : null;
}
