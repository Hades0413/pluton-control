/** Las decisiones sobre un archivo en conflicto y el texto que sale de ellas. */
import type { ConflictPiece } from '../../../bindings/ConflictPiece';

export type Choice = 'current' | 'incoming' | 'both' | 'bothReversed' | 'manual';

export const CHOICES: readonly Choice[] = ['current', 'incoming', 'both', 'bothReversed', 'manual'];

export type Conflict = Extract<ConflictPiece, { kind: 'conflict' }>;

export interface Decision {
  choice: Choice | null;
  /** Lo escrito a mano; se conserva aunque luego se elija otra cosa. */
  text: string | null;
}

export const UNDECIDED: Decision = { choice: null, text: null };

export const conflicts = (pieces: readonly ConflictPiece[]): Conflict[] =>
  pieces.filter((piece) => piece.kind === 'conflict');

const join = (first: string, second: string) =>
  first === '' || first.endsWith('\n') ? first + second : `${first}\n${second}`;

/** El cuadro de texto solo sabe de `\n`: se devuelve con el fin de línea que tenía el archivo. */
function written(text: string, { current, incoming }: Conflict): string {
  const ended =
    text !== '' && !text.endsWith('\n') && (current.endsWith('\n') || incoming.endsWith('\n'))
      ? `${text}\n`
      : text;
  return current.includes('\r\n') || incoming.includes('\r\n')
    ? ended.replace(/\r?\n/g, '\r\n')
    : ended;
}

export function chosen(piece: Conflict, { choice, text }: Decision): string | null {
  switch (choice) {
    case 'current':
      return piece.current;
    case 'incoming':
      return piece.incoming;
    case 'both':
      return join(piece.current, piece.incoming);
    case 'bothReversed':
      return join(piece.incoming, piece.current);
    case 'manual':
      return written(text ?? '', piece);
    case null:
      return null;
  }
}

/** El archivo entero; `null` mientras quede algún trozo sin decidir. */
export function assemble(
  pieces: readonly ConflictPiece[],
  decisions: readonly Decision[],
): string | null {
  let at = 0;
  let text = '';
  for (const piece of pieces) {
    const part = piece.kind === 'same' ? piece.text : chosen(piece, decisions[at++] ?? UNDECIDED);
    if (part === null) {
      return null;
    }
    text += part;
  }
  return text;
}

export interface Saved {
  version: string;
  /** Con qué dos textos se tomó cada decisión, para reconocer el trozo si el archivo cambia. */
  entries: readonly (Decision & { sig: string })[];
}

const signature = ({ current, incoming }: Conflict) => JSON.stringify([current, incoming]);

export const save = (
  version: string,
  found: readonly Conflict[],
  decisions: readonly Decision[],
): Saved => ({
  version,
  entries: found.map((piece, at) => ({
    ...(decisions[at] ?? UNDECIDED),
    sig: signature(piece),
  })),
});

/** Con otra versión del archivo, cada decisión sigue a su trozo; lo escrito a mano que se queda sin él se devuelve. */
export function restore(
  saved: Saved | null,
  version: string,
  found: readonly Conflict[],
): { decisions: Decision[]; changed: boolean; orphans: string[] } {
  if (!saved) {
    return { decisions: found.map(() => UNDECIDED), changed: false, orphans: [] };
  }
  const left = [...saved.entries];
  const decisions = found.map((piece) => {
    const at = left.findIndex(({ sig }) => sig === signature(piece));
    const [entry] = at < 0 ? [] : left.splice(at, 1);
    return entry ? { choice: entry.choice, text: entry.text } : UNDECIDED;
  });
  return {
    decisions,
    changed: saved.version !== version,
    orphans: saved.version === version ? [] : left.flatMap(({ text }) => (text ? [text] : [])),
  };
}

const LINES = 400;
const CHARS = 20_000;

/** Lo que se pinta de un texto: un archivo enorme no puede colgar la ventana. */
export function clip(text: string, lines = LINES): { text: string; more: boolean } {
  let end = 0;
  for (let line = 0; line < lines && end < text.length; line++) {
    const next = text.indexOf('\n', end);
    end = next < 0 ? text.length : next + 1;
  }
  end = Math.min(end, CHARS);
  return { text: text.slice(0, end), more: end < text.length };
}

export function countLines(text: string): number {
  let count = 0;
  for (let at = text.indexOf('\n'); at >= 0; at = text.indexOf('\n', at + 1)) {
    count++;
  }
  return text === '' || text.endsWith('\n') ? count : count + 1;
}

/** Las primeras y las últimas líneas de un tramo igual, para situarse sin pintarlo entero. */
export function edges(text: string, keep = 3): { head: string; tail: string; hidden: number } {
  const total = countLines(text);
  if (total <= keep * 2 + 1) {
    return { head: text, tail: '', hidden: 0 };
  }
  let from = 0;
  for (let line = 0; line < keep; line++) {
    from = text.indexOf('\n', from) + 1;
  }
  let to = text.endsWith('\n') ? text.length - 1 : text.length;
  for (let line = 0; line < keep; line++) {
    to = text.lastIndexOf('\n', to - 1);
  }
  return {
    head: clip(text.slice(0, from)).text,
    tail: clip(text.slice(to + 1)).text,
    hidden: total - keep * 2,
  };
}
