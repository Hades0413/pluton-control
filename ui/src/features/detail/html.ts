/**
 * Lee el HTML de un texto de terceros a un árbol propio, en tiempo proporcional a su tamaño. No es un navegador: el
 * resultado solo sirve para crear elementos de React, así que leerlo distinto no abre ningún hueco. `DOMParser` no
 * vale: con etiquetas de formato sin cerrar, unos pocos KB escritos a propósito le hacen crear millones de nodos.
 */

export interface Tag {
  name: string;
  /** Los atributos sin interpretar: solo se lee el que hace falta. */
  attributes: string;
  children: (Tag | string)[];
}

const MAX_DEPTH = 40;
const MAX_NODES = 4000;
const MAX_HTML = 400_000;
/** Marcas de énfasis de un mismo párrafo: `marked` las compara todas con todas. */
const MAX_EMPHASIS_PAIRS = 2_000_000;
/** `marked` rellena cada fila de una tabla hasta el ancho de su cabecera. */
const MAX_CELLS = 8_000;

const VOID = new Set(
  'br hr img input link meta base embed area col param source track wbr'.split(' '),
);
/** Lo que cierra a un párrafo abierto. */
const BLOCKS = new Set(
  'p ul ol h1 h2 h3 h4 h5 h6 blockquote details table pre hr div section'.split(' '),
);

/** Lo que cada etiqueta cierra al abrirse si quedó sin cerrar, y dónde se deja de buscar. */
function closedBy(name: string): { targets: string[]; stops: string[] } | null {
  if (name === 'li') {
    return { targets: ['li'], stops: ['ul', 'ol'] };
  }
  if (name === 'td' || name === 'th') {
    return { targets: ['td', 'th'], stops: ['tr', 'table'] };
  }
  if (name === 'tr') {
    return { targets: ['tr'], stops: ['table'] };
  }
  return BLOCKS.has(name)
    ? { targets: ['p'], stops: ['li', 'td', 'th', 'blockquote', 'details', 'summary', 'div'] }
    : null;
}

/** Un texto normal no se acerca; uno escrito para colgar la ventana, sí. */
export function tooCostly(text: string): boolean {
  let pairs = 0;
  let cells = 0;
  for (const block of text.split(/\n[ \t\r]*\n/)) {
    const marks = block.match(/[*_~]+/g)?.length ?? 0;
    pairs += marks * marks;
    const lines = block.split('\n');
    const widest = lines.reduce((most, line) => Math.max(most, line.split('|').length - 1), 0);
    cells += widest * lines.length;
  }
  return pairs > MAX_EMPHASIS_PAIRS || cells > MAX_CELLS;
}

/** `&amp;` y compañía: un documento inerte y sin ninguna etiqueta dentro. */
function decode(text: string): string {
  if (!text.includes('&')) {
    return text;
  }
  const safe = `<!doctype html><body>.${text.replaceAll('<', '&lt;')}`;
  return new DOMParser().parseFromString(safe, 'text/html').body.textContent.slice(1);
}

/** El valor de un atributo; `''` si está sin valor y `null` si no está. */
export function attribute({ attributes }: Tag, name: string): string | null {
  for (const [, key, double, single, bare] of attributes.matchAll(
    /([^\s=/"']+)(?:\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"']+)))?/g,
  )) {
    if (key?.toLowerCase() === name) {
      return decode(double ?? single ?? bare ?? '');
    }
  }
  return null;
}

export const textOf = (tag: Tag): string =>
  tag.children.map((child) => (typeof child === 'string' ? child : textOf(child))).join('');

/** `cut`: no cabía entero y falta el final. */
export function parseHtml(html: string): { root: Tag; cut: boolean } {
  const root: Tag = { name: '', attributes: '', children: [] };
  const open = [root];
  const source = html.slice(0, MAX_HTML);
  let nodes = 0;
  let at = 0;
  const text = (until: number) => {
    if (until > at) {
      nodes += 1;
      open.at(-1)?.children.push(decode(source.slice(at, until)));
    }
  };
  // Un `<` corta los atributos: así ninguna búsqueda vuelve a recorrer lo mismo.
  const tags = /<!--[^]*?(?:-->|$)|<(\/?)([a-z][a-z0-9]*)((?:[^"'<>]|"[^"<>]*"|'[^'<>]*')*)>/gi;
  for (const found of source.matchAll(tags)) {
    text(found.index);
    at = found.index + found[0].length;
    const name = found[2]?.toLowerCase();
    if (name === undefined) {
      continue;
    }
    if (found[1]) {
      const index = open.findLastIndex((tag) => tag.name === name);
      if (index > 0) {
        open.length = index;
      }
      continue;
    }
    const closes = closedBy(name);
    if (closes) {
      const index = open.findLastIndex(
        (tag) => closes.targets.includes(tag.name) || closes.stops.includes(tag.name),
      );
      if (closes.targets.includes(open[index]?.name ?? '')) {
        open.length = index;
      }
    }
    nodes += 1;
    if (nodes > MAX_NODES || open.length > MAX_DEPTH) {
      return { root, cut: true };
    }
    const tag: Tag = { name, attributes: found[3] ?? '', children: [] };
    open.at(-1)?.children.push(tag);
    if (!VOID.has(name)) {
      open.push(tag);
    }
  }
  text(source.length);
  return { root, cut: html.length > MAX_HTML };
}
