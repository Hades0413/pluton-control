/**
 * El destino del asistente tal como lo calcula el núcleo (`pluton_domain::ai::endpoint`): esquema, servidor y puerto.
 * La clave guardada solo vale para él.
 */
import type { AiProvider } from '../bindings/AiProvider';

const ANTHROPIC = 'https://api.anthropic.com';

const LOOPBACK = /^(localhost|\[::1\]|127(\.\d{1,3}){3})$/;

export interface Destination {
  origin: string;
  host: string;
  /** En este equipo. */
  local: boolean;
}

/** `null` si la dirección no se admite: HTTPS, o HTTP solo hacia este equipo, y nunca GitHub. */
export function parseDestination(base: string): Destination | null {
  const trimmed = base.replace(/\/+$/, '');
  if (trimmed.length > 300 || !/^[!-~]*$/.test(trimmed) || /[@\\?#%]/.test(trimmed)) {
    return null;
  }
  const found = /^(https?):\/\/(\[[\da-fA-F:.]+\]|[A-Za-z\d.-]+)(?::(\d{1,5}))?(\/.*)?$/.exec(
    trimmed,
  );
  if (!found) {
    return null;
  }
  const [, scheme = '', name = '', port] = found;
  const host = name.toLowerCase().replace(/\.+$/, '');
  const local = LOOPBACK.test(host);
  if (
    (port !== undefined && Number(port) > 65_535) ||
    (scheme === 'http' && !local) ||
    host === 'github.com' ||
    host.endsWith('.github.com')
  ) {
    return null;
  }
  return { origin: `${scheme}://${host}${port === undefined ? '' : `:${port}`}`, host, local };
}

export function destinationOrigin(provider: AiProvider, baseUrl: string): string | null {
  return parseDestination(provider === 'anthropic' ? ANTHROPIC : baseUrl)?.origin ?? null;
}
