/**
 * Los archivos de un cambio o de un PR, plegados; al abrir uno, sus diferencias. Todo el texto es de terceros: se pinta
 * siempre como texto de React.
 */
import { useId, useState, type ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import type { ChangedFile } from '../../bindings/ChangedFile';
import type { Diff } from '../../bindings/Diff';
import type { DiffLine } from '../../bindings/DiffLine';
import { List } from '../../components/List';
import styles from './Diff.module.css';

const SIGN = { added: '+', removed: '−', context: '' } as const;

function Line({ line }: { line: DiffLine }) {
  const { t } = useTranslation();
  return (
    <tr className={styles[line.kind]}>
      <td className={styles['number']}>{line.old}</td>
      <td className={styles['number']}>{line.new}</td>
      <td className={styles['sign']}>
        <span aria-hidden="true">{SIGN[line.kind]}</span>
        {line.kind !== 'context' && (
          <span className="visually-hidden">{t(`diff.${line.kind}`)}</span>
        )}
      </td>
      <td className={styles['text']}>{line.text}</td>
    </tr>
  );
}

/** Las líneas de un archivo. `hunkAction` añade, delante de cada bloque, lo que se puede hacer con él. */
export function Lines({
  diff,
  path,
  hunkAction,
}: {
  diff: Diff;
  path: string;
  hunkAction?: ((index: number) => ReactNode) | undefined;
}) {
  const { t } = useTranslation();
  if (diff.kind === 'withheld') {
    return (
      <p className={styles['withheld']}>
        <strong>{t('diff.hidden')}</strong> {t(`diff.withheld.${diff.reason}`)}
      </p>
    );
  }
  return (
    <>
      {/* Se desplaza solo esto: con el foco, las flechas mueven las líneas largas. */}
      <div
        className={styles['scroll']}
        role="region"
        aria-label={t('diff.region', { path })}
        tabIndex={0}
      >
        <table className={styles['table']}>
          <thead className="visually-hidden">
            <tr>
              <th>{t('diff.old')}</th>
              <th>{t('diff.new')}</th>
              <th>{t('diff.kind')}</th>
              <th>{t('diff.text')}</th>
            </tr>
          </thead>
          {diff.hunks.map((hunk, index) => (
            <tbody key={index}>
              <tr className={styles['hunk']}>
                <td colSpan={4}>
                  {hunkAction && <span className={styles['action']}>{hunkAction(index)}</span>}
                  {hunk.header}
                </td>
              </tr>
              {hunk.lines.map((line, at) => (
                <Line key={at} line={line} />
              ))}
            </tbody>
          ))}
        </table>
      </div>
      {diff.truncated && <p className={styles['withheld']}>{t('diff.truncated')}</p>}
    </>
  );
}

/** Lo que cambia un archivo: cifras y una barra con la proporción, a la escala del mayor. */
function File({ file, largest }: { file: ChangedFile; largest: number }) {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  const body = useId();
  const { additions, deletions } = file;
  // Un cambio pequeño junto a uno enorme sigue viéndose.
  const part = (lines: number) => (lines === 0 ? 0 : Math.max(3, (lines / largest) * 100));
  const added = part(additions);
  return (
    <div className={styles['file']}>
      <button
        type="button"
        className={styles['head']}
        aria-expanded={open}
        aria-controls={open ? body : undefined}
        onClick={() => setOpen(!open)}
      >
        <svg className={styles['chevron']} viewBox="0 0 16 16" aria-hidden="true" focusable="false">
          <path d="M6 3.5L10.5 8 6 12.5" />
        </svg>
        <code className={styles['path']}>
          {file.previousPath ? `${file.previousPath} → ${file.path}` : file.path}
        </code>
        <span className={styles['plus']}>
          <span aria-hidden="true">+{additions}</span>
          <span className="visually-hidden">
            {t('detail.pull.linesAdded', { count: additions })}
          </span>
        </span>
        <span className={styles['minus']}>
          <span aria-hidden="true">−{deletions}</span>
          <span className="visually-hidden">
            {t('detail.pull.linesRemoved', { count: deletions })}
          </span>
        </span>
        <span className={styles['meta']}>
          {t(`detail.pull.fileStatus.${file.status}`)}
          {file.diff.kind === 'withheld' && <span> ({t('diff.hiddenShort')})</span>}
        </span>
        <svg
          className={styles['ratio']}
          viewBox="0 0 100 4"
          preserveAspectRatio="none"
          aria-hidden="true"
          focusable="false"
        >
          <rect width={added} height="4" />
          <rect x={added} width={part(deletions)} height="4" />
        </svg>
      </button>
      {open && (
        <div id={body} className={styles['body']}>
          <Lines diff={file.diff} path={file.path} />
        </div>
      )}
    </div>
  );
}

export function FileDiffs({
  id,
  label,
  files,
}: {
  /** Con qué se recuerda la página. */
  id: string;
  label: string;
  files: readonly ChangedFile[];
}) {
  const largest = Math.max(1, ...files.map((file) => file.additions + file.deletions));
  return (
    <List id={id} label={label} items={files} itemKey={(file) => file.path} bare>
      {(file) => <File file={file} largest={largest} />}
    </List>
  );
}
