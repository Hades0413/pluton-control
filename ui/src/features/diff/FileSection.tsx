/** Un archivo del visor: su cabecera pegajosa y, cuando está cerca de la vista, sus diferencias. */
import { useId, useLayoutEffect, useRef } from 'react';
import { useTranslation } from 'react-i18next';
import type { ChangedFile } from '../../bindings/ChangedFile';
import { Button } from '../../components/Button';
import styles from './ChangesViewer.module.css';
import { Copy } from './Copy';
import { DiffTable, visibleLines, type FoundMap } from './DiffTable';
import { Counts, Kind } from './FileBits';
import { ImageDiff, isImage } from './image';
import type { ViewerChanges } from './viewer';

/** Líneas que se pintan de una vez. */
export const PAGE = 600;
/** Un archivo con más cambios o líneas que esto llega plegado. */
const LARGE = 1000;

export function lineCount({ diff }: ChangedFile): number {
  return diff.kind === 'lines'
    ? diff.hunks.reduce((sum, { lines }) => sum + lines.length + 1, 0)
    : 2;
}

export const isLarge = (file: ChangedFile) =>
  file.diff.kind === 'lines' &&
  (file.additions + file.deletions > LARGE || lineCount(file) > LARGE);

export function FileSection({
  file,
  index,
  near,
  open,
  revealed,
  limit,
  split,
  wrap,
  found,
  onToggle,
  onReveal,
  onMore,
  images,
  imageKey,
}: {
  file: ChangedFile;
  index: number;
  /** Ya ha estado cerca de la vista: antes solo ocupa su hueco. */
  near: boolean;
  open: boolean;
  /** Se ha pedido ver un archivo muy grande. */
  revealed: boolean;
  limit: number;
  split: boolean;
  wrap: boolean;
  found: FoundMap | undefined;
  onToggle: () => void;
  onReveal: () => void;
  onMore: () => void;
  /** Si se pueden pedir las dos versiones de una imagen, y de qué cambio son. */
  images?: ViewerChanges['images'];
  imageKey?: string | null;
}) {
  const { t } = useTranslation();
  const body = useId();
  const box = useRef<HTMLElement>(null);
  const placeholder = useRef(0);
  const { diff } = file;
  const folded = isLarge(file) && !revealed;

  // Al rellenarse un hueco que queda por encima, lo que se está leyendo no se mueve: WebKit no lo hace solo.
  useLayoutEffect(() => {
    const section = box.current!;
    if (!near) {
      placeholder.current = section.offsetHeight;
      return;
    }
    const scroller = section.closest<HTMLElement>('[data-scroller]');
    if (
      placeholder.current &&
      scroller &&
      section.getBoundingClientRect().top < scroller.getBoundingClientRect().top
    ) {
      scroller.scrollTop += section.offsetHeight - placeholder.current;
    }
    placeholder.current = 0;
  }, [near]);

  let content = null;
  if (open) {
    if (images && isImage(file.path) && diff.kind === 'withheld' && diff.reason !== 'secretsFile') {
      // Se piden al llegar a la vista, como el resto.
      content = near ? (
        <ImageDiff
          path={file.path}
          queryKey={['viewer', 'images', imageKey, file.path]}
          load={() => images(file.path, file.previousPath)}
        />
      ) : null;
    } else if (diff.kind === 'withheld') {
      content = (
        <p className={styles['note']}>
          <strong>{t('diff.hidden')}</strong> {t(`diff.withheld.${diff.reason}`)}
        </p>
      );
    } else if (folded) {
      content = (
        <div className={styles['note']}>
          <p>{t('viewer.large')}</p>
          <Button onClick={onReveal}>{t('viewer.showLarge')}</Button>
        </div>
      );
    } else if (diff.hunks.length === 0) {
      content = <p className={styles['note']}>{t('viewer.noLines')}</p>;
    } else if (!near) {
      content = (
        // El hueco mide lo que se calcula que ocupará; como atributo, que aquí no hay estilos en línea.
        <svg
          className={styles['pending']}
          height={`${Math.min(lineCount(file), PAGE) * 1.45}em`}
          aria-hidden="true"
        />
      );
    } else {
      const { shown, hidden } = visibleLines(diff.hunks, limit);
      content = (
        <>
          <div
            className={styles['code']}
            role="region"
            aria-label={t('diff.region', { path: file.path })}
            tabIndex={0}
          >
            <DiffTable hunks={diff.hunks} shown={shown} split={split} wrap={wrap} found={found} />
          </div>
          {hidden > 0 && (
            <div className={styles['note']}>
              <Button onClick={onMore}>{t('viewer.moreLines', { count: hidden })}</Button>
            </div>
          )}
          {diff.truncated && <p className={styles['note']}>{t('diff.truncated')}</p>}
        </>
      );
    }
  }

  return (
    <section ref={box} className={styles['file']} data-file={index} aria-label={file.path}>
      <div className={styles['fileHead']}>
        <button
          type="button"
          className={styles['fileToggle']}
          aria-expanded={open}
          aria-controls={open ? body : undefined}
          onClick={onToggle}
        >
          <svg viewBox="0 0 16 16" aria-hidden="true" focusable="false">
            <path d="M6 3.5L10.5 8 6 12.5" />
          </svg>
          <Kind status={file.status} />
          <code>{file.previousPath ? `${file.previousPath} → ${file.path}` : file.path}</code>
        </button>
        <Copy text={file.path} label={t('viewer.copyPath', { path: file.path })} />
        <Counts additions={file.additions} deletions={file.deletions} />
      </div>
      {open && <div id={body}>{content}</div>}
    </section>
  );
}
