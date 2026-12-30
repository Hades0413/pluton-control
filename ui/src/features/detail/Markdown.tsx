/**
 * Texto de terceros con formato. El HTML que sale de `marked` se lee en `./html` y se vuelve a construir con elementos
 * de React a partir de una lista blanca: nunca se inyecta HTML en la página.
 */
import { Marked } from 'marked';
import { createElement, useMemo, useState, type ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import { useTransport } from '../../transport/transport';
import { attribute, parseHtml, textOf, tooCostly, type Tag } from './html';
import styles from './Markdown.module.css';

/** Se descartan con todo lo que llevan dentro. */
const DROPPED = new Set(
  'script style iframe object embed form input svg math template noscript link meta base title'.split(
    ' ',
  ),
);
/** Pasan tal cual, sin ningún atributo salvo los que se tratan aparte. */
const KEPT = new Set(
  'p ul ol li code pre br hr em i strong b del s blockquote details summary table thead tbody tfoot tr th td sup sub kbd'.split(
    ' ',
  ),
);
/** Aquí el espacio suelto entre etiquetas no es texto. */
const NO_TEXT = new Set('table thead tbody tfoot tr ul ol'.split(' '));
const ALIGNS = new Set(['left', 'center', 'right']);

/** A dónde lleva un enlace. La aplicación solo abre `https://github.com/…`. */
export function readLink(href: string): { open: string | null; host: string } {
  let url: URL;
  try {
    url = new URL(href);
  } catch {
    // Relativo o mal escrito: no lleva a ningún sitio conocido.
    return { open: null, host: '' };
  }
  if (url.protocol !== 'https:' && url.protocol !== 'http:') {
    return { open: null, host: '' };
  }
  if (url.hostname === 'redirect.github.com') {
    url.hostname = 'github.com';
  }
  const ours =
    url.protocol === 'https:' &&
    url.hostname === 'github.com' &&
    url.port === '' &&
    url.username === '' &&
    url.password === '';
  return { open: ours ? url.href : null, host: url.hostname };
}

function GitHubLink({ url, children }: { url: string; children: ReactNode }) {
  const { t } = useTranslation();
  const transport = useTransport();
  const [failed, setFailed] = useState(false);
  return (
    <>
      <button
        type="button"
        className={styles['link']}
        title={url}
        onClick={() => {
          setFailed(false);
          transport.openLink(url).catch(() => setFailed(true));
        }}
      >
        {children}
      </button>
      {failed && (
        <span className={styles['failed']} role="alert">
          {' '}
          {t('detail.md.linkFailed')}
        </span>
      )}
    </>
  );
}

function Task({ done }: { done: boolean }) {
  const { t } = useTranslation();
  return (
    <span className={styles['task']}>
      <svg viewBox="0 0 16 16" aria-hidden="true" focusable="false">
        <path d={done ? 'M2.5 2.5h11v11h-11zM5 8l2 2 4-4' : 'M2.5 2.5h11v11h-11z'} />
      </svg>
      <span className="visually-hidden">{t(done ? 'detail.md.done' : 'detail.md.pending')}</span>
    </span>
  );
}

interface Walk {
  /** Nivel de cada título abierto, para rebajarlos sin saltos. */
  headings: number[];
  codeLabel: string;
  tableLabel: string;
}

/** Dentro de un enlace o de un resumen no puede haber otro control. */
function walk(parent: Tag, state: Walk, inControl: boolean): ReactNode[] {
  const out: ReactNode[] = [];
  let key = 0;
  for (const node of parent.children) {
    if (typeof node === 'string') {
      if (!(NO_TEXT.has(parent.name) && node.trim() === '')) {
        out.push(node);
      }
      continue;
    }
    const built = build(node, state, inControl, parent.name, (key += 1));
    if (built !== null) {
      // En una lista solo caben elementos de lista.
      const loose = (parent.name === 'ul' || parent.name === 'ol') && node.name !== 'li';
      out.push(loose ? <li key={key}>{built}</li> : built);
    }
  }
  return out;
}

function build(
  element: Tag,
  state: Walk,
  inControl: boolean,
  parent: string,
  key: number,
): ReactNode {
  const tag = element.name;
  if (tag === 'input' && attribute(element, 'type') === 'checkbox') {
    return <Task key={key} done={attribute(element, 'checked') !== null} />;
  }
  if (DROPPED.has(tag)) {
    return null;
  }
  if (tag === 'img') {
    // Nunca se carga: solo se enseña su texto alternativo.
    const alt = attribute(element, 'alt')?.trim();
    return alt ? (
      <span key={key} className={styles['alt']}>
        {alt}
      </span>
    ) : null;
  }
  const control = inControl || tag === 'a' || tag === 'summary';
  const children = walk(element, state, control);
  if (tag === 'a') {
    const { open, host } = readLink(attribute(element, 'href') ?? '');
    if (children.length === 0) {
      return null;
    }
    if (open && !inControl) {
      return (
        <GitHubLink key={key} url={open}>
          {children}
        </GitHubLink>
      );
    }
    return (
      <span key={key}>
        {children}
        {!open && host && !textOf(element).includes(host) && (
          <span className={styles['host']}> ({host})</span>
        )}
      </span>
    );
  }
  const heading = /^h([1-6])$/.exec(tag);
  if (heading) {
    const level = Number(heading[1]);
    const stack = state.headings;
    while (stack.length > 0 && stack.at(-1)! >= level) {
      stack.pop();
    }
    stack.push(level);
    return createElement(`h${Math.min(6, 3 + stack.length)}`, { key }, ...children);
  }
  const whole = <span key={key}>{children}</span>;
  if (!KEPT.has(tag)) {
    return children.length > 0 ? whole : null;
  }
  // Sueltos fuera de su contenedor, se pintan como texto normal.
  if (
    (tag === 'li' && parent !== 'ul' && parent !== 'ol') ||
    (tag === 'summary' && parent !== 'details')
  ) {
    return <div key={key}>{children}</div>;
  }
  if (tag === 'br' || tag === 'hr') {
    return createElement(tag, { key });
  }
  const props: Record<string, unknown> = { key };
  if (tag === 'details') {
    props['open'] = attribute(element, 'open') !== null;
  }
  if (tag === 'ol') {
    const start = Number(attribute(element, 'start') ?? 1);
    if (Number.isInteger(start) && start > 1) {
      props['start'] = start;
    }
  }
  if (tag === 'th' || tag === 'td') {
    const align = attribute(element, 'align') ?? '';
    if (ALIGNS.has(align)) {
      props['data-align'] = align;
    }
    const span = Number(attribute(element, 'colspan') ?? 1);
    if (Number.isInteger(span) && span > 1 && span <= 20) {
      props['colSpan'] = span;
    }
  }
  if (tag === 'pre') {
    // Con el teclado se desplaza igual que con el ratón.
    Object.assign(props, { tabIndex: 0, role: 'group', 'aria-label': state.codeLabel });
  }
  const built = createElement(tag, props, ...children);
  return tag === 'table' ? (
    <div
      key={key}
      className={styles['table']}
      tabIndex={0}
      role="group"
      aria-label={state.tableLabel}
    >
      {built}
    </div>
  ) : (
    built
  );
}

/** `null` si no se ha podido o costaría demasiado: se enseña el texto tal cual. */
function convert(text: string, breaks: boolean, codeLabel: string, tableLabel: string) {
  if (tooCostly(text)) {
    return null;
  }
  try {
    const html = new Marked({ gfm: true, breaks }).parse(text, { async: false });
    const { root, cut } = parseHtml(html);
    return { content: walk(root, { headings: [], codeLabel, tableLabel }, false), cut };
  } catch {
    return null;
  }
}

export default function Markdown({ text, breaks }: { text: string; breaks: boolean }) {
  const { t } = useTranslation();
  const code = t('detail.md.code');
  const table = t('detail.md.table');
  const result = useMemo(() => convert(text, breaks, code, table), [text, breaks, code, table]);
  if (!result) {
    return <p className={styles['plain']}>{text}</p>;
  }
  return (
    <div className={styles['markdown']}>
      {result.content}
      {result.cut && <p className={styles['cut']}>{t('detail.md.cut')}</p>}
    </div>
  );
}
