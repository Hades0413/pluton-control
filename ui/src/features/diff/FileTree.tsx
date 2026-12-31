/** La lista de archivos en carpetas, con filtro. El archivo que se está viendo queda marcado. */
import { useEffect, useRef, useState, type KeyboardEvent } from 'react';
import { useTranslation } from 'react-i18next';
import type { ChangedFile } from '../../bindings/ChangedFile';
import { SearchField } from '../../components/SearchField';
import { fold } from '../../format/text';
import styles from './ChangesViewer.module.css';
import { Counts, Kind } from './FileBits';
import { scrollWithin } from './scroll';
import { buildTree, type Node } from './tree';

/** Más hondo que esto no se sangra más: no quedaría sitio para el nombre. */
const DEEPEST = 6;

export function FileTree({
  files,
  current,
  onPick,
}: {
  files: readonly ChangedFile[];
  current: number;
  onPick: (index: number) => void;
}) {
  const { t } = useTranslation();
  const [filter, setFilter] = useState('');
  const [closed, setClosed] = useState<ReadonlySet<string>>(new Set());
  const list = useRef<HTMLUListElement>(null);
  const wanted = fold(filter.trim());
  // Los que no pasan el filtro dejan su hueco vacío: así se conservan las posiciones.
  const tree = buildTree(files.map((file) => file.path));
  const passes = (node: Node): boolean =>
    node.kind === 'file'
      ? fold(files[node.index]!.path).includes(wanted)
      : node.children.some(passes);

  // Al desplazar las diferencias, la fila marcada no se queda fuera de la vista.
  useEffect(() => {
    scrollWithin(list.current, list.current?.querySelector('[aria-current="true"]'), 'nearest');
  }, [current]);

  const arrows = (event: KeyboardEvent) => {
    if (event.key !== 'ArrowDown' && event.key !== 'ArrowUp') {
      return;
    }
    const rows = [...list.current!.querySelectorAll<HTMLElement>('button')];
    const next =
      rows[rows.indexOf(event.target as HTMLElement) + (event.key === 'ArrowDown' ? 1 : -1)];
    if (next) {
      event.preventDefault();
      next.focus();
    }
  };

  const render = (nodes: readonly Node[], depth: number) =>
    nodes.filter(passes).map((node) => {
      if (node.kind === 'folder') {
        const open = wanted !== '' || !closed.has(node.path);
        return (
          <li key={`d:${node.path}`}>
            <button
              type="button"
              className={styles['folder']}
              data-depth={Math.min(depth, DEEPEST)}
              aria-expanded={open}
              onClick={() => {
                const next = new Set(closed);
                if (!next.delete(node.path)) {
                  next.add(node.path);
                }
                setClosed(next);
              }}
            >
              <svg viewBox="0 0 16 16" aria-hidden="true" focusable="false">
                <path d="M6 3.5L10.5 8 6 12.5" />
              </svg>
              <span>{node.name}</span>
            </button>
            {open && <ul>{render(node.children, depth + 1)}</ul>}
          </li>
        );
      }
      const file = files[node.index]!;
      return (
        <li key={`f:${file.path}`}>
          <button
            type="button"
            className={styles['leaf']}
            data-depth={Math.min(depth, DEEPEST)}
            aria-current={current === node.index || undefined}
            title={file.path}
            onClick={() => onPick(node.index)}
          >
            <Kind status={file.status} />
            <span className={styles['name']}>{node.name}</span>
            <Counts additions={file.additions} deletions={file.deletions} />
          </button>
        </li>
      );
    });

  return (
    <>
      <SearchField hideLabel label={t('viewer.filter')} value={filter} onChange={setFilter} />
      {tree.some(passes) ? (
        <ul ref={list} className={styles['tree']} onKeyDown={arrows}>
          {render(tree, 0)}
        </ul>
      ) : (
        <p className={styles['muted']} role="status">
          {t('viewer.noFiles')}
        </p>
      )}
    </>
  );
}
