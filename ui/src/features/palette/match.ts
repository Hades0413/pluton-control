/** Buscar sin tildes ni mayúsculas: cada palabra escrita tiene que estar. */
import { fold } from '../../format/text';

/** `null` si no coincide; si no, cuanto menor, mejor. */
export function score(text: string, query: string): number | null {
  const found = fold(text);
  const words = fold(query).split(/\s+/).filter(Boolean);
  if (!words.every((word) => found.includes(word))) {
    return null;
  }
  const [first] = words;
  if (first === undefined || found.startsWith(first)) {
    return 0;
  }
  return found.split(/[\s/:_-]+/).some((part) => part.startsWith(first)) ? 1 : 2;
}
