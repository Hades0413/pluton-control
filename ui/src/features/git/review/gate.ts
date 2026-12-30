/** Lo poco de la revisión que hace falta antes de abrirla: va con la pantalla; el resto, en su trozo. */
import type { GitVulnerability } from '../../../bindings/GitVulnerability';

/** Con el commit en la clave: tras otro commit, lo comprobado ya no vale. */
export const dependenciesKey = (id: string, head: string | null) =>
  ['git', 'dependencies', id, head] as const;

/** Lo que para una subida: paquetes dañinos y fallos altos o críticos. */
export const stopsPush = ({ severity, malware }: GitVulnerability) =>
  malware || severity === 'high' || severity === 'critical';
