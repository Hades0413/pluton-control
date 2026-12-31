import { ready } from '../../app/ready';
import { useUpdate } from '../../app/queries';

// Solo hace falta cuando hay algo nuevo: no va en la carga inicial.
const Banner = ready(async () => (await import('./Banner')).Banner);

export function UpdateBanner() {
  return useUpdate().data?.result.state === 'available' ? <Banner /> : null;
}
