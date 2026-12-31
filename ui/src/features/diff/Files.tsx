/**
 * El cuerpo del visor: barra de herramientas, árbol a la izquierda y todos los archivos seguidos a la derecha. Se monta
 * de nuevo con cada cambio, así que su estado (plegados, búsqueda, lo ya pintado) empieza de cero.
 */
import {
  useDeferredValue,
  useEffect,
  useEffectEvent,
  useRef,
  useState,
  type ReactNode,
  type Ref,
} from 'react';
import { flushSync } from 'react-dom';
import { useTranslation } from 'react-i18next';
import { useSessionState } from '../../app/session';
import { Button } from '../../components/Button';
import { Checkbox } from '../../components/Checkbox';
import { DisclosureButton } from '../../components/Disclosure';
import { SearchField } from '../../components/SearchField';
import styles from './ChangesViewer.module.css';
import { Counts } from './FileBits';
import { FileSection, PAGE } from './FileSection';
import { FileTree } from './FileTree';
import { scrollWithin } from './scroll';
import { byFile, findMatches, MOST_MATCHES } from './search';
import { buildTree, treeOrder } from './tree';
import type { ViewerChanges } from './viewer';

/** Lo que mide la columna de las diferencias (en rem) para que quepan dos. */
const SPLIT_FROM = 44;
/** Cuánto antes de llegar a la vista se pinta un archivo. */
const AHEAD = '800px 0px';

const added = (set: ReadonlySet<number>, ...values: number[]) =>
  values.every((value) => set.has(value)) ? set : new Set([...set, ...values]);

export function Files({
  changes,
  narrow,
  searchRef,
  images,
  extra,
  quiet = false,
}: {
  changes: ViewerChanges;
  narrow: boolean;
  /** Para que Ctrl+F lleve el foco a la búsqueda. */
  searchRef: Ref<HTMLInputElement>;
  images?: ViewerChanges['images'];
  /** Más opciones, junto a las de la vista. */
  extra?: ReactNode;
  /** Sin «no toca ningún archivo»: ya lo dice quien lo usa. */
  quiet?: boolean;
}) {
  const { t, i18n } = useTranslation();
  const { files } = changes;
  const lazy = typeof IntersectionObserver === 'function';
  const order = treeOrder(buildTree(files.map((file) => file.path)));

  const [tree, setTree] = useSessionState('viewer.tree', true);
  const [columns, setColumns] = useSessionState('viewer.split', true);
  const [wrap, setWrap] = useSessionState('viewer.wrap', true);
  const [picking, setPicking] = useState(false);
  const [near, setNear] = useState<ReadonlySet<number>>(() => new Set(order.slice(0, 2)));
  const [closed, setClosed] = useState<ReadonlySet<number>>(new Set());
  const [revealed, setRevealed] = useState<ReadonlySet<number>>(new Set());
  const [limits, setLimits] = useState<ReadonlyMap<number, number>>(new Map());
  const [current, setCurrent] = useState(order[0] ?? 0);
  const [query, setQuery] = useState('');
  const [at, setAt] = useState(0);

  const pane = useRef<HTMLDivElement>(null);
  const [wide, setWide] = useState(false);
  useEffect(() => {
    const element = pane.current;
    if (!element) {
      return;
    }
    const measure = () => {
      const rem = Number.parseFloat(getComputedStyle(document.documentElement).fontSize) || 16;
      setWide(element.clientWidth >= SPLIT_FROM * rem);
    };
    measure();
    if (typeof ResizeObserver !== 'function') {
      return;
    }
    const observer = new ResizeObserver(measure);
    observer.observe(element);
    return () => observer.disconnect();
  }, []);
  const split = columns && wide && !narrow;

  // Qué está cerca (para pintarlo) y qué se está viendo (para marcarlo en el árbol), sin escuchar el desplazamiento.
  useEffect(() => {
    const element = pane.current;
    if (!element || typeof IntersectionObserver !== 'function') {
      return;
    }
    const root = element.closest('[data-scroller]');
    const index = (entry: IntersectionObserverEntry) =>
      Number((entry.target as HTMLElement).dataset['file']);
    const close = new IntersectionObserver(
      (entries) => {
        const found = entries.filter((entry) => entry.isIntersecting).map(index);
        if (found.length > 0) {
          setNear((old) => added(old, ...found));
        }
      },
      { root, rootMargin: AHEAD },
    );
    const inView = new Set<number>();
    const top = new IntersectionObserver(
      (entries) => {
        for (const entry of entries) {
          if (entry.isIntersecting) {
            inView.add(index(entry));
          } else {
            inView.delete(index(entry));
          }
        }
        // El primero de la franja de arriba, en el orden en que están pintados.
        const first = [...element.querySelectorAll<HTMLElement>('[data-file]')]
          .map((section) => Number(section.dataset['file']))
          .find((each) => inView.has(each));
        if (first !== undefined) {
          setCurrent(first);
        }
      },
      { root, rootMargin: '0px 0px -85% 0px' },
    );
    for (const section of element.querySelectorAll('[data-file]')) {
      close.observe(section);
      top.observe(section);
    }
    return () => {
      close.disconnect();
      top.disconnect();
    };
  }, [narrow, files]);

  const deferred = useDeferredValue(query);
  // En el orden en que se leen.
  const rank = new Map(order.map((file, position) => [file, position]));
  const matches = findMatches(files, deferred).sort(
    (a, b) => rank.get(a.file)! - rank.get(b.file)!,
  );
  const chosen = matches.length > 0 ? Math.min(at, matches.length - 1) : 0;
  const found = byFile(matches, chosen);

  const section = (index: number) =>
    pane.current?.querySelector<HTMLElement>(`[data-file="${index}"]`);

  /** Lo que haga falta para que se vea el archivo (y, si se busca, la línea). */
  const show = (index: number, depth = 0) => {
    setNear((old) => added(old, index));
    setCurrent(index);
    if (closed.has(index)) {
      setClosed(new Set([...closed].filter((each) => each !== index)));
    }
    if (depth > 0) {
      setRevealed((old) => added(old, index));
      if (depth > (limits.get(index) ?? PAGE)) {
        setLimits(new Map([...limits, [index, Math.ceil(depth / PAGE) * PAGE]]));
      }
    }
  };

  const pick = (index: number) => {
    flushSync(() => {
      show(index);
      setPicking(false);
    });
    const target = section(index);
    scrollWithin(target?.closest('[data-scroller]'), target, 'start');
    if (narrow) {
      target?.querySelector('button')?.focus({ preventScroll: true });
    }
  };

  const goTo = (position: number) => {
    const match = matches[position];
    if (!match) {
      return;
    }
    flushSync(() => {
      setAt(position);
      show(match.file, match.depth);
    });
    const mark = section(match.file)?.querySelector<HTMLElement>('mark[data-current]');
    scrollWithin(mark?.closest('[data-scroller]'), mark, 'center');
    // Sin ajuste de línea, además, de lado.
    const code = mark?.closest<HTMLElement>('[role="region"]');
    if (mark && code) {
      const outer = code.getBoundingClientRect();
      const inner = mark.getBoundingClientRect();
      if (inner.left < outer.left || inner.right > outer.right) {
        code.scrollLeft += inner.left - outer.left - outer.width / 2;
      }
    }
  };
  const step = (delta: 1 | -1) => goTo((chosen + delta + matches.length) % matches.length);

  // Al escribir, a la primera coincidencia.
  const first = useEffectEvent(() => goTo(0));
  useEffect(() => {
    if (deferred) {
      // Fuera del efecto: `goTo` pinta en el acto.
      queueMicrotask(() => first());
    }
  }, [deferred]);

  const allClosed = files.length > 0 && closed.size === files.length;
  const number = new Intl.NumberFormat(i18n.language);
  const total = changes.changedFiles ?? files.length;
  const green =
    changes.additions + changes.deletions > 0
      ? (changes.additions / (changes.additions + changes.deletions)) * 100
      : 0;
  const list = <FileTree files={files} current={current} onPick={pick} />;

  return (
    <>
      <div className={styles['toolbar']}>
        {!narrow && files.length > 0 && (
          <button
            type="button"
            className={styles['icon']}
            aria-pressed={tree}
            aria-label={t('viewer.treeToggle')}
            title={t('viewer.treeToggle')}
            onClick={() => setTree(!tree)}
          >
            <svg viewBox="0 0 16 16" aria-hidden="true" focusable="false">
              <path d="M2 3h12v10H2zM6 3v10" />
            </svg>
          </button>
        )}
        <p className={styles['summary']}>
          <strong>{t('viewer.files', { count: total, formatted: number.format(total) })}</strong>
          <Counts additions={changes.additions} deletions={changes.deletions} />
          {changes.additions + changes.deletions > 0 && (
            <svg
              className={styles['ratio']}
              viewBox="0 0 100 4"
              preserveAspectRatio="none"
              aria-hidden="true"
              focusable="false"
            >
              <rect width={green} height="4" />
              <rect x={green} width={100 - green} height="4" />
            </svg>
          )}
        </p>
        {files.length === 0 && extra}
        {files.length > 0 && (
          <>
            <div
              className={styles['find']}
              role="search"
              aria-label={t('viewer.search')}
              onKeyDown={(event) => {
                if (event.key === 'Enter' && event.target instanceof HTMLInputElement) {
                  event.preventDefault();
                  step(event.shiftKey ? -1 : 1);
                } else if (event.key === 'Escape' && query) {
                  // Primero borra la búsqueda; el segundo Escape cierra.
                  event.preventDefault();
                  event.stopPropagation();
                  setQuery('');
                }
              }}
            >
              <SearchField
                hideLabel
                label={t('viewer.search')}
                value={query}
                onChange={(value) => {
                  setQuery(value);
                  setAt(0);
                }}
                ref={searchRef}
              />
              {query && (
                <>
                  <span className={styles['matches']} role="status">
                    {matches.length === 0
                      ? t('viewer.noMatches')
                      : t(
                          matches.length === MOST_MATCHES
                            ? 'viewer.matchesMany'
                            : 'viewer.position',
                          { at: chosen + 1, total: matches.length },
                        )}
                  </span>
                  <Button
                    disabled={matches.length === 0}
                    aria-label={t('viewer.previousMatch')}
                    onClick={() => step(-1)}
                  >
                    <span aria-hidden="true">↑</span>
                  </Button>
                  <Button
                    disabled={matches.length === 0}
                    aria-label={t('viewer.nextMatch')}
                    onClick={() => step(1)}
                  >
                    <span aria-hidden="true">↓</span>
                  </Button>
                </>
              )}
            </div>
            <div className={styles['options']}>
              {wide && !narrow && (
                <div className={styles['segmented']} role="group" aria-label={t('viewer.layout')}>
                  {([true, false] as const).map((two) => (
                    <button
                      key={String(two)}
                      type="button"
                      aria-pressed={columns === two}
                      onClick={() => setColumns(two)}
                    >
                      {t(two ? 'viewer.split' : 'viewer.unified')}
                    </button>
                  ))}
                </div>
              )}
              {/* En dos columnas las líneas se ajustan siempre: no hay nada que elegir. */}
              {!split && <Checkbox label={t('viewer.wrap')} checked={wrap} onChange={setWrap} />}
              {extra}
              <Button
                onClick={() => setClosed(new Set(allClosed ? [] : files.map((_, index) => index)))}
              >
                {t(allClosed ? 'viewer.unfoldAll' : 'viewer.foldAll')}
              </Button>
            </div>
          </>
        )}
      </div>
      {narrow && files.length > 0 && (
        <div className={styles['dropdown']}>
          <DisclosureButton open={picking} onClick={() => setPicking(!picking)}>
            {t('viewer.tree')}
          </DisclosureButton>
          {picking && <div className={styles['dropped']}>{list}</div>}
        </div>
      )}
      <div className={styles['body']}>
        {!narrow && tree && files.length > 0 && (
          <nav className={styles['side']} aria-label={t('viewer.tree')}>
            {list}
          </nav>
        )}
        <div
          ref={pane}
          className={styles['pane']}
          data-scroller={narrow ? undefined : ''}
          data-many={files.length > 1 ? '' : undefined}
        >
          {files.length === 0 && !quiet && <p className={styles['note']}>{t('viewer.empty')}</p>}
          {order.map((index) => (
            <FileSection
              key={files[index]!.path}
              file={files[index]!}
              index={index}
              near={!lazy || near.has(index)}
              open={!closed.has(index)}
              revealed={revealed.has(index)}
              limit={limits.get(index) ?? PAGE}
              split={split}
              wrap={wrap}
              found={found.get(index)}
              images={images}
              imageKey={changes.sha}
              onToggle={() => {
                const next = new Set(closed);
                if (!next.delete(index)) {
                  next.add(index);
                }
                setClosed(next);
              }}
              onReveal={() => setRevealed(added(revealed, index))}
              onMore={() =>
                setLimits(new Map([...limits, [index, (limits.get(index) ?? PAGE) + PAGE]]))
              }
            />
          ))}
          {changes.moreFiles && (
            <p className={styles['note']}>
              {t(changes.local ? 'viewer.moreFilesLocal' : 'viewer.moreFiles')}
            </p>
          )}
        </div>
      </div>
    </>
  );
}
