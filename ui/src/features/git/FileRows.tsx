/** Un archivo con cambios: qué le pasa (con palabra, no solo color), su nombre y su carpeta, y lo que se puede hacer. */
import { useRef, type ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import type { GitFileStatus } from '../../bindings/GitFileStatus';
import { Icon } from '../../components/Icon';
import { Menu, type MenuHandle, type MenuItem } from './Menu';
import styles from './Changes.module.css';

const LETTER: Record<GitFileStatus, string> = {
  added: 'A',
  modified: 'M',
  deleted: 'D',
  renamed: 'R',
  untracked: 'A',
  typeChanged: 'T',
  conflicted: '!',
};

export function splitPath(path: string): [folder: string, name: string] {
  const at = path.lastIndexOf('/', path.length - 2);
  return [path.slice(0, at + 1), path.slice(at + 1)];
}

/** Cómo se llama en el menú lo que se va a ignorar. */
export function ignoreTargets(path: string) {
  const [folder, name] = splitPath(path);
  const dot = name.lastIndexOf('.');
  return { name, folder, extension: dot > 0 ? name.slice(dot) : '' };
}

export function FileRow({
  path,
  status,
  word,
  letter,
  sensitive = false,
  selected,
  onOpen,
  items,
  children,
}: {
  path: string;
  status: string;
  /** Lo que le pasa, ya traducido. */
  word: string;
  letter: string;
  sensitive?: boolean;
  selected: boolean;
  onOpen: () => void;
  items?: readonly MenuItem[];
  children?: ReactNode;
}) {
  const { t } = useTranslation();
  const menu = useRef<MenuHandle>(null);
  const [folder, name] = splitPath(path);
  return (
    <li
      className={styles['file']}
      data-selected={selected || undefined}
      onContextMenu={
        items &&
        ((event) => {
          event.preventDefault();
          menu.current?.open();
        })
      }
    >
      <button
        type="button"
        className={styles['open']}
        title={path}
        aria-current={selected ? 'true' : undefined}
        onClick={onOpen}
      >
        <span className={styles['letter']} data-status={status} aria-hidden="true">
          {letter}
        </span>
        <span className={styles['names']}>
          <span className={styles['fileName']}>{name}</span>
          <span className={styles['folder']}>
            <span className={styles['word']}>{word}</span>
            {folder}
          </span>
          {sensitive && (
            <span className={styles['sensitive']}>
              <Icon tone="warning" />
              {t('git.changes.sensitive')}
            </span>
          )}
        </span>
      </button>
      {children}
      {items && <Menu ref={menu} label={t('git.changes.more', { path })} items={items} />}
    </li>
  );
}

export const gitLetter = (status: GitFileStatus) => LETTER[status];
